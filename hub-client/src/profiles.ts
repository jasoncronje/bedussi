import { HubError } from "./errors.js";
import type { HubCommand, Profile } from "./types.js";

/** Send the proposed profile and the owners the user agreed to pause in one request. */
export function profileSaveCommand(profile: Profile, owners: Profile[] = []): HubCommand {
  const conflicts = owners.filter((p) => !p.isPaused).map(({ id, revision }) => {
    if (!revision) throw new HubError("Update the hub before switching sleepers.");
    return { id, revision };
  });
  return conflicts.length ? { type: "claimProfile", profile, conflicts } : { type: "saveProfile", profile };
}
