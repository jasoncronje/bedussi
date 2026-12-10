"""The hub's software, updated from GitHub releases (docs/API.md, Updates).

Home Assistant finds the newest release on the hub's channel, downloads the
manifest and binary, checks the size and SHA-256, uploads the binary to the
hub and asks it to install. The hub checks the signature, switches, and goes
back by itself if the new version does not come up. Nothing installs unless
someone presses Install.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import re
import time
from datetime import timedelta
from typing import Any

import aiohttp
from awesomeversion import AwesomeVersion, AwesomeVersionException
from homeassistant.components.update import UpdateEntity, UpdateEntityFeature
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .api import BedussiError, CommandRefused
from .const import RELEASES_REPO, UPDATE_INTERVAL
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import BedussiEntity, dig

_LOGGER = logging.getLogger(__name__)

PARALLEL_UPDATES = 1
SCAN_INTERVAL = timedelta(seconds=UPDATE_INTERVAL)

GITHUB_API = f"https://api.github.com/repos/{RELEASES_REPO}"
DOWNLOAD_TIMEOUT = 300
# After install: the hub restarts and reports how it went within 90 s.
SWITCH_TIMEOUT = 150
NIGHTLY_TAG = re.compile(r"^v\d+\.\d+\.\d+(-nightly\.[0-9.]+)?$")
STABLE_TAG = re.compile(r"^v\d+\.\d+\.\d+$")


def release_part(version: str) -> str:
    """`0.2.0` of `0.2.0-nightly.1` or `0.2.0-dev.gabc`."""
    return version.split("-", 1)[0].split("+", 1)[0]


def is_newer(latest: str | None, installed: str | None) -> bool:
    """Semver order. A dev build (`-dev.`) only takes a higher x.y.z."""
    if not latest or not installed:
        return False
    try:
        if "-dev" in installed:
            return AwesomeVersion(release_part(latest)) > AwesomeVersion(release_part(installed))
        return AwesomeVersion(latest) > AwesomeVersion(installed)
    except AwesomeVersionException:
        return False


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([HubUpdate(entry.runtime_data)], update_before_add=False)


class HubUpdate(BedussiEntity, UpdateEntity):
    _attr_translation_key = "hub_software"
    _attr_supported_features = (
        UpdateEntityFeature.INSTALL
        | UpdateEntityFeature.PROGRESS
        | UpdateEntityFeature.RELEASE_NOTES
    )

    def __init__(self, coordinator: BedussiCoordinator) -> None:
        super().__init__(coordinator, "update", "hub", "hub_software")
        self._manifest: dict[str, Any] | None = None
        self._manifest_raw: bytes | None = None
        self._binary_url: str | None = None
        self._installing = False
        self._attr_in_progress = False

    # The coordinator pushes; this entity also polls GitHub every few hours.
    @property
    def should_poll(self) -> bool:
        return True

    async def async_added_to_hass(self) -> None:
        await super().async_added_to_hass()
        self.hass.async_create_task(self._check(), eager_start=False)

    async def async_update(self) -> None:
        await self._check()

    @property
    def installed_version(self) -> str | None:
        return dig(self.state_data, "hub", "version")

    @property
    def latest_version(self) -> str | None:
        installed = self.installed_version
        latest = (self._manifest or {}).get("version")
        return latest if is_newer(latest, installed) else installed

    @property
    def release_summary(self) -> str | None:
        notes = (self._manifest or {}).get("notes")
        if not notes or not is_newer(self.latest_version, self.installed_version):
            return None
        return str(notes)[:255]

    async def async_release_notes(self) -> str | None:
        return (self._manifest or {}).get("notes")

    @property
    def release_url(self) -> str | None:
        version = (self._manifest or {}).get("version")
        return f"https://github.com/{RELEASES_REPO}/releases/tag/v{version}" if version else None

    # Finding a release -----------------------------------------------------

    async def _check(self) -> None:
        if self._installing:
            return
        try:
            channel = (await self.coordinator.client.update_status()).get("channel") or "stable"
            release = await self._newest_release(channel)
            if release is None:
                return
            manifest_url, binary_url = release
            session = async_get_clientsession(self.hass)
            raw = await _download(session, manifest_url, 64 * 1024)
            manifest = json.loads(raw)
        except (BedussiError, aiohttp.ClientError, TimeoutError, ValueError) as err:
            _LOGGER.debug("No Bedussi release information: %s", err)
            return
        if not isinstance(manifest, dict) or not manifest.get("version"):
            return
        self._manifest, self._manifest_raw, self._binary_url = manifest, raw, binary_url
        if self.hass and self.entity_id:
            self.async_write_ha_state()

    async def _newest_release(self, channel: str) -> tuple[str, str] | None:
        """The (manifest URL, binary URL) of the newest release on `channel`."""
        session = async_get_clientsession(self.hass)
        tag = STABLE_TAG if channel == "stable" else NIGHTLY_TAG
        releases = json.loads(
            await _download(session, f"{GITHUB_API}/releases?per_page=30", 2 * 1024 * 1024)
        )
        best: tuple[AwesomeVersion, dict[str, Any]] | None = None
        for release in releases if isinstance(releases, list) else []:
            name = str(release.get("tag_name") or "")
            if release.get("draft") or not tag.match(name):
                continue
            try:
                version = AwesomeVersion(name[1:])
            except AwesomeVersionException:
                continue
            if best is None or version > best[0]:
                best = (version, release)
        if best is None:
            return None
        assets = {a.get("name"): a.get("browser_download_url") for a in best[1].get("assets") or []}
        manifest_url = assets.get("manifest.json")
        binary = next(
            (url for name, url in assets.items() if name and name.startswith("bedussi-hub-")), None
        )
        if not manifest_url or not binary:
            return None
        return manifest_url, binary

    # Installing ------------------------------------------------------------

    async def async_install(self, version: str | None, backup: bool, **kwargs: Any) -> None:
        manifest, raw = self._manifest, self._manifest_raw
        if not manifest or not raw or not is_newer(manifest.get("version"), self.installed_version):
            raise HomeAssistantError("No newer release to install")
        if version and version != manifest.get("version"):
            raise HomeAssistantError(f"Only {manifest.get('version')} can be installed")
        url = self._binary_url or ""
        if manifest.get("file") and not url.endswith(str(manifest["file"])):
            raise HomeAssistantError("The release's binary does not match its manifest")
        self._installing = True
        self._attr_in_progress = True
        self.async_write_ha_state()
        try:
            session = async_get_clientsession(self.hass)
            size = int(manifest.get("size") or 0)
            binary = await _download(session, url, size or 64 * 1024 * 1024, DOWNLOAD_TIMEOUT)
            if size and len(binary) != size:
                raise HomeAssistantError("The download's size does not match the manifest")
            if hashlib.sha256(binary).hexdigest() != str(manifest.get("sha256", "")).lower():
                raise HomeAssistantError("The download's SHA-256 does not match the manifest")
            client = self.coordinator.client
            stored = await client.upload_package(binary)
            if str(stored.get("sha256", "")).lower() != hashlib.sha256(binary).hexdigest():
                raise HomeAssistantError("The hub stored a different file")
            await client.install(raw)
            await self._wait_for_switch(str(manifest["version"]))
        except CommandRefused as err:
            raise HomeAssistantError(f"The hub refused the update: {err}") from err
        except (BedussiError, aiohttp.ClientError, TimeoutError, ValueError) as err:
            raise HomeAssistantError(f"Update failed: {err}") from err
        finally:
            self._installing = False
            self._attr_in_progress = False
            self.async_write_ha_state()

    async def _wait_for_switch(self, version: str) -> None:
        """Poll the update status until the switch ends (the hub restarts meanwhile)."""
        deadline = time.monotonic() + SWITCH_TIMEOUT
        await asyncio.sleep(5)
        while time.monotonic() < deadline:
            try:
                status = await self.coordinator.client.update_status()
            except BedussiError:
                await asyncio.sleep(3)
                continue
            if status.get("pending") is None:
                last = status.get("last") or {}
                if last.get("result") == "rolledBack":
                    raise HomeAssistantError(
                        f"The hub went back to {status.get('version')}: {last.get('reason')}"
                    )
                if status.get("version") == version:
                    return
            await asyncio.sleep(3)
        raise HomeAssistantError("The hub did not report the new version in time")


async def _download(
    session: aiohttp.ClientSession, url: str, limit: int, timeout: float = 30
) -> bytes:
    """GET `url`, refusing bodies over `limit` bytes."""
    async with asyncio.timeout(timeout):
        headers = {"Accept": "application/vnd.github+json"} if url.startswith(GITHUB_API) else {}
        async with session.get(url, headers=headers) as resp:
            resp.raise_for_status()
            body = bytearray()
            async for chunk in resp.content.iter_chunked(64 * 1024):
                body += chunk
                if len(body) > limit:
                    raise ValueError(f"{url} is larger than expected")
            return bytes(body)
