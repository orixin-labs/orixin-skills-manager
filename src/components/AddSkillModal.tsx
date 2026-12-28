import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  ArrowLeft,
  CheckCircle2,
  ChevronDown,
  FileText,
  FolderOpen,
  GitBranch,
  Globe,
  Loader2,
  RefreshCw,
  X,
} from "lucide-react";
import { applyStagedInstall, discardStage, readStagedFile, stageSource } from "../lib/tauri";
import type {
  ApplyInstallResult,
  ConflictKind,
  ConflictResolution,
  DiscoveredSkill,
  SkillFileContent,
  SourceKind,
  StagePreview,
  StageSourceRequest,
} from "../lib/types";
import { useModalDialog } from "../lib/useModalDialog";
import { MarkdownPreview } from "./MarkdownPreview";
import { Notice, StatusPill } from "./ui";

const SOURCE_TABS: { kind: SourceKind; label: string; Icon: typeof GitBranch }[] = [
  { kind: "git_repo", label: "Git Repo", Icon: GitBranch },
  { kind: "local_folder", label: "Local Folder", Icon: FolderOpen },
  { kind: "local_file", label: "Single .md File", Icon: FileText },
  { kind: "remote_url", label: "Remote URL", Icon: Globe },
];

export type AddSkillMode = "add" | "update";

interface SelectionState {
  selected: boolean;
  slug: string;
  name: string;
  description: string;
  resolution: ConflictResolution;
}

type SkillChangeState = "new" | "updated" | "same";

function classifySkillChange(skill: DiscoveredSkill): SkillChangeState {
  if (skill.conflict === "none") return "new";
  if (skill.existingFolderHash && skill.existingFolderHash === skill.folderHash) {
    return "same";
  }
  return "updated";
}

function conflictLocationLabel(conflict: ConflictKind): string | null {
  switch (conflict) {
    case "none":
      return null;
    case "exists_on_disk":
      return "Exists on disk";
    case "exists_in_lockfile":
      return "In lockfile";
    case "exists_both":
      return "Disk + lockfile";
  }
}

