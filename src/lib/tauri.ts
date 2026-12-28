import { invoke, isTauri } from "@tauri-apps/api/core";
import type { InventorySnapshot, SkillFileContent, SkillFilesSummary } from "./types";

export type InventoryResult =
  | { kind: "connected"; snapshot: InventorySnapshot }
  | { kind: "preview" }
  | { kind: "error"; message: string };

export type CommandResult<T> =
  | { kind: "ok"; data: T }
  | { kind: "preview" }
  | { kind: "error"; message: string };

async function runCommand<T>(
  command: string,
  args: Record<string, unknown>,
): Promise<CommandResult<T>> {
  if (!isTauri()) {
    return { kind: "preview" };
  }

  try {
    return { kind: "ok", data: await invoke<T>(command, args) };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { kind: "error", message };
  }
}

export function listSkillFiles(skillId: string) {
  return runCommand<SkillFilesSummary>("list_skill_files", { skillId });
}

export function readSkillFile(skillId: string, relativePath: string) {
  return runCommand<SkillFileContent>("read_skill_file", { skillId, relativePath });
}

export async function scanInventory(): Promise<InventoryResult> {
  if (!isTauri()) {
    return { kind: "preview" };
  }

  try {
    const snapshot = await invoke<InventorySnapshot>("scan_inventory");
    return { kind: "connected", snapshot };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { kind: "error", message };
  }
}
