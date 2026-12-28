import { Cable, FileText, FolderOpen, GitBranch, Globe } from "lucide-react";
import type { InventorySnapshot, SkillSource, SourceKind } from "../lib/types";
import { HashValue, PageIntro, Panel, PanelHeading, StatusPill } from "./ui";

const SOURCE_KIND_LABEL: Record<SourceKind, string> = {
  git_repo: "Git repository",
  local_folder: "Local folder",
  local_file: "Single Markdown file",
  remote_url: "Remote URL",
};

function commitsFor(source: SkillSource, snapshot: InventorySnapshot) {
  return [
    ...new Set(
      snapshot.skills
        .filter((skill) => skill.sourceId === source.id)
        .map((skill) => skill.commit)
        .filter((commit): commit is string => Boolean(commit)),
    ),
  ].slice(0, 3);
}

export function SourcesPage({ snapshot }: { snapshot: InventorySnapshot }) {
  return (
    <div className="page-stack">
      <PageIntro
        title="Sources"
        description="Repositories are inferred from the source metadata already in the CLI lockfile."
        aside={<StatusPill tone="neutral">{snapshot.sources.length} sources</StatusPill>}
      />

      <div className="source-card-grid">
        {snapshot.sources.map((source) => {
          const commits = commitsFor(source, snapshot);
          return (
            <Panel key={source.id} className="source-card">
              <div className="source-card-top">
                <span className="source-icon"><GitBranch aria-hidden="true" size={18} /></span>
                <StatusPill tone="accent">{SOURCE_KIND_LABEL[source.kind]}</StatusPill>
              </div>
              <h2>{source.displayName}</h2>
              <p className="source-locator mono-value">{source.locator}</p>
              <div className="source-card-stats">
                <span><strong className="tabular-nums">{source.skillCount}</strong> skills</span>
                <span>{source.enabled ? "Recorded in lockfile" : "Disabled"}</span>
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
          <p>Source cards will appear when the lockfile contains source and source URL fields.</p>
        </Panel>
      )}

      <Panel className="future-add-panel">
        <PanelHeading
          title="Universal Add Skill"
          detail="These source types are not installable in this read-only workspace."
          aside={<StatusPill tone="neutral">Coming soon</StatusPill>}
        />
        <div className="future-source-grid">
          <FutureSource Icon={GitBranch} label="Git repository" />
          <FutureSource Icon={FolderOpen} label="Local folder" />
          <FutureSource Icon={FileText} label="Single .md file" />
          <FutureSource Icon={Globe} label="Remote URL" />
        </div>
        <div className="future-source-foot">
          <Cable aria-hidden="true" size={15} />
          Installer and lockfile writer support is coming soon.
        </div>
      </Panel>
    </div>
  );
}

function FutureSource({ Icon, label }: { Icon: typeof GitBranch; label: string }) {
  return (
    <div className="future-source-card" aria-disabled="true">
      <Icon aria-hidden="true" size={17} />
      <span>{label}</span>
      <small>Planned</small>
    </div>
  );
}
