"""Client for the Bedussi hub's local API (docs/API.md).

HTTPS with the hub's self-signed certificate, pinned by the SHA-256 of its
DER encoding. A bearer token per paired device.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import ssl
from collections.abc import AsyncIterator
from typing import Any

import aiohttp

from .const import SSE_READ_TIMEOUT

REQUEST_TIMEOUT = 15


class BedussiError(Exception):
    """The hub could not be reached or gave an unexpected answer."""


class CannotConnect(BedussiError):
    """No connection to the hub."""


class WrongCertificate(BedussiError):
    """The hub's certificate is not the pinned one."""


class InvalidAuth(BedussiError):
    """The token was refused (401): the device was removed on the hub."""


class InvalidCode(BedussiError):
    """The pairing code was wrong, used, expired or voided (403)."""


class CommandRefused(BedussiError):
    """The hub refused a command. `status` is the HTTP status (409 in shadow mode)."""

    def __init__(self, status: int, message: str) -> None:
        super().__init__(message)
        self.status = status


def check_value(fingerprint: str) -> str:
    """The short check the hub prints next to the code: `A1B2 C3D4`."""
    fp = fingerprint.upper()
    return f"{fp[0:4]} {fp[4:8]}"


def node_id(fingerprint: str) -> str:
    """The hub's node id, as its MQTT bridge names it: `bedussi_` + 12 hex."""
    return f"bedussi_{fingerprint.lower()[:12]}"


async def fetch_fingerprint(host: str, port: int) -> str:
    """Connect without checking the certificate and return its SHA-256 (hex).

    Only used before pairing, to show the user the check value.
    """
    # A bare context: create_default_context() loads the system CAs, which
    # blocks the event loop and is useless here.
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    try:
        async with asyncio.timeout(REQUEST_TIMEOUT):
            _, writer = await asyncio.open_connection(host, port, ssl=ctx)
    except (OSError, TimeoutError, ssl.SSLError) as err:
        raise CannotConnect(str(err) or type(err).__name__) from err
    try:
        ssl_object = writer.get_extra_info("ssl_object")
        der = ssl_object.getpeercert(binary_form=True) if ssl_object else None
    finally:
        writer.close()
        try:
            await writer.wait_closed()
        except (OSError, ssl.SSLError):
            pass
    if not der:
        raise CannotConnect("no certificate")
    return hashlib.sha256(der).hexdigest()


async def _error_text(resp: aiohttp.ClientResponse) -> str:
    try:
        body = await resp.json(content_type=None)
        if isinstance(body, dict) and isinstance(body.get("error"), str):
            return body["error"]
    except (ValueError, aiohttp.ClientError):
        pass
    return f"HTTP {resp.status}"


