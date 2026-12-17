"""Live controls follow a profile ID. Unclaimed zones keep physical controls."""

from __future__ import annotations

from typing import Any

from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers import entity_registry as er
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .const import DOMAIN
from .coordinator import BedussiConfigEntry, BedussiCoordinator
from .entity import SIDES, BedussiEntity, add_dynamic, dig, name_slug, node_of, slug


def profile_object_id(data: dict[str, Any], profile_id: str) -> str:
    """`profile_<name>`, with the zone added when two profiles share a name."""
    profiles = [p for p in data.get("profiles") or [] if isinstance(p, dict)]
    me = next((p for p in profiles if p.get("id") == profile_id), {})
    name = name_slug(me.get("name"), profile_id)
    twins = [p for p in profiles if name_slug(p.get("name"), str(p.get("id"))) == name]
    if len(twins) > 1:
        name = f"{name}_{name_slug(me.get('zone'), '')}".rstrip("_")
        same_zone = [p for p in twins if p.get("zone") == me.get("zone")]
        if len(same_zone) > 1:
            name = f"{name}_{slug(profile_id)[:8]}"
    return f"profile_{name}"


def profile_label(data: dict[str, Any], profile_id: str) -> str:
    """The profile's name, with its zone when another profile has the same name."""
    profile = _profile(data, profile_id) or {}
    name = str(profile.get("name") or profile_id).strip()
    twins = [
        p
        for p in data.get("profiles") or []
        if str(p.get("name") or "").strip().lower() == name.lower()
    ]
    if len(twins) > 1 and profile.get("zone"):
        return f"{name} ({profile['zone']})"
    return name


def _profile(data: dict[str, Any], profile_id: str) -> dict[str, Any] | None:
    for p in data.get("profiles") or []:
        if p.get("id") == profile_id:
            return p
    return None


def targets(data: dict[str, Any]) -> dict[str, str]:
    """Map profile keys and unclaimed side keys to command zones."""
    result = {}
    free = set(SIDES)
    for p in data.get("profiles") or []:
        if not isinstance(p.get("id"), str) or p.get("isPaused") or p.get("isAway"):
            continue
        zone = p.get("zone")
        if zone in (*SIDES, "both"):
            result[f"profile_{p['id']}"] = zone
            free.difference_update(SIDES if zone == "both" else [zone])
    return result | {side: side for side in free}


class Control(BedussiEntity):
    domain: str
    suffix: str

    def __init__(self, coordinator: BedussiCoordinator, key: str) -> None:
        self.target = key
        self.profile_id = None if key in SIDES else key.removeprefix("profile_")
        device = key if self.profile_id is None else "profiles"
        obj = key if self.profile_id is None else profile_object_id(coordinator.data, self.profile_id)
        super().__init__(coordinator, self.domain, device, slug(key) + self.suffix, obj + self.suffix)
        self.legacy_entity_id = None

    @property
    def name(self) -> str | None:
        label = self.suffix.replace("_", " ").strip()
        if self.profile_id is None:
            return label.capitalize() or None
        return f"{profile_label(self.state_data, self.profile_id)} {label}".strip()

    @property
    def available(self) -> bool:
        return super().available and self.target in targets(self.state_data)

    @property
    def zone(self) -> str:
        zone = targets(self.state_data).get(self.target)
        if zone is None:
            raise HomeAssistantError("This bed assignment changed")
        return zone

    def reading(self, field: str) -> Any:
        zone = targets(self.state_data).get(self.target)
        if zone != "both":
            return dig(self.state_data, zone, field) if zone else None
        # A partial Off still leaves the bed on. Show the running controller.
        left, right = (dig(self.state_data, side, "isOn") for side in SIDES)
        if field == "isOn":
            return True if left or right else False if left is False and right is False else None
        return dig(self.state_data, "right" if right and not left else "left", field)


def add_controls(
    entry: BedussiConfigEntry, add: AddEntitiesCallback, cls: type[Control]
) -> None:
    coordinator = entry.runtime_data
    registry = er.async_get(coordinator.hass)
    prefix = f"{node_of(coordinator)}_"

    def ids(data: dict[str, Any]) -> list[str]:
        return [k for k in targets(data) if cls.domain != "button" or k not in SIDES]

    def unique(key: str) -> str:
        return prefix + slug(key) + cls.suffix

    # On upgrade, carry one registry entry per sleeper forward. A global
    # button cannot be assigned to either of two people.
    current = targets(coordinator.data)
    people = [key for key in current if key not in SIDES]
    legacy = [""] if cls.domain == "button" else list(SIDES)
    for side in legacy:
        if side in current:
            continue
        old_uid = unique(side) if side else prefix + cls.suffix.lstrip("_")
        old = registry.async_get_entity_id(cls.domain, DOMAIN, old_uid)
        if not old:
            continue
        if side:
            key = next((k for k in people if current[k] in (side, "both")), None)
        else:
            key = people[0] if len(people) == 1 else None
        if key and not registry.async_get_entity_id(cls.domain, DOMAIN, unique(key)):
            new = cls(coordinator, key).entity_id
            if not registry.async_is_registered(new):
                registry.async_update_entity(old, new_entity_id=new, new_unique_id=unique(key))
                continue
        registry.async_remove(old)

    add_dynamic(
        coordinator, entry, add, ids,
        lambda key: [cls(coordinator, key)],
        lambda key: [(cls.domain, unique(key))],
    )
