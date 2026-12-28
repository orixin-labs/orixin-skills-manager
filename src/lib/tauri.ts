import { invoke, isTauri } from "@tauri-apps/api/core";
import type {
  ApplyInstallRequest,
  ApplyInstallResult,
  BackupEntry,
  InventorySnapshot,
  RegisterLocalResult,
  RestoreBackupResult,
  SkillFileContent,
  SkillFilesSummary,
  StagePreview,
  StageSourceRequest,
  UninstallResult,
} from "./types";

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

export function stageSource(request: StageSourceRequest) {
  return runCommand<StagePreview>("stage_source", { request });
}

export function readStagedFile(stageId: string, tempId: string, relativePath: string) {
  return runCommand<SkillFileContent>("read_staged_file", {
    stageId,
    tempId,
    relativePath,
  });
}

export function discardStage(stageId: string) {
  return runCommand<void>("discard_stage", { stageId });
}

export function applyStagedInstall(request: ApplyInstallRequest) {
  return runCommand<ApplyInstallResult>("apply_staged_install", { request });
}

export function registerLocalSkill(
  skillId: string,
  expectedLockfileSha256: string | null,
  previewOnly: boolean,
) {
  return runCommand<RegisterLocalResult>("register_local_skill", {
    skillId,
    expectedLockfileSha256,
    previewOnly,
  });
}

export function uninstallSkill(
  skillId: string,
  removeFiles: boolean,
  removeLockfileEntry: boolean,
  expectedLockfileSha256: string,
) {
  return runCommand<UninstallResult>("uninstall_skill", {
    skillId,
    removeFiles,
    removeLockfileEntry,
    expectedLockfileSha256,
  });
}

export function stageSourceUpdate(skillId: string) {
  return runCommand<StagePreview>("stage_source_update", { skillId });
}

export function getLockfileSha256() {
  return runCommand<string>("get_lockfile_sha256", {});
}

export function listBackups() {
  return runCommand<BackupEntry[]>("list_backups", {});
}

export function restoreLockfileBackup(backupId: string) {
  return runCommand<RestoreBackupResult>("restore_lockfile_backup", { backupId });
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
