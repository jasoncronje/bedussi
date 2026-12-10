"""A fake Bedussi hub: the parts of docs/API.md the integration uses.

HTTPS on 127.0.0.1 with its own self-signed certificate, so pinning is
exercised for real.
"""

from __future__ import annotations

import asyncio
import copy
import datetime
import hashlib
import json
import ssl
import tempfile
from pathlib import Path
from typing import Any

from aiohttp import web
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID

SHORT_CODE = "123456"
TOKEN = "a" * 64

# Direct control: 409 in shadow mode.
DIRECT = {"setLevel", "setPower", "prime", "stopAlarm", "snoozeAlarm", "coolFast", "startNap"}


def make_certificate(directory: Path) -> tuple[Path, Path, str]:
    """A self-signed P-256 certificate like the hub's. Returns cert, key, SHA-256 hex."""
    key = ec.generate_private_key(ec.SECP256R1())
    name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "fake-pod")])
    now = datetime.datetime.now(datetime.UTC)
    cert = (
        x509.CertificateBuilder()
        .subject_name(name)
        .issuer_name(name)
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(now - datetime.timedelta(days=1))
        .not_valid_after(now + datetime.timedelta(days=365))
        .sign(key, hashes.SHA256())
    )
    cert_path, key_path = directory / "cert.pem", directory / "key.pem"
    cert_path.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    key_path.write_bytes(
        key.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.PKCS8,
            serialization.NoEncryption(),
        )
    )
    fingerprint = hashlib.sha256(cert.public_bytes(serialization.Encoding.DER)).hexdigest()
    return cert_path, key_path, fingerprint


def initial_state() -> dict[str, Any]:
    side = {
        "isOn": True,
        "targetLevel": -20,
        "currentLevel": -32,
        "secondsRemaining": 43187,
        "targetC": 24.6,
        "waterC": 21.87,
        "power": -0.17,
        "bedC": {"side": 25.79, "out": 25.28, "center": 25.83, "inner": 25.65},
        "presence": {"out": 991.0, "center": 1226.0, "inner": 1508.0, "status": "good"},
    }
    return {
        "hub": {"name": "fake-pod", "version": "0.2.0", "mode": "control"},
        "limits": {"minLevel": -100, "maxLevel": 100},
        "left": copy.deepcopy(side),
        "right": {**copy.deepcopy(side), "isOn": False, "targetLevel": 10},
        "water": {"hasWater": True, "isPriming": False, "needsPriming": False, "level": 0.81},
        "room": {"ambientC": 24.97, "humidityPct": 46.28},
        "frank": {"up": True, "connected": True, "ledBrightness": 10},
        "base": {
            "connected": True,
            "head": 10.0,
            "feet": 0.0,
            "targetHead": 10.0,
            "targetFeet": 0.0,
            "isMoving": False,
            "maxHead": 45.0,
            "maxFeet": 20.0,
        },
        "speaker": {
            "connected": True,
            "volume": 30,
            "playingId": None,
            "stopsAtMs": None,
            "soundscapes": [
                {"id": "brown-noise", "name": "Brown noise", "symbol": "waveform"},
                {"id": "ocean", "name": "Ocean", "symbol": "water.waves"},
            ],
            "alarmTones": [],
        },
        "timeZone": "Europe/London",
        "profiles": [
            {
                "id": "P-ALEX",
                "name": "Alex",
                "zone": "left",
                "isPaused": False,
                "isAway": False,
                "night": {},
                "alarms": [{"id": "W1"}],
            },
        ],
        "profileConflicts": [],
        "coolFastUntilMs": [None, None],
        "alarmRingingUntilMs": [None, None],
        "nextAlarmsMs": [1796886000000, None],
        "alarms": [],
        "presets": [
            {
                "id": "BED00000-0000-4000-8000-000000000001",
                "name": "Flat",
                "head": 0.0,
                "feet": 0.0,
            },
            {
                "id": "BED00000-0000-4000-8000-000000000002",
                "name": "Sleep",
                "head": 8.0,
                "feet": 4.0,
            },
        ],
        "presence": {
            "uncalibrated": True,
            "bedMode": "twoSleepers",
            "left": {"state": "in", "why": "both", "calibration": {"stale": False}},
            "right": {"state": "unknown", "why": "noBaseline", "calibration": None},
        },
        "meta": {"changedMs": 1},
    }


