import { invoke, isTauri, Resource } from "@tauri-apps/api/core";

export type CoreUpdate = "updated" | "current";

/** Share source checks until the last game finishes or the user stops. */
export async function beginCoreUpdates() {
  if (!isTauri()) return null;
  return new Resource(await invoke<number>("game_begin_core_updates"));
}

export function updateCore(
  identity: string,
  batch?: number,
): Promise<CoreUpdate> {
  return isTauri()
    ? invoke("game_update_core", { identity, batch })
    : Promise.resolve("current");
}
