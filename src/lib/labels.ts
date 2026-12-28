import type { AgentLinkInfo, SkillOrigin, SkillStatus } from "./types";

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

export function agentLinkState(agent: AgentLinkInfo): { label: string; tone: PillTone } {
  if (agent.pointsToCanonical) return { label: "Synced", tone: "synced" };
  if (!agent.exists) return { label: "Missing", tone: "neutral" };
  return {
    label: agent.isJunctionOrSymlink ? "Separate Target" : "Independent Folder",
    tone: "warn",
  };
}
