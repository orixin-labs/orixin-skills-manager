import { invoke, isTauri } from "@tauri-apps/api/core";

/** Mirrors `EnvironmentStatus` in `src-tauri/src/models/env.rs`. */
export interface EnvironmentStatus {
  app_name: string;
  app_version: string;
  os: string;
  arch: string;
  home_dir: string | null;
  agents_skills_path: string | null;
  agents_skills_exists: boolean;
  sibling_repo_path: string | null;
  sibling_repo_exists: boolean;
}

export type EnvironmentResult =
  | { kind: "connected"; status: EnvironmentStatus }
  | { kind: "preview" }
  | { kind: "error"; message: string };

export async function getEnvironmentStatus(): Promise<EnvironmentResult> {
  if (!isTauri()) {
    return { kind: "preview" };
  }

  try {
    const status = await invoke<EnvironmentStatus>("get_environment_status");
    return { kind: "connected", status };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { kind: "error", message };
  }
}
