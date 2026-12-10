"""Shared entity plumbing: devices, ids, availability, dynamic entities."""

from __future__ import annotations

import re
from collections.abc import Callable, Iterable
from typing import Any

from homeassistant.core import callback
from homeassistant.helpers import device_registry as dr
from homeassistant.helpers import entity_registry as er
from homeassistant.helpers.device_registry import DeviceInfo
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.entity_platform import AddEntitiesCallback
from homeassistant.helpers.update_coordinator import CoordinatorEntity

from .api import node_id
from .const import CONF_FINGERPRINT, DOMAIN
from .coordinator import BedussiConfigEntry, BedussiCoordinator

SIDES = ("left", "right")

# Device key → name. "hub" is the parent of the others.
DEVICES = {
    "hub": "Bedussi",
    "left": "Bedussi left side",
    "right": "Bedussi right side",
    "base": "Bedussi Base",
    "speaker": "Bedussi speaker",
    "profiles": "Bedussi profiles",
}


def slug(value: str) -> str:
    """An id made safe for entity ids, as the hub's MQTT bridge does it."""
    return re.sub(r"[^a-z0-9]", "_", value.lower())


def dig(data: dict[str, Any] | None, *path: str | int) -> Any:
    """`data[a][b]...`, or None where anything is missing."""
    value: Any = data
    for key in path:
        if isinstance(key, int):
            if not isinstance(value, list) or len(value) <= key:
                return None
            value = value[key]
        else:
            if not isinstance(value, dict):
                return None
            value = value.get(key)
    return value


def node_of(coordinator: BedussiCoordinator) -> str:
    return node_id(coordinator.config_entry.data[CONF_FINGERPRINT])


# Home Assistant 2026.8 links a child device by the parent's registry id
# (`via_device_id`); older versions only take its identifier (`via_device`).
_VIA_DEVICE_ID = "via_device_id" in getattr(DeviceInfo, "__annotations__", {})


def _hub_fields(coordinator: BedussiCoordinator) -> dict[str, Any]:
    hub = dig(coordinator.data, "hub") or {}
    return {
        "identifiers": {(DOMAIN, node_of(coordinator))},
        "name": DEVICES["hub"],
        "manufacturer": "Bedussi",
        "model": "Pod hub",
        "sw_version": hub.get("version"),
        "hw_version": hub.get("name"),
    }


@callback
def register_hub_device(coordinator: BedussiCoordinator) -> None:
    """Register the hub first, so the other devices can point at it."""
    device = dr.async_get(coordinator.hass).async_get_or_create(
        config_entry_id=coordinator.config_entry.entry_id,
        **_hub_fields(coordinator),
    )
    coordinator.hub_device_id = device.id


def device_info(coordinator: BedussiCoordinator, device: str) -> DeviceInfo:
    # Built from keyword arguments only: DeviceInfo is a TypedDict before
    # Home Assistant 2026.12 and a dataclass after.
    if device == "hub":
        return DeviceInfo(**_hub_fields(coordinator))
    node = node_of(coordinator)
    fields: dict[str, Any] = {
        "identifiers": {(DOMAIN, f"{node}_{device}")},
        "name": DEVICES[device],
        "manufacturer": "Bedussi",
        "model": "Pod hub",
    }
    if _VIA_DEVICE_ID and coordinator.hub_device_id:
        fields["via_device_id"] = coordinator.hub_device_id
    else:
        fields["via_device"] = (DOMAIN, node)
    return DeviceInfo(**fields)


class BedussiEntity(CoordinatorEntity[BedussiCoordinator]):
    """An entity of one hub. `key` matches the MQTT bridge's object name."""

    _attr_has_entity_name = True

    def __init__(
        self,
        coordinator: BedussiCoordinator,
        domain: str,
        device: str,
        key: str,
        object_id: str | None = None,
    ) -> None:
        super().__init__(coordinator)
        self.key = key
        self._attr_unique_id = f"{node_of(coordinator)}_{key}"
        # The same entity ids as the MQTT bridge, so automations carry over
        # once its entities are gone. Profiles, presets and alarms are named
        # (`object_id`); their first ids held the hub's UUIDs (`legacy_entity_id`).
        self.entity_id = f"{domain}.bedussi_{object_id or key}"
        self.legacy_entity_id = f"{domain}.bedussi_{key}" if object_id else None
        self._attr_device_info = device_info(coordinator, device)

    @property
    def available(self) -> bool:
        return super().available and self.coordinator.connected

    @property
    def state_data(self) -> dict[str, Any]:
        return self.coordinator.data or {}


@callback
def add_dynamic(
    coordinator: BedussiCoordinator,
    entry: BedussiConfigEntry,
    async_add_entities: AddEntitiesCallback,
    ids: Callable[[dict[str, Any]], Iterable[str]],
    make: Callable[[str], list[Entity]],
    unique_ids: Callable[[str], list[tuple[str, str]]],
) -> None:
    """Entities that come and go with the hub's state (profiles, presets).

    `ids` lists the current ids, `make` builds an id's entities and
    `unique_ids` names them as (platform, unique id), to remove them from the registry when the id
    goes away.
    """
    known: set[str] = set()

    @callback
    def sync() -> None:
        if not coordinator.connected or coordinator.data is None:
            return
        current = set(ids(coordinator.data))
        new = current - known
        if new:
            known.update(new)
            entities = [e for i in sorted(new) for e in make(i)]
            rename_legacy(coordinator, entities)
            async_add_entities(entities)
        gone = known - current
        if gone:
            registry = er.async_get(coordinator.hass)
            for i in gone:
                known.discard(i)
                for platform, unique_id in unique_ids(i):
                    entity_id = registry.async_get_entity_id(platform, DOMAIN, unique_id)
                    if entity_id:
                        registry.async_remove(entity_id)

    sync()
    entry.async_on_unload(coordinator.async_add_listener(sync))


def name_slug(name: Any, fallback: str) -> str:
    """An entity id part from a name; the id's slug when the name has none."""
    value = re.sub(r"_+", "_", slug(str(name or ""))).strip("_")
    return value or slug(fallback)


@callback
def rename_legacy(coordinator: BedussiCoordinator, entities: list[Entity]) -> None:
    """Move entities still on their UUID entity id to the named one.

    Only ids that were never renamed by hand; a taken name is left alone.
    """
    registry = er.async_get(coordinator.hass)
    for entity in entities:
        legacy = getattr(entity, "legacy_entity_id", None)
        if not legacy or entity.entity_id == legacy or not entity.unique_id:
            continue
        domain = legacy.split(".", 1)[0]
        current = registry.async_get_entity_id(domain, DOMAIN, entity.unique_id)
        if current == legacy and not registry.async_is_registered(entity.entity_id):
            registry.async_update_entity(legacy, new_entity_id=entity.entity_id)