class BedussiClient:
    """One hub, pinned to its certificate."""

    def __init__(
        self,
        session: aiohttp.ClientSession,
        host: str,
        port: int,
        fingerprint: str,
        token: str | None = None,
    ) -> None:
        self._session = session
        self.host = host
        self.port = port
        self.fingerprint = fingerprint.lower()
        self.token = token
        self._pin = aiohttp.Fingerprint(bytes.fromhex(self.fingerprint))

    @property
    def base_url(self) -> str:
        host = f"[{self.host}]" if ":" in self.host else self.host
        return f"https://{host}:{self.port}"

    def _headers(self) -> dict[str, str]:
        return {"Authorization": f"Bearer {self.token}"} if self.token else {}

    async def _request(
        self,
        method: str,
        path: str,
        body: Any = None,
        *,
        auth: bool = True,
        raw: bytes | None = None,
        content_type: str = "application/octet-stream",
        timeout: float = REQUEST_TIMEOUT,
    ) -> Any:
        headers = self._headers() if auth else {}
        if raw is not None:
            headers = {**headers, "Content-Type": content_type}
        try:
            async with asyncio.timeout(timeout):
                async with self._session.request(
                    method,
                    self.base_url + path,
                    json=body if raw is None else None,
                    data=raw,
                    headers=headers,
                    ssl=self._pin,
                ) as resp:
                    if resp.status == 401:
                        raise InvalidAuth(await _error_text(resp))
                    if resp.status >= 400:
                        raise CommandRefused(resp.status, await _error_text(resp))
                    return await resp.json(content_type=None)
        except aiohttp.ServerFingerprintMismatch as err:
            raise WrongCertificate("the hub's certificate changed") from err
        except (aiohttp.ClientError, TimeoutError, ValueError) as err:
            raise CannotConnect(str(err) or type(err).__name__) from err

    async def health(self) -> dict[str, Any]:
        """`GET /v1/health`: name, version, mode. No token needed."""
        return await self._request("GET", "/v1/health", auth=False)

    async def pair(self, code: str, device_name: str) -> dict[str, str]:
        """`POST /v1/pair`. Returns `{"deviceId", "token"}`; sets the token."""
        try:
            reply = await self._request(
                "POST", "/v1/pair", {"code": code, "deviceName": device_name}, auth=False
            )
        except CommandRefused as err:
            if err.status == 403:
                raise InvalidCode(str(err)) from err
            raise
        if not isinstance(reply, dict) or "token" not in reply:
            raise BedussiError("unexpected pairing reply")
        self.token = reply["token"]
        return reply

    async def state(self) -> dict[str, Any]:
        """`GET /v1/state`."""
        return await self._request("GET", "/v1/state")

    async def command(self, command: dict[str, Any]) -> None:
        """`POST /v1/commands`. Raises CommandRefused with the hub's reason."""
        await self._request("POST", "/v1/commands", command)

    async def metrics(self, from_ms: int, to_ms: int) -> list[dict[str, Any]]:
        """`GET /v1/metrics`: both sides' 10 s points between the two times."""
        reply = await self._request("GET", f"/v1/metrics?fromMs={from_ms}&toMs={to_ms}")
        points = reply.get("points") if isinstance(reply, dict) else None
        return [p for p in points or [] if isinstance(p, dict)]

    async def sessions(self, limit: int = 20) -> list[dict[str, Any]]:
        """`GET /v1/sessions`: closed sessions, newest first."""
        reply = await self._request("GET", f"/v1/sessions?limit={limit}")
        sessions = reply.get("sessions") if isinstance(reply, dict) else None
        return [s for s in sessions or [] if isinstance(s, dict)]

    async def calibrate(self, side: str) -> None:
        """`POST /v1/presence/calibrate`: the side's bed is empty now."""
        await self._request("POST", "/v1/presence/calibrate", {"side": side})

    async def update_status(self) -> dict[str, Any]:
        """`GET /v1/update`: version, channel, a switch in progress."""
        return await self._request("GET", "/v1/update")

    async def upload_package(self, binary: bytes) -> dict[str, Any]:
        """`PUT /v1/update/package`: a release binary, checked against the manifest later."""
        return await self._request(
            "PUT", "/v1/update/package", raw=binary, timeout=REQUEST_TIMEOUT * 20
        )

    async def install(self, manifest: bytes) -> dict[str, Any]:
        """`POST /v1/update/install` with the manifest exactly as downloaded."""
        return await self._request(
            "POST", "/v1/update/install", raw=manifest, content_type="application/json"
        )

    async def events(self) -> AsyncIterator[dict[str, Any]]:
        """`GET /v1/events`: yields the full state on connect and after each change.

        Ends (or raises) when the stream drops; the caller reconnects.
        """
        timeout = aiohttp.ClientTimeout(
            total=None, connect=REQUEST_TIMEOUT, sock_read=SSE_READ_TIMEOUT
        )
        try:
            async with self._session.get(
                self.base_url + "/v1/events",
                headers={**self._headers(), "Accept": "text/event-stream"},
                ssl=self._pin,
                timeout=timeout,
            ) as resp:
                if resp.status == 401:
                    raise InvalidAuth(await _error_text(resp))
                if resp.status != 200:
                    raise CannotConnect(await _error_text(resp))
                event = ""
                data: list[str] = []
                async for raw in resp.content:
                    line = raw.decode("utf-8", "replace").rstrip("\r\n")
                    if not line:
                        if data and event in ("", "state"):
                            try:
                                state = json.loads("\n".join(data))
                            except ValueError:
                                state = None
                            if isinstance(state, dict):
                                yield state
                        event, data = "", []
                    elif line.startswith(":"):
                        continue  # keepalive
                    elif line.startswith("event:"):
                        event = line[6:].strip()
                    elif line.startswith("data:"):
                        data.append(line[5:].removeprefix(" "))
        except aiohttp.ServerFingerprintMismatch as err:
            raise WrongCertificate("the hub's certificate changed") from err
        except (aiohttp.ClientError, TimeoutError) as err:
            raise CannotConnect(str(err) or type(err).__name__) from err