class FakeHub:
    """Start with `await hub.start()`, stop with `await hub.stop()`."""

    def __init__(self) -> None:
        self._dir = tempfile.TemporaryDirectory()
        cert, key, self.fingerprint = make_certificate(Path(self._dir.name))
        self._ssl = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self._ssl.load_cert_chain(cert, key)
        self.state = initial_state()
        self.commands: list[dict[str, Any]] = []
        self.tokens = {TOKEN}
        self.codes = {SHORT_CODE}
        self.paired: list[str] = []
        self._changed = asyncio.Condition()
        self._version = 0
        self._streams: set[web.StreamResponse] = set()
        self._runner: web.AppRunner | None = None
        self.port = 0
        self.host = "127.0.0.1"

    # Hub side --------------------------------------------------------------

    async def push(self) -> None:
        """Tell every event stream the state changed."""
        async with self._changed:
            self._version += 1
            self._changed.notify_all()

    async def drop_streams(self) -> None:
        """Cut every open event stream, as a hub restart would."""
        for resp in list(self._streams):
            if resp.task:
                resp.task.cancel()

    def revoke(self) -> None:
        self.tokens.clear()

    # HTTP ------------------------------------------------------------------

    def _authed(self, request: web.Request) -> bool:
        auth = request.headers.get("Authorization", "")
        return auth.startswith("Bearer ") and auth[7:] in self.tokens

    async def _health(self, request: web.Request) -> web.Response:
        hub = self.state["hub"]
        return web.json_response({"ok": True, **hub})

    async def _pair(self, request: web.Request) -> web.Response:
        body = await request.json()
        code = body.get("code")
        if code not in self.codes:
            return web.json_response({"error": "invalid or expired pairing code"}, status=403)
        self.codes.discard(code)
        token = hashlib.sha256(f"{code}{len(self.paired)}".encode()).hexdigest()
        self.tokens.add(token)
        self.paired.append(body.get("deviceName"))
        return web.json_response({"deviceId": f"dev-{len(self.paired)}", "token": token})

    async def _state(self, request: web.Request) -> web.Response:
        if not self._authed(request):
            return web.json_response({"error": "unauthorized"}, status=401)
        return web.json_response(self.state)

    async def _events(self, request: web.Request) -> web.StreamResponse:
        if not self._authed(request):
            return web.json_response({"error": "unauthorized"}, status=401)
        resp = web.StreamResponse(headers={"Content-Type": "text/event-stream"})
        await resp.prepare(request)
        self._streams.add(resp)
        try:
            seen = -1
            while True:
                if seen != self._version:
                    seen = self._version
                    await resp.write(f"event: state\ndata: {json.dumps(self.state)}\n\n".encode())
                    await resp.write(b": keepalive\n\n")
                async with self._changed:
                    await self._changed.wait_for(lambda: seen != self._version)  # noqa: B023
        finally:
            self._streams.discard(resp)
        return resp

    async def _command(self, request: web.Request) -> web.Response:
        if not self._authed(request):
            return web.json_response({"error": "unauthorized"}, status=401)
        cmd = await request.json()
        self.commands.append(cmd)
        kind = cmd.get("type")
        if kind in DIRECT and self.state["hub"]["mode"] == "shadow":
            return web.json_response({"error": "the hub is in shadow mode"}, status=409)
        s = self.state
        if kind == "setLevel":
            s[cmd["zone"]]["targetLevel"] = cmd["level"]
        elif kind == "setPower":
            s[cmd["zone"]]["isOn"] = cmd["isOn"]
        elif kind == "moveBase":
            s["base"].update(targetHead=cmd["head"], targetFeet=cmd["feet"])
        elif kind == "setVolume":
            s["speaker"]["volume"] = cmd["volume"]
        elif kind == "playSound":
            s["speaker"]["playingId"] = cmd["id"]
        elif kind == "stopSound":
            s["speaker"]["playingId"] = None
        elif kind == "saveProfile":
            p = cmd["profile"]
            others = [x for x in s["profiles"] if x["id"] != p["id"]]
            s["profiles"] = [*others, p]
        await self.push()
        return web.json_response({"ok": True})

    async def start(self) -> None:
        app = web.Application()
        app.router.add_get("/v1/health", self._health)
        app.router.add_post("/v1/pair", self._pair)
        app.router.add_get("/v1/state", self._state)
        app.router.add_get("/v1/events", self._events)
        app.router.add_post("/v1/commands", self._command)
        self._runner = web.AppRunner(app, shutdown_timeout=0.1)
        await self._runner.setup()
        site = web.TCPSite(self._runner, self.host, 0, ssl_context=self._ssl)
        await site.start()
        self.port = self._runner.addresses[0][1]

    async def stop(self) -> None:
        await self.drop_streams()
        if self._runner:
            await self._runner.cleanup()
        self._dir.cleanup()