function buildInitialSelections(
  preview: StagePreview,
  mode: AddSkillMode,
): Record<string, SelectionState> {
  const initial: Record<string, SelectionState> = {};
  for (const skill of preview.discoveredSkills) {
    const change = classifySkillChange(skill);
    // In update mode, check only skills with changed hashes by default.
    // In add mode, check new and updated skills, leaving identical skills unchecked.
    const defaultSelected = mode === "update" ? change === "updated" : change !== "same";
    initial[skill.tempId] = {
      selected: defaultSelected,
      slug: skill.suggestedSlug,
      name: skill.name,
      description: skill.description ?? "",
      resolution: skill.conflict === "none" ? "rename" : "overwrite",
    };
  }
  return initial;
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function AddSkillModal({
  initialKind = "git_repo",
  initialPreview = null,
  mode = "add",
  retryRequest = null,
  existingCommits = [],
  onClose,
  onInstalled,
}: {
  initialKind?: SourceKind;
  initialPreview?: StagePreview | null;
  mode?: AddSkillMode;
  retryRequest?: StageSourceRequest | null;
  existingCommits?: string[];
  onClose: () => void;
  onInstalled: () => void;
}) {
  const [step, setStep] = useState<"source" | "preview" | "result">(
    initialPreview ? "preview" : "source",
  );
  const [activeMode, setActiveMode] = useState<AddSkillMode>(mode);
  const [kind, setKind] = useState<SourceKind>(initialPreview?.sourceKind ?? initialKind);
  const [input, setInput] = useState(retryRequest?.input ?? "");
  const [gitRef, setGitRef] = useState(retryRequest?.gitRef ?? "");
  const [subpath, setSubpath] = useState(retryRequest?.subpath ?? "");
  const [lastRequest, setLastRequest] = useState<StageSourceRequest | null>(retryRequest);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<StagePreview | null>(initialPreview);
  const [selections, setSelections] = useState<Record<string, SelectionState>>(() =>
    initialPreview ? buildInitialSelections(initialPreview, mode) : {},
  );
  const [activeTempId, setActiveTempId] = useState<string | null>(
    initialPreview?.discoveredSkills[0]?.tempId ?? null,
  );
  const [result, setResult] = useState<ApplyInstallResult | null>(null);
  const appliedRef = useRef(false);
  const activeStageRef = useRef<string | null>(initialPreview?.stageId ?? null);

  // Only discard explicitly (Cancel / Back / Close / replacing with a new stage).
  // Never discard inside a mount effect cleanup, which breaks under React StrictMode.
  function discardActiveStage() {
    if (activeStageRef.current && !appliedRef.current) {
      const stageId = activeStageRef.current;
      activeStageRef.current = null;
      void discardStage(stageId);
    }
  }

  function handleClose() {
    discardActiveStage();
    onClose();
  }

  const dialog = useModalDialog(handleClose);

  async function handleBrowse() {
    if (!isTauri()) {
      setError("Native file dialogs are available in the desktop app.");
      return;
    }
    setError(null);
    try {
      const picked = await open(
        kind === "local_folder"
          ? { directory: true, multiple: false, title: "Select skill folder" }
          : {
              directory: false,
              multiple: false,
              title: "Select Markdown skill file",
              filters: [{ name: "Markdown", extensions: ["md", "markdown"] }],
            },
      );
      if (typeof picked === "string") {
        setInput(picked);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function runStage(request: StageSourceRequest, nextMode: AddSkillMode) {
    setError(null);
    setBusy(true);
    const res = await stageSource(request);
    setBusy(false);

    if (res.kind === "preview") {
      setError("Staging requires the desktop app.");
      return;
    }
    if (res.kind === "error") {
      setError(res.message);
      return;
    }

    discardActiveStage();
    activeStageRef.current = res.data.stageId;
    appliedRef.current = false;
    setLastRequest(request);
    setActiveMode(nextMode);
    setPreview(res.data);
    setSelections(buildInitialSelections(res.data, nextMode));
    setActiveTempId(res.data.discoveredSkills[0]?.tempId ?? null);
    setStep("preview");
  }

  async function handleStage() {
    await runStage(
      {
        kind,
        input: input.trim(),
        gitRef: kind === "git_repo" && gitRef.trim() ? gitRef.trim() : null,
        subpath: kind === "git_repo" && subpath.trim() ? subpath.trim() : null,
      },
      "add",
    );
  }

  async function handleRetryStage() {
    if (!lastRequest) {
      handleBackToSource();
      return;
    }
    await runStage(lastRequest, activeMode);
  }

  async function handleApply() {
    if (!preview) return;
    const chosen = preview.discoveredSkills
      .filter((skill) => selections[skill.tempId]?.selected)
      .map((skill) => {
        const state = selections[skill.tempId];
        return {
          tempId: skill.tempId,
          slug: state.slug.trim(),
          name: state.name.trim() || null,
          description: state.description.trim() || null,
          resolution:
            skill.conflict === "none"
              ? ("rename" as ConflictResolution)
              : state.resolution,
        };
      });

    if (chosen.length === 0) {
      setError("Select at least one skill to continue.");
      return;
    }

    setError(null);
    setBusy(true);
    const res = await applyStagedInstall({
      stageId: preview.stageId,
      expectedLockfileSha256: preview.lockfileSha256,
      selections: chosen,
    });
    setBusy(false);

    if (res.kind === "preview") {
      setError("Installing requires the desktop app.");
      return;
    }
    if (res.kind === "error") {
      setError(res.message);
      return;
    }

    appliedRef.current = true;
    activeStageRef.current = null;
    setResult(res.data);
    setStep("result");
    onInstalled();
  }

  function handleBackToSource() {
    discardActiveStage();
    setPreview(null);
    setActiveTempId(null);
    setError(null);
    setActiveMode("add");
    setStep("source");
  }

  function updateSelection(tempId: string, patch: Partial<SelectionState>) {
    setSelections((prev) => ({
      ...prev,
      [tempId]: { ...prev[tempId], ...patch },
    }));
  }

  const activeSkill =
    preview?.discoveredSkills.find((s) => s.tempId === activeTempId) ?? null;

  const summaryStats = useMemo(() => {
    if (!preview) {
      return {
        updatedCount: 0,
        newCount: 0,
        sameCount: 0,
        selectedNew: 0,
        selectedUpdated: 0,
        selectedSame: 0,
        selectedTotal: 0,
        installedCommits: [] as string[],
      };
    }
    let updatedCount = 0;
    let newCount = 0;
    let sameCount = 0;
    let selectedNew = 0;
    let selectedUpdated = 0;
    let selectedSame = 0;
    const commitSet = new Set(existingCommits.filter(Boolean));

    for (const skill of preview.discoveredSkills) {
      const change = classifySkillChange(skill);
      if (change === "new") newCount += 1;
      else if (change === "updated") updatedCount += 1;
      else sameCount += 1;

      if (skill.existingCommit) commitSet.add(skill.existingCommit);

      if (selections[skill.tempId]?.selected) {
        if (change === "new") selectedNew += 1;
        else if (change === "updated") selectedUpdated += 1;
        else selectedSame += 1;
      }
    }

    return {
      updatedCount,
      newCount,
      sameCount,
      selectedNew,
      selectedUpdated,
      selectedSame,
      selectedTotal: selectedNew + selectedUpdated + selectedSame,
      installedCommits: [...commitSet],
    };
  }, [preview, selections, existingCommits]);

  const primaryCtaLabel = useMemo(() => {
    if (busy) {
      return summaryStats.selectedUpdated > 0 && summaryStats.selectedNew === 0
        ? "Updating…"
        : "Applying…";
    }
    if (summaryStats.selectedTotal === 0) {
      const allUpToDate =
        preview !== null &&
        summaryStats.updatedCount === 0 &&
        (activeMode === "update" || summaryStats.newCount === 0);
      return allUpToDate ? "Up to date" : "Select skills to continue";
    }
    if (summaryStats.selectedUpdated > 0 && summaryStats.selectedNew === 0) {
      return `Update ${summaryStats.selectedUpdated} selected`;
    }
    if (summaryStats.selectedNew > 0 && summaryStats.selectedUpdated === 0 && summaryStats.selectedSame === 0) {
      return `Install ${summaryStats.selectedNew} selected`;
    }
    return `Apply ${summaryStats.selectedTotal} changes`;
  }, [busy, preview, activeMode, summaryStats]);

  const installedCommitLabel =
    summaryStats.installedCommits.length === 1
      ? summaryStats.installedCommits[0].slice(0, 8)
      : summaryStats.installedCommits.length > 1
        ? `${summaryStats.installedCommits.length} recorded`
        : null;
  const remoteCommitLabel = preview?.commit ? preview.commit.slice(0, 8) : null;
  const commitsMatch =
    Boolean(preview?.commit) &&
    summaryStats.installedCommits.length === 1 &&
    summaryStats.installedCommits[0] === preview?.commit;
  const showComparisonBar =
    preview !== null &&
    (activeMode === "update" ||
      summaryStats.installedCommits.length > 0 ||
      summaryStats.updatedCount > 0 ||
      summaryStats.sameCount > 0);

  return (
    <dialog {...dialog} className="wizard-modal" aria-labelledby="add-skill-title">
      <div className="wizard-body">
        <header className="wizard-header">
          <div>
            <span className="wizard-overline">
              {step === "source"
                ? "Step 1 of 3"
                : step === "preview"
                  ? activeMode === "update"
                    ? "Update check · Step 2 of 3"
                    : "Step 2 of 3"
                  : "Step 3 of 3"}
            </span>
            <h2 id="add-skill-title">
              {step === "source"
                ? "Add Skill"
                : step === "preview"
                  ? "Preview & Inspect"
                  : "Install Summary"}
            </h2>
          </div>
          <button
            type="button"
            className="icon-button"
            aria-label="Close Add Skill modal"
            onClick={handleClose}
          >
            <X aria-hidden="true" size={18} />
          </button>
        </header>

        <div className={`wizard-content ${step === "preview" ? "wizard-content-preview" : ""}`}>
          {error && (
            <Notice kind="error" title="Action could not be completed">
              {error}
            </Notice>
          )}

          {step === "source" && (
            <div className="wizard-step">
              <div className="source-tabs" role="tablist" aria-label="Skill source type">
                {SOURCE_TABS.map(({ kind: tabKind, label, Icon }) => (
                  <button
                    type="button"
                    role="tab"
                    key={tabKind}
                    aria-selected={kind === tabKind}
                    className={`source-tab ${kind === tabKind ? "is-active" : ""}`}
                    onClick={() => {
                      setKind(tabKind);
                      setInput("");
                      setError(null);
                    }}
                  >
                    <Icon aria-hidden="true" size={15} />
                    <span>{label}</span>
                  </button>
                ))}
              </div>

              <div className="wizard-form">
                <label className="form-field">
                  <span>
                    {kind === "git_repo"
                      ? "GitHub shorthand or HTTPS Git URL"
                      : kind === "local_folder"
                        ? "Local skill folder path"
                        : kind === "local_file"
                          ? "Local Markdown file path (.md)"
                          : "HTTPS Markdown URL"}
                  </span>
                  <div className="form-input-row">
                    <input
                      type="text"
                      value={input}
                      onChange={(e) => setInput(e.target.value)}
                      placeholder={
                        kind === "git_repo"
                          ? "owner/repo or https://github.com/owner/repo/tree/main/skills"
                          : kind === "local_folder"
                            ? "C:\\path\\to\\skill-folder"
                            : kind === "local_file"
                              ? "C:\\path\\to\\my-skill.md"
                              : "https://github.com/owner/repo/blob/main/SKILL.md"
                      }
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && input.trim() && !busy) {
                          e.preventDefault();
                          void handleStage();
                        }
                      }}
                    />
                    {(kind === "local_folder" || kind === "local_file") && (
                      <button
                        type="button"
                        className="secondary-button"
                        onClick={() => void handleBrowse()}
                      >
                        Browse
                      </button>
                    )}
                  </div>
                </label>

                {kind === "git_repo" && (
                  <div className="form-grid-two">
                    <label className="form-field">
                      <span>Branch or tag (optional)</span>
                      <input
                        type="text"
                        value={gitRef}
                        onChange={(e) => setGitRef(e.target.value)}
                        placeholder="main"
                      />
                    </label>
                    <label className="form-field">
                      <span>Subpath inside repo (optional)</span>
                      <input
                        type="text"
                        value={subpath}
                        onChange={(e) => setSubpath(e.target.value)}
                        placeholder="skills/my-skill"
                      />
                    </label>
                  </div>
                )}

                <p className="wizard-hint">
                  {kind === "git_repo"
                    ? "Cloned with hooks disabled into a temporary staging folder. You can inspect every file before installing."
                    : kind === "local_folder"
                      ? "Supports a single skill folder or a parent folder containing multiple skill subdirectories. Symlinks and build caches are skipped."
                      : kind === "local_file"
                        ? "Maximum 512 KB UTF-8 Markdown. YAML frontmatter can be edited in the next step while keeping the body verbatim."
                        : "HTTPS only. GitHub /blob/ links are automatically converted to raw.githubusercontent.com. Local and private IP ranges are blocked."}
                </p>
              </div>
            </div>
          )}

          {step === "preview" && preview && (
            <div className="wizard-step">
              <div className="preview-summary-bar">
                <div className="preview-summary-main">
                  <strong>{preview.sourceLabel}</strong>
                  <code title={preview.sourceLocator}>{preview.sourceLocator}</code>
                  {preview.resolvedUrl && preview.resolvedUrl !== preview.sourceLocator && (
                    <span className="resolved-note">
                      Resolved to <code>{preview.resolvedUrl}</code>
                    </span>
                  )}
                </div>
                <div className="preview-chips">
                  {preview.commit && (
                    <StatusPill tone="accent">Remote {preview.commit.slice(0, 8)}</StatusPill>
                  )}
                  <StatusPill tone="neutral">
                    {preview.discoveredSkills.length} found
                  </StatusPill>
                </div>
              </div>

              {showComparisonBar && (
                <div className="comparison-bar">
                  <div className="comparison-commits">
                    {installedCommitLabel && (
                      <span>
                        Installed: <code>{installedCommitLabel}</code>
                      </span>
                    )}
                    {installedCommitLabel && remoteCommitLabel && (
                      <span className="comparison-arrow">→</span>
                    )}
                    {remoteCommitLabel && (
                      <span>
                        Remote: <code>{remoteCommitLabel}</code>
                      </span>
                    )}
                    {installedCommitLabel && remoteCommitLabel && (
                      <StatusPill tone={commitsMatch ? "neutral" : "accent"}>
                        {commitsMatch ? "Up to date" : "Commit changed"}
                      </StatusPill>
                    )}
                  </div>
                  <div className="comparison-counts tabular-nums">
                    {summaryStats.updatedCount} updated · {summaryStats.newCount} new ·{" "}
                    {summaryStats.sameCount} up to date
                  </div>
                </div>
              )}

              {preview.warnings.length > 0 && (
                <div className="wizard-warnings">
                  {preview.warnings.map((warning, idx) => (
                    <p key={idx}>
                      <AlertTriangle aria-hidden="true" size={14} />
                      <span>{warning}</span>
                    </p>
                  ))}
                </div>
              )}

              <div className="preview-layout">
                <div className="preview-list">
                  {preview.discoveredSkills.map((skill) => {
                    const state = selections[skill.tempId];
                    const change = classifySkillChange(skill);
                    const locationLabel = conflictLocationLabel(skill.conflict);
                    const isFocused = skill.tempId === activeTempId;

                    return (
                      <div
                        key={skill.tempId}
                        className={`preview-skill-card ${isFocused ? "is-focused" : ""}`}
                        onClick={() => setActiveTempId(skill.tempId)}
                      >
                        <div className="preview-skill-top">
                          <label
                            className="checkbox-label preview-skill-name"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <input
                              type="checkbox"
                              checked={state.selected}
                              onChange={(e) =>
                                updateSelection(skill.tempId, { selected: e.target.checked })
                              }
                            />
                            <strong title={skill.suggestedSlug}>{skill.suggestedSlug}</strong>
                          </label>
                        </div>

                        <div className="preview-badges">
                          {change === "same" && <StatusPill tone="neutral">Same hash</StatusPill>}
                          {change === "updated" && (
                            <StatusPill tone="accent">Update available</StatusPill>
                          )}
                          {change === "new" && <StatusPill tone="synced">New</StatusPill>}
                          {locationLabel && change !== "same" && (
                            <StatusPill tone={skill.conflict === "exists_both" ? "danger" : "warn"}>
                              {locationLabel}
                            </StatusPill>
                          )}
                        </div>

                        <div className="preview-skill-meta">
                          <span>{skill.fileCount} files</span>
                          <span>{formatBytes(skill.totalBytes)}</span>
                          {!skill.hasFrontmatter && <span>No frontmatter</span>}
                        </div>

                        {isFocused && state.selected && (
                          <div
                            className="preview-skill-fields"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <label className="form-field compact">
                              <span>Target slug</span>
                              <input
                                type="text"
                                value={state.slug}
                                onChange={(e) =>
                                  updateSelection(skill.tempId, { slug: e.target.value })
                                }
                              />
                            </label>
                            {skill.conflict !== "none" && (
                              <label className="form-field compact">
                                <span>On conflict</span>
                                <select
                                  value={state.resolution}
                                  onChange={(e) =>
                                    updateSelection(skill.tempId, {
                                      resolution: e.target.value as ConflictResolution,
                                    })
                                  }
                                >
                                  <option value="overwrite">Overwrite (with backup)</option>
                                  <option value="rename">Rename slug</option>
                                  <option value="skip">Skip</option>
                                </select>
                              </label>
                            )}
                            {(!skill.hasFrontmatter ||
                              preview.sourceKind === "local_file" ||
                              preview.sourceKind === "remote_url") && (
                              <>
                                <label className="form-field compact">
                                  <span>Display name</span>
                                  <input
                                    type="text"
                                    value={state.name}
                                    onChange={(e) =>
                                      updateSelection(skill.tempId, { name: e.target.value })
                                    }
                                  />
                                </label>
                                <label className="form-field compact">
                                  <span>Description</span>
                                  <input
                                    type="text"
                                    value={state.description}
                                    onChange={(e) =>
                                      updateSelection(skill.tempId, {
                                        description: e.target.value,
                                      })
                                    }
                                    placeholder="Short summary of what this skill does"
                                  />
                                </label>
                              </>
                            )}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>

                {activeSkill && (
                  <StagedSkillInspector
                    stageId={preview.stageId}
                    skill={activeSkill}
                    selection={selections[activeSkill.tempId]}
                    canRetry={Boolean(lastRequest)}
                    retrying={busy}
                    onRetry={() => void handleRetryStage()}
                  />
                )}
              </div>
            </div>
          )}

          {step === "result" && result && (
            <div className="wizard-step">
              <div className="result-hero">
                <CheckCircle2 aria-hidden="true" size={28} />
                <div>
                  <h3>Changes applied safely</h3>
                  <p>
                    {result.installedCount} installed · {result.overwrittenCount} updated ·{" "}
                    {result.skippedCount} skipped
                  </p>
                </div>
              </div>

              {result.lockfileBackupPath && (
                <div className="result-backup-box">
                  <span>Lockfile backup saved</span>
                  <code>{result.lockfileBackupPath}</code>
                </div>
              )}

              {result.folderBackupPaths.length > 0 && (
                <div className="result-backup-box">
                  <span>Previous skill folder backup{result.folderBackupPaths.length > 1 ? "s" : ""}</span>
                  {result.folderBackupPaths.map((p) => (
                    <code key={p}>{p}</code>
                  ))}
                </div>
              )}

              <ul className="result-item-list">
                {result.items.map((item) => (
                  <li key={`${item.slug}-${item.action}`}>
                    <strong>{item.slug}</strong>
                    <StatusPill
                      tone={
                        item.action === "skipped"
                          ? "neutral"
                          : item.action === "overwritten"
                            ? "accent"
                            : "good"
                      }
                    >
                      {item.action}
                    </StatusPill>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>

        <footer className="wizard-footer">
          {step === "source" && (
            <>
              <button type="button" className="secondary-button" onClick={handleClose}>
                Cancel
              </button>
              <button
                type="button"
                className="primary-button"
                disabled={busy || !input.trim()}
                onClick={() => void handleStage()}
              >
                {busy && <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />}
                <span>{busy ? "Staging…" : "Stage & Preview"}</span>
              </button>
            </>
          )}
          {step === "preview" && (
            <>
              <button type="button" className="secondary-button" onClick={handleBackToSource}>
                <ArrowLeft aria-hidden="true" size={14} />
                <span>Back</span>
              </button>
              <div className="wizard-footer-right">
                <button type="button" className="secondary-button" onClick={handleClose}>
                  Cancel
                </button>
                <button
                  type="button"
                  className="primary-button"
                  disabled={busy || summaryStats.selectedTotal === 0}
                  onClick={() => void handleApply()}
                >
                  {busy && <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />}
                  <span>{primaryCtaLabel}</span>
                </button>
              </div>
            </>
          )}
          {step === "result" && (
            <button type="button" className="primary-button" onClick={handleClose}>
              Done
            </button>
          )}
        </footer>
      </div>
    </dialog>
  );
}

function StagedSkillInspector({
  stageId,
  skill,
  selection,
  canRetry,
  retrying,
  onRetry,
}: {
  stageId: string;
  skill: DiscoveredSkill;
  selection: SelectionState;
  canRetry: boolean;
  retrying: boolean;
  onRetry: () => void;
}) {
  const [selectedPath, setSelectedPath] = useState(
    skill.files[0]?.relativePath ?? "SKILL.md",
  );
  const [fileContent, setFileContent] = useState<SkillFileContent | null>(null);
  const [loading, setLoading] = useState(false);
  const [fileError, setFileError] = useState<string | null>(null);
  const [viewMode, setViewMode] = useState<"preview" | "raw">("preview");

  useEffect(() => {
    setSelectedPath(skill.files[0]?.relativePath ?? "SKILL.md");
  }, [skill.tempId, skill.files]);

  useEffect(() => {
    let stale = false;
    setLoading(true);
    setFileError(null);
    void readStagedFile(stageId, skill.tempId, selectedPath).then((res) => {
      if (stale) return;
      setLoading(false);
      if (res.kind === "ok") {
        setFileContent(res.data);
      } else if (res.kind === "error") {
        setFileContent(null);
        setFileError(res.message);
      }
    });
    return () => {
      stale = true;
    };
  }, [stageId, skill.tempId, selectedPath]);

  const isMarkdown = selectedPath.toLowerCase().endsWith(".md");
  const isExpired = Boolean(fileError && fileError.toLowerCase().includes("expired"));
  const proposedJson = JSON.stringify(
    {
      [selection.slug || skill.suggestedSlug]: skill.proposedLockEntry,
    },
    null,
    2,
  );

  return (
    <div className="staged-inspector">
      <div className="inspector-bar">
        <select
          aria-label="Inspect staged file"
          value={selectedPath}
          onChange={(e) => setSelectedPath(e.target.value)}
        >
          {skill.files.map((file) => (
            <option key={file.relativePath} value={file.relativePath}>
              {file.relativePath} ({formatBytes(file.sizeBytes)})
            </option>
          ))}
        </select>
        {isMarkdown && (
          <div className="segmented" role="group" aria-label="Preview mode">
            <button
              type="button"
              aria-pressed={viewMode === "preview"}
              onClick={() => setViewMode("preview")}
            >
              Preview
            </button>
            <button
              type="button"
              aria-pressed={viewMode === "raw"}
              onClick={() => setViewMode("raw")}
            >
              Raw
            </button>
          </div>
        )}
      </div>

      <div className="inspector-scroll">
        {loading ? (
          <p className="muted-copy">Loading staged file…</p>
        ) : fileError ? (
          <div className="inspector-error-stack">
            <Notice kind="error" title="Could not read staged file">
              {fileError}
            </Notice>
            {isExpired && (
              <button
                type="button"
                className="secondary-button compact"
                disabled={retrying}
                onClick={onRetry}
              >
                <RefreshCw
                  aria-hidden="true"
                  size={13}
                  className={retrying ? "refresh-spinning" : ""}
                />
                <span>{canRetry ? "Retry stage" : "Back to source"}</span>
              </button>
            )}
          </div>
        ) : fileContent?.content == null ? (
          <p className="muted-copy">
            {fileContent?.note ?? "Binary or non-UTF-8 content is not previewed."}
          </p>
        ) : isMarkdown && viewMode === "preview" ? (
          <MarkdownPreview source={fileContent.content} />
        ) : (
          <pre className="inspector-raw">{fileContent.content}</pre>
        )}
      </div>

      <details className="inspector-json">
        <summary>
          <ChevronDown aria-hidden="true" size={14} />
          <span>Proposed .skill-lock.json entry</span>
        </summary>
        <pre>{proposedJson}</pre>
      </details>
    </div>
  );
}
