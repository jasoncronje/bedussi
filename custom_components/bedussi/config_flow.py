"""Pairing with a hub: its address, then the code `tools/hub/pair.sh` prints.

The hub's certificate is self-signed. Before pairing, the flow shows the
first 8 hex digits of its SHA-256 (the "check") so the user can compare it
with what the hub printed; pairing then pins that certificate for good.
"""

from __future__ import annotations

import logging
import re
from collections.abc import Mapping
from typing import Any

import voluptuous as vol
from homeassistant.config_entries import ConfigFlow, ConfigFlowResult
from homeassistant.const import CONF_HOST, CONF_PORT
from homeassistant.helpers.aiohttp_client import async_get_clientsession

from .api import (
    BedussiClient,
    BedussiError,
    InvalidCode,
    WrongCertificate,
    check_value,
    fetch_fingerprint,
)
from .const import (
    CONF_CODE,
    CONF_DEVICE_ID,
    CONF_FINGERPRINT,
    CONF_TOKEN,
    DEFAULT_PORT,
    DEVICE_NAME,
    DOMAIN,
)

_LOGGER = logging.getLogger(__name__)

# The short code (6 digits) or the long one from the QR link (32 hex).
CODE = re.compile(r"^(\d{6}|[0-9a-fA-F]{32})$")

USER_SCHEMA = vol.Schema(
    {
        vol.Required(CONF_HOST): str,
        vol.Required(CONF_PORT, default=DEFAULT_PORT): vol.All(
            vol.Coerce(int), vol.Range(min=1, max=65535)
        ),
    }
)
CODE_SCHEMA = vol.Schema({vol.Required(CONF_CODE): str})


def _clean_code(code: str) -> str:
    return re.sub(r"[\s-]", "", code)


class BedussiConfigFlow(ConfigFlow, domain=DOMAIN):
    """Add a hub, or pair again after its device was removed."""

    VERSION = 1

    def __init__(self) -> None:
        self._host = ""
        self._port = DEFAULT_PORT
        self._fingerprint = ""
        self._name = "Bedussi"

    async def _probe(self, host: str, port: int) -> None:
        """Read the hub's certificate and name. Raises BedussiError."""
        fingerprint = await fetch_fingerprint(host, port)
        client = BedussiClient(async_get_clientsession(self.hass), host, port, fingerprint)
        health = await client.health()
        self._host, self._port, self._fingerprint = host, port, fingerprint
        if isinstance(health, dict) and isinstance(health.get("name"), str):
            self._name = health["name"]

    async def _pair(self, code: str) -> dict[str, str]:
        client = BedussiClient(
            async_get_clientsession(self.hass), self._host, self._port, self._fingerprint
        )
        return await client.pair(code, DEVICE_NAME)

    def _placeholders(self) -> dict[str, str]:
        return {
            "name": self._name,
            "host": f"{self._host}:{self._port}",
            "check": check_value(self._fingerprint),
        }

    async def async_step_user(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        errors: dict[str, str] = {}
        if user_input is not None:
            host = user_input[CONF_HOST].strip()
            try:
                await self._probe(host, user_input[CONF_PORT])
            except BedussiError as err:
                _LOGGER.debug("Bedussi hub at %s: %s", host, err)
                errors["base"] = "cannot_connect"
            else:
                await self.async_set_unique_id(self._fingerprint)
                self._abort_if_unique_id_configured(
                    updates={CONF_HOST: self._host, CONF_PORT: self._port}
                )
                return await self.async_step_pair()
        return self.async_show_form(
            step_id="user",
            data_schema=self.add_suggested_values_to_schema(USER_SCHEMA, user_input),
            errors=errors,
        )

    async def async_step_pair(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        """Show the certificate check and take the code."""
        errors: dict[str, str] = {}
        if user_input is not None:
            code = _clean_code(user_input[CONF_CODE])
            if not CODE.match(code):
                errors[CONF_CODE] = "invalid_code"
            else:
                try:
                    reply = await self._pair(code)
                except InvalidCode:
                    errors[CONF_CODE] = "invalid_code"
                except WrongCertificate:
                    errors["base"] = "wrong_certificate"
                except BedussiError as err:
                    _LOGGER.debug("Pairing with %s: %s", self._host, err)
                    errors["base"] = "cannot_connect"
                else:
                    return self.async_create_entry(
                        title=self._name,
                        data={
                            CONF_HOST: self._host,
                            CONF_PORT: self._port,
                            CONF_FINGERPRINT: self._fingerprint,
                            CONF_TOKEN: reply["token"],
                            CONF_DEVICE_ID: reply.get("deviceId"),
                        },
                    )
        return self.async_show_form(
            step_id="pair",
            data_schema=CODE_SCHEMA,
            description_placeholders=self._placeholders(),
            errors=errors,
        )

    async def async_step_reauth(self, entry_data: Mapping[str, Any]) -> ConfigFlowResult:
        """The hub refused the token: this device was removed on the hub."""
        self._host = entry_data[CONF_HOST]
        self._port = entry_data[CONF_PORT]
        self._fingerprint = entry_data[CONF_FINGERPRINT]
        self._name = self._get_reauth_entry().title
        return await self.async_step_reauth_confirm()

    async def async_step_reauth_confirm(
        self, user_input: dict[str, Any] | None = None
    ) -> ConfigFlowResult:
        errors: dict[str, str] = {}
        if user_input is not None:
            code = _clean_code(user_input[CONF_CODE])
            if not CODE.match(code):
                errors[CONF_CODE] = "invalid_code"
            else:
                try:
                    # Pinned to the stored certificate: a hub with another
                    # certificate is refused, not silently re-trusted.
                    reply = await self._pair(code)
                except InvalidCode:
                    errors[CONF_CODE] = "invalid_code"
                except WrongCertificate:
                    errors["base"] = "wrong_certificate"
                except BedussiError:
                    errors["base"] = "cannot_connect"
                else:
                    return self.async_update_reload_and_abort(
                        self._get_reauth_entry(),
                        data_updates={
                            CONF_TOKEN: reply["token"],
                            CONF_DEVICE_ID: reply.get("deviceId"),
                        },
                    )
        return self.async_show_form(
            step_id="reauth_confirm",
            data_schema=CODE_SCHEMA,
            description_placeholders=self._placeholders(),
            errors=errors,
        )

    async def async_step_reconfigure(
        self, user_input: dict[str, Any] | None = None
    ) -> ConfigFlowResult:
        """A new address for the same hub (same certificate)."""
        entry = self._get_reconfigure_entry()
        errors: dict[str, str] = {}
        if user_input is not None:
            host = user_input[CONF_HOST].strip()
            try:
                await self._probe(host, user_input[CONF_PORT])
            except BedussiError as err:
                _LOGGER.debug("Bedussi hub at %s: %s", host, err)
                errors["base"] = "cannot_connect"
            else:
                await self.async_set_unique_id(self._fingerprint)
                self._abort_if_unique_id_mismatch(reason="wrong_hub")
                return self.async_update_reload_and_abort(
                    entry, data_updates={CONF_HOST: self._host, CONF_PORT: self._port}
                )
        return self.async_show_form(
            step_id="reconfigure",
            data_schema=self.add_suggested_values_to_schema(USER_SCHEMA, user_input or entry.data),
            errors=errors,
        )
