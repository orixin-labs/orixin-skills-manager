import type { AgentLinkInfo, SkillOrigin, SkillStatus, SourceKind } from "./types";

export type PillTone = "good" | "synced" | "warn" | "danger" | "accent" | "ai" | "neutral";

export const STATUS_BADGE: Record<SkillStatus, { label: string; tone: PillTone }> = {
  installed: { label: "Installed", tone: "good" },
  update_available: { label: "Update Available", tone: "accent" },
  conflict: { label: "Conflict", tone: "danger" },
  untracked: { label: "Untracked", tone: "warn" },
  broken: { label: "Broken", tone: "danger" },
};

export const ORIGIN_LABEL: Record<SkillOrigin, string> = {
  managed_by_app: "Managed",
  external_lockfile: "External lockfile",
  untracked_local: "Local untracked",
  system: "System",
};

export function originPillDisplay(
  origin: SkillOrigin,
  sourceKind?: SourceKind | null,
  sourceType?: string | null,
): { label: string; className: string } {
  if (origin === "system") {
    return { label: "System", className: "origin-system" };
  }
  if (origin === "untracked_local") {
    return { label: "Local untracked", className: "origin-untracked_local" };
  }
  const normalizedType = sourceType?.toLowerCase() ?? "";
  if (normalizedType === "github") {
    return { label: "GitHub", className: "origin-managed_by_app" };
  }
  if (sourceKind === "git_repo" || normalizedType === "git" || normalizedType === "git_repo") {
    return { label: "Git repo", className: "origin-managed_by_app" };
  }
  if (
    sourceKind === "remote_url" ||
    normalizedType === "remote-url" ||
    normalizedType === "remote_url"
  ) {
    return { label: "Remote URL", className: "origin-remote_url" };
  }
  if (sourceKind === "local_file" || normalizedType === "local_file") {
    return { label: "Local file", className: "origin-local_tracked" };
  }
  if (sourceKind === "local_folder" || normalizedType === "local" || normalizedType === "local_folder") {
    return { label: "Local (tracked)", className: "origin-local_tracked" };
  }
  return { label: ORIGIN_LABEL[origin], className: `origin-${origin}` };
}

export function agentLinkState(agent: AgentLinkInfo): { label: string; tone: PillTone } {
  if (agent.pointsToCanonical) return { label: "Synced", tone: "synced" };
  if (!agent.exists) return { label: "Missing", tone: "neutral" };
  return {
    label: agent.isJunctionOrSymlink ? "Separate Target" : "Independent Folder",
    tone: "warn",
  };
}
