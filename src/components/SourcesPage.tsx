import { useState } from "react";
import { FileText, FolderOpen, GitBranch, Globe, Loader2, Plus, RefreshCw } from "lucide-react";
import { stageSource } from "../lib/tauri";
import type {
  InventorySnapshot,
  SkillSource,
  SourceKind,
  StagePreview,
  StageSourceRequest,
} from "../lib/types";
import { HashValue, Notice, PageIntro, Panel, PanelHeading, StatusPill } from "./ui";

const SOURCE_KIND_LABEL: Record<SourceKind, string> = {
  git_repo: "Git repository",
  local_folder: "Local folder",
  local_file: "Local file",
  remote_url: "Remote URL",
};

const SOURCE_KIND_ICON: Record<SourceKind, typeof GitBranch> = {
  git_repo: GitBranch,
  local_folder: FolderOpen,
  local_file: FileText,
  remote_url: Globe,
};

function commitsFor(source: SkillSource, snapshot: InventorySnapshot) {
  return [
    ...new Set(
      snapshot.skills
        .filter((skill) => skill.sourceId === source.id)
        .map((skill) => skill.commit)
        .filter((commit): commit is string => Boolean(commit)),
    ),
  ];
}

export function SourcesPage({
  snapshot,
  onAddSkill,
  onOpenUpdatePreview,
}: {
  snapshot: InventorySnapshot;
  onAddSkill: (kind?: SourceKind) => void;
  onOpenUpdatePreview: (
    preview: StagePreview,
    retryRequest: StageSourceRequest,
    existingCommits: string[],
  ) => void;
}) {
  const [checkingId, setCheckingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleCheckSource(source: SkillSource) {
    setError(null);
    setCheckingId(source.id);
    const request: StageSourceRequest = {
      kind: "git_repo",
      input: source.locator,
      gitRef: source.gitRef,
      subpath: source.subpath,
    };
    const res = await stageSource(request);
    setCheckingId(null);
    if (res.kind === "ok") {
      onOpenUpdatePreview(res.data, request, commitsFor(source, snapshot));
    } else if (res.kind === "error") {
      setError(res.message);
    } else {
      setError("Update checks require the desktop app.");
    }
  }

  return (
    <div className="page-stack">
      <PageIntro
        title="Sources"
        description="Install skills from Git repositories, local paths, or HTTPS Markdown links."
        aside={
          <div className="intro-actions">
            <StatusPill tone="neutral">{snapshot.sources.length} sources</StatusPill>
            <button type="button" className="primary-button" onClick={() => onAddSkill("git_repo")}>
              <Plus aria-hidden="true" size={15} />
              <span>Add Skill</span>
            </button>
          </div>
        }
      />

      {error && (
        <Notice kind="error" title="Update check failed">
          {error}
        </Notice>
      )}

      <Panel className="add-source-panel">
        <PanelHeading
          title="Universal Add Skill"
          detail="Choose a source type to stage, inspect files, and install with automatic backups."
        />
        <div className="add-source-grid">
          <SourceActionCard
            Icon={GitBranch}
            label="Git / GitHub Repo"
            detail="Shorthand, repo URL, or /tree/ branch"
            onClick={() => onAddSkill("git_repo")}
          />
          <SourceActionCard
            Icon={FolderOpen}
            label="Local Folder"
            detail="Single or multi-skill directory"
            onClick={() => onAddSkill("local_folder")}
          />
          <SourceActionCard
            Icon={FileText}
            label="Single .md File"
            detail="Markdown with editable frontmatter"
            onClick={() => onAddSkill("local_file")}
          />
          <SourceActionCard
            Icon={Globe}
            label="Remote HTTPS URL"
            detail="Raw or GitHub /blob/ Markdown"
            onClick={() => onAddSkill("remote_url")}
          />
        </div>
      </Panel>

      <div className="source-card-grid">
        {snapshot.sources.map((source) => {
          const commits = commitsFor(source, snapshot).slice(0, 3);
          const isChecking = checkingId === source.id;
          const KindIcon = SOURCE_KIND_ICON[source.kind];
          return (
            <Panel key={source.id} className="source-card">
              <div className="source-card-top">
                <span className="source-icon"><KindIcon aria-hidden="true" size={18} /></span>
                <StatusPill tone={source.kind === "git_repo" ? "accent" : "neutral"}>
                  {SOURCE_KIND_LABEL[source.kind]}
                </StatusPill>
              </div>
              <h2>{source.displayName}</h2>
              <p className="source-locator mono-value">{source.locator}</p>
              <div className="source-card-stats">
                <span><strong className="tabular-nums">{source.skillCount}</strong> skills</span>
                {source.kind === "git_repo" ? (
                  <button
                    type="button"
                    className="text-action"
                    disabled={checkingId !== null}
                    onClick={() => void handleCheckSource(source)}
                  >
                    {isChecking ? (
                      <Loader2 aria-hidden="true" size={13} className="refresh-spinning" />
                    ) : (
                      <RefreshCw aria-hidden="true" size={13} />
                    )}
                    <span>{isChecking ? "Checking…" : "Update check"}</span>
                  </button>
                ) : (
                  <span>{source.enabled ? "Tracked in lockfile" : "Disabled"}</span>
                )}
              </div>
              {commits.length > 0 && (
                <div className="commit-list">
                  <span>Recorded commit{commits.length > 1 ? "s" : ""}</span>
                  {commits.map((commit) => <HashValue key={commit} value={commit} />)}
                </div>
              )}
            </Panel>
          );
        })}
      </div>
      {snapshot.sources.length === 0 && (
        <Panel className="empty-panel">
          <GitBranch aria-hidden="true" size={23} />
          <strong>No source metadata found</strong>
          <p>Install a skill above or add source entries to populate this view.</p>
        </Panel>
      )}
    </div>
  );
}

function SourceActionCard({
  Icon,
  label,
  detail,
  onClick,
}: {
  Icon: typeof GitBranch;
  label: string;
  detail: string;
  onClick: () => void;
}) {
  return (
    <button type="button" className="add-source-card" onClick={onClick}>
      <Icon aria-hidden="true" size={18} />
      <strong>{label}</strong>
      <small>{detail}</small>
    </button>
  );
}
