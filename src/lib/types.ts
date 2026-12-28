export type SourceKind = "git_repo" | "local_folder" | "local_file" | "remote_url";
export type SkillOrigin = "managed_by_app" | "external_lockfile" | "untracked_local" | "system";
export type SkillStatus = "installed" | "update_available" | "conflict" | "untracked" | "broken";

export interface SkillSource {
  id: string;
  kind: SourceKind;
  displayName: string;
  locator: string;
  gitRef: string | null;
  subpath: string | null;
  skillCount: number;
  enabled: boolean;
  addedAt: string | null;
  lastCheckedAt: string | null;
}

export interface SkillRecord {
  id: string;
  name: string;
  description: string | null;
  version: string | null;
  sourceId: string | null;
  sourceKind: SourceKind | null;
  sourceType: string | null;
  sourceLocator: string | null;
  repoSlug: string | null;
  subpath: string | null;
  commit: string | null;
  folderHash: string | null;
  installMode: string | null;
  pluginName: string | null;
  origin: SkillOrigin;
  status: SkillStatus;
  hasSkillMd: boolean;
  hasFrontmatter: boolean;
  isSystem: boolean;
  installedAt: string | null;
  updatedAt: string | null;
  path: string;
  rawMetadata: Record<string, unknown>;
}

export interface TargetProfile {
  id: string;
  label: string;
  skillsDir: string;
  lockfilePath: string | null;
  enabled: boolean;
}

export interface AgentLinkInfo {
  agentName: string;
  path: string;
  exists: boolean;
  isJunctionOrSymlink: boolean;
  linkType: "junction" | "symlink" | "directory" | "missing";
  targetPath: string | null;
  pointsToCanonical: boolean;
  itemCount: number | null;
}

export interface InventoryCounts {
  totalOnDisk: number;
  trackedInLockfile: number;
  untrackedLocal: number;
  systemCount: number;
  missingSkillMd: number;
  lockfileOrphans: number;
  sourceCount: number;
  linkedAgentsCount: number;
}

export type SkillFileCategory = "markdown" | "script" | "config" | "text" | "asset" | "other";

export interface SkillFileEntry {
  relativePath: string;
  name: string;
  extension: string;
  sizeBytes: number;
  isSkillMd: boolean;
  category: SkillFileCategory;
  likelyBinary: boolean;
}

export interface SkillFilesSummary {
  skillId: string;
  rootPath: string;
  files: SkillFileEntry[];
  totalFiles: number;
  truncated: boolean;
  skippedDirs: string[];
}

export interface SkillFileContent {
  skillId: string;
  relativePath: string;
  sizeBytes: number;
  extension: string;
  isBinary: boolean;
  isTruncated: boolean;
  content: string | null;
  note: string | null;
}

export interface InventorySnapshot {
  canonicalSkillsDir: string;
  lockfilePath: string;
  lockfileExists: boolean;
  lockfileError: string | null;
  lockfileTopLevelKeys: string[];
  lockfileVersion: unknown | null;
  lastSelectedAgents: string[];
  linkedAgents: AgentLinkInfo[];
  sources: SkillSource[];
  skills: SkillRecord[];
  counts: InventoryCounts;
}

export type ConflictKind = "none" | "exists_on_disk" | "exists_in_lockfile" | "exists_both";
export type ConflictResolution = "skip" | "overwrite" | "rename";

export interface StageSourceRequest {
  kind: SourceKind;
  input: string;
  gitRef?: string | null;
  subpath?: string | null;
}

export interface DiscoveredSkill {
  tempId: string;
  suggestedSlug: string;
  name: string;
  description: string | null;
  version: string | null;
  skillPath: string;
  fileCount: number;
  totalBytes: number;
  hasFrontmatter: boolean;
  folderHash: string;
  files: SkillFileEntry[];
  conflict: ConflictKind;
  existingSource: string | null;
  existingCommit: string | null;
  existingFolderHash: string | null;
  proposedLockEntry: Record<string, unknown>;
}

export interface StagePreview {
  stageId: string;
  sourceKind: SourceKind;
  sourceLabel: string;
  sourceLocator: string;
  resolvedUrl: string | null;
  gitRef: string | null;
  commit: string | null;
  lockfileSha256: string;
  discoveredSkills: DiscoveredSkill[];
  warnings: string[];
}

export interface InstallSelection {
  tempId: string;
  slug: string;
  name?: string | null;
  description?: string | null;
  resolution: ConflictResolution;
}

export interface ApplyInstallRequest {
  stageId: string;
  expectedLockfileSha256: string;
  selections: InstallSelection[];
}

export interface InstallOutcomeItem {
  slug: string;
  action: "installed" | "overwritten" | "renamed" | "skipped";
  folderBackupPath: string | null;
  detail: string | null;
}

export interface ApplyInstallResult {
  installedCount: number;
  overwrittenCount: number;
  skippedCount: number;
  lockfileBackupPath: string | null;
  folderBackupPaths: string[];
  items: InstallOutcomeItem[];
  newLockfileSha256: string;
}

export interface BackupEntry {
  id: string;
  createdAt: string;
  sizeBytes: number;
  path: string;
}

export interface RestoreBackupResult {
  restoredBackupId: string;
  previousLockfileBackupPath: string | null;
  newLockfileSha256: string;
}

export interface RegisterLocalResult {
  skillId: string;
  lockfileSha256: string;
  folderHash: string;
  proposedLockEntry: Record<string, unknown>;
  lockfileBackupPath: string | null;
  applied: boolean;
}

export interface UninstallResult {
  skillId: string;
  removedFiles: boolean;
  removedLockfileEntry: boolean;
  lockfileBackupPath: string | null;
  folderBackupPath: string | null;
  newLockfileSha256: string;
}
