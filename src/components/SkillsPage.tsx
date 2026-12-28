import { useMemo, useState, type KeyboardEvent, type ReactNode } from "react";
import {
  BookPlus,
  Loader2,
  Maximize2,
  Minimize2,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { ORIGIN_LABEL, originPillDisplay } from "../lib/labels";
import { stageSourceUpdate } from "../lib/tauri";
import type { SkillOrigin, SkillRecord, StagePreview, StageSourceRequest } from "../lib/types";
import { useModalDialog } from "../lib/useModalDialog";
import { RegisterSkillModal, UninstallSkillModal } from "./SkillActionModals";
import { SkillFileViewer, useSkillFiles } from "./SkillFileViewer";
import { CopyButton, HashValue, Notice, OriginPill, PageIntro, StatusBadge } from "./ui";

type OriginFilter = "all" | SkillOrigin | "broken";

const ORIGIN_FILTERS: { value: OriginFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "external_lockfile", label: ORIGIN_LABEL.external_lockfile },
  { value: "untracked_local", label: ORIGIN_LABEL.untracked_local },
  { value: "system", label: ORIGIN_LABEL.system },
  { value: "broken", label: "Broken / orphans" },
];

function searchableText(skill: SkillRecord) {
  return [
    skill.name,
    skill.id,
    skill.description,
    skill.repoSlug,
    skill.pluginName,
    skill.sourceLocator,
  ]
    .filter(Boolean)
    .join(" ")
    .toLowerCase();
}

export function SkillsPage({
  skills,
  onAddSkill,
  onOpenUpdatePreview,
  onChanged,
}: {
  skills: SkillRecord[];
  onAddSkill: () => void;
  onOpenUpdatePreview: (
    preview: StagePreview,
    retryRequest: StageSourceRequest | null,
    existingCommits: string[],
  ) => void;
  onChanged: () => void;
}) {
  const [query, setQuery] = useState("");
  const [origin, setOrigin] = useState<OriginFilter>("all");
  const [sourceId, setSourceId] = useState("all");
  const [selected, setSelected] = useState<SkillRecord | null>(null);
  const sourceOptions = useMemo(() => {
    const sources = new Map<string, string>();
    for (const skill of skills) {
      if (skill.sourceId) {
        sources.set(skill.sourceId, skill.repoSlug ?? skill.sourceLocator ?? skill.sourceId);
      }
    }
    return [...sources.entries()].sort((left, right) => left[1].localeCompare(right[1]));
  }, [skills]);
  const filtered = skills.filter((skill) => {
    if (origin === "broken" && skill.status !== "broken") return false;
    if (origin !== "all" && origin !== "broken" && skill.origin !== origin) return false;
    if (sourceId !== "all" && skill.sourceId !== sourceId) return false;
    return searchableText(skill).includes(query.trim().toLowerCase());
  });

  return (
    <div className="page-stack">
      <PageIntro
        title="Skills"
        description="Search the local inventory, inspect files, and manage installed skills."
        aside={
          <div className="intro-actions">
            <span className="result-count tabular-nums">{filtered.length} shown</span>
            <button type="button" className="primary-button" onClick={onAddSkill}>
              <Plus aria-hidden="true" size={15} />
              <span>Add Skill</span>
            </button>
          </div>
        }
      />

      <div className="skill-controls">
        <label className="search-field">
          <Search aria-hidden="true" size={17} />
          <span className="sr-only">Search skills</span>
          <input
            type="search"
            placeholder="Search name, description, repo, or plugin"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          {query && (
            <button type="button" aria-label="Clear search" onClick={() => setQuery("")}>
              <X aria-hidden="true" size={15} />
            </button>
          )}
        </label>
        <label className="source-select">
          <span>Source</span>
          <select value={sourceId} onChange={(event) => setSourceId(event.target.value)}>
            <option value="all">All sources</option>
            {sourceOptions.map(([id, label]) => (
              <option value={id} key={id}>{label}</option>
            ))}
          </select>
        </label>
      </div>

      <div className="filter-row" aria-label="Filter by origin">
        {ORIGIN_FILTERS.map((filter) => (
          <button
            type="button"
            key={filter.value}
            className={`filter-pill ${origin === filter.value ? "is-selected" : ""}`}
            aria-pressed={origin === filter.value}
            onClick={() => setOrigin(filter.value)}
          >
            {filter.label}
          </button>
        ))}
      </div>

      <div className="skills-list">
        <div className="skills-list-heading">
          <span>Skill</span>
          <span>Origin</span>
          <span>Source</span>
          <span>Status</span>
        </div>
        {filtered.map((skill) => (
          <button
            type="button"
            className="skill-row"
            key={`${skill.origin}:${skill.id}`}
            onClick={() => setSelected(skill)}
            aria-label={`Open details for ${skill.name}`}
          >
            <span className="skill-main">
              <span className={`skill-file-mark ${skill.status === "broken" ? "file-broken" : ""}`} />
              <span className="skill-text">
                <strong>{skill.name}</strong>
                <small>{skill.description || skill.id}</small>
              </span>
            </span>
            <span>
              <OriginPill
                origin={skill.origin}
                sourceKind={skill.sourceKind}
                sourceType={skill.sourceType}
              />
            </span>
            <span className="row-secondary source-cell">{skill.repoSlug ?? skill.pluginName ?? "—"}</span>
            <span><StatusBadge status={skill.status} /></span>
          </button>
        ))}
        {filtered.length === 0 && (
          <div className="empty-list">
            <Search aria-hidden="true" size={23} />
            <strong>No matching skills</strong>
            <span>Try a different search or clear one of the filters.</span>
          </div>
        )}
      </div>

      {selected && (
        <SkillDrawer
          key={`${selected.origin}:${selected.id}`}
          skill={selected}
          onClose={() => setSelected(null)}
          onOpenUpdatePreview={(preview, retryRequest, existingCommits) => {
            setSelected(null);
            onOpenUpdatePreview(preview, retryRequest, existingCommits);
          }}
          onChanged={() => {
            setSelected(null);
            onChanged();
          }}
        />
      )}
    </div>
  );
}

type DrawerTab = "files" | "metadata";

const DRAWER_TABS: { id: DrawerTab; label: string }[] = [
  { id: "files", label: "Files & Content" },
  { id: "metadata", label: "Metadata" },
];

function SkillDrawer({
  skill,
  onClose,
  onOpenUpdatePreview,
  onChanged,
}: {
  skill: SkillRecord;
  onClose: () => void;
  onOpenUpdatePreview: (
    preview: StagePreview,
    retryRequest: StageSourceRequest | null,
    existingCommits: string[],
  ) => void;
  onChanged: () => void;
}) {
  const dialog = useModalDialog(onClose);
  const listing = useSkillFiles(skill.id);
  const [expanded, setExpanded] = useState(false);
  const [chosenTab, setChosenTab] = useState<DrawerTab | null>(null);
  const [showRegister, setShowRegister] = useState(false);
  const [showUninstall, setShowUninstall] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const hasFiles =
    listing.kind === "loading" || (listing.kind === "ok" && listing.data.files.length > 0);
  const tab = chosenTab ?? (skill.hasSkillMd || hasFiles ? "files" : "metadata");
  const separator = skill.path.includes("\\") ? "\\" : "/";
  const shortPath = `…${separator}${skill.path.split(/[\\/]/).slice(-3).join(separator)}`;
  const SizeIcon = expanded ? Minimize2 : Maximize2;
  const isProtected = skill.isSystem || skill.id.startsWith(".");
  const canRegister = !isProtected && skill.origin === "untracked_local" && skill.hasSkillMd;
  const canCheckUpdate = !isProtected && skill.sourceKind === "git_repo";
  const canUninstall = !isProtected;

  async function handleCheckUpdate() {
    setActionError(null);
    setCheckingUpdate(true);
    const res = await stageSourceUpdate(skill.id);
    setCheckingUpdate(false);
    if (res.kind === "ok") {
      const normalizedSubpath = skill.subpath
        ? skill.subpath.replace(/\\/g, "/").replace(/\/SKILL\.md$/i, "")
        : null;
      const retryRequest: StageSourceRequest | null = skill.sourceLocator
        ? {
            kind: "git_repo",
            input: skill.sourceLocator,
            subpath: normalizedSubpath && normalizedSubpath !== "SKILL.md" ? normalizedSubpath : null,
          }
        : null;
      onOpenUpdatePreview(res.data, retryRequest, skill.commit ? [skill.commit] : []);
    } else if (res.kind === "error") {
      setActionError(res.message);
    } else {
      setActionError("Update checks require the desktop app.");
    }
  }

  function switchTab(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const next = tab === "files" ? "metadata" : "files";
    setChosenTab(next);
    document.getElementById(`skill-tab-${next}`)?.focus();
  }

  return (
    <>
      <dialog
        {...dialog}
        className={`skill-drawer ${expanded ? "w-full" : "w-[min(94vw,980px)]"}`}
        aria-labelledby="skill-drawer-title"
      >
        <div className="drawer-body">
          <header className="drawer-header">
            <div className="drawer-title-row">
              <h2 id="skill-drawer-title">{skill.name}</h2>
              <StatusBadge status={skill.status} />
              <OriginPill
                origin={skill.origin}
                sourceKind={skill.sourceKind}
                sourceType={skill.sourceType}
              />
              <div className="drawer-actions">
                <button type="button" className="size-toggle" onClick={() => setExpanded(!expanded)}>
                  <SizeIcon aria-hidden="true" size={13} />
                  <span>{expanded ? "Compact" : "Expand"}</span>
                </button>
                <button
                  type="button"
                  className="icon-button"
                  aria-label="Close skill details"
                  onClick={onClose}
                >
                  <X aria-hidden="true" size={18} />
                </button>
              </div>
            </div>
            <p className="drawer-description" title={skill.description ?? undefined}>
              {skill.description || "No description in SKILL.md frontmatter."}
            </p>
            <div className="drawer-meta">
              <span className="drawer-check">
                <span className={`check-mark ${skill.hasSkillMd ? "is-good" : "is-bad"}`} />
                SKILL.md {skill.hasSkillMd ? "present" : "missing"}
              </span>
              <span className="drawer-check">
                <span className={`check-mark ${skill.hasFrontmatter ? "is-good" : "is-bad"}`} />
                Frontmatter {skill.hasFrontmatter ? "parsed" : "not found / invalid"}
              </span>
              <span className="drawer-path">
                <code title={skill.path}>{shortPath}</code>
                <CopyButton value={skill.path} label="Copy skill folder path" iconOnly />
              </span>
            </div>

            {(canRegister || canCheckUpdate || canUninstall) && (
              <div className="drawer-lifecycle-bar">
                {canRegister && (
                  <button
                    type="button"
                    className="secondary-button compact"
                    onClick={() => setShowRegister(true)}
                  >
                    <BookPlus aria-hidden="true" size={14} />
                    <span>Register in Lockfile</span>
                  </button>
                )}
                {canCheckUpdate && (
                  <button
                    type="button"
                    className="secondary-button compact"
                    disabled={checkingUpdate}
                    onClick={() => void handleCheckUpdate()}
                  >
                    {checkingUpdate ? (
                      <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />
                    ) : (
                      <RefreshCw aria-hidden="true" size={14} />
                    )}
                    <span>{checkingUpdate ? "Checking…" : "Check for Update"}</span>
                  </button>
                )}
                {canUninstall && (
                  <button
                    type="button"
                    className="danger-ghost-button compact"
                    onClick={() => setShowUninstall(true)}
                  >
                    <Trash2 aria-hidden="true" size={14} />
                    <span>Uninstall</span>
                  </button>
                )}
              </div>
            )}
            {actionError && (
              <div className="drawer-inline-error">
                <Notice kind="error" title="Action failed">
                  {actionError}
                </Notice>
              </div>
            )}
          </header>

          <div className="drawer-tabs" role="tablist" aria-label="Skill details" onKeyDown={switchTab}>
            {DRAWER_TABS.map(({ id, label }) => (
              <button
                type="button"
                role="tab"
                key={id}
                id={`skill-tab-${id}`}
                aria-selected={tab === id}
                aria-controls="skill-tab-panel"
                tabIndex={tab === id ? 0 : -1}
                onClick={() => setChosenTab(id)}
              >
                {label}
              </button>
            ))}
          </div>

          <div
            className="drawer-panel"
            role="tabpanel"
            id="skill-tab-panel"
            aria-labelledby={`skill-tab-${tab}`}
          >
            {/* Kept mounted so the selected file survives a visit to Metadata. */}
            <div className="drawer-files" hidden={tab !== "files"}>
              <SkillFileViewer listing={listing} />
            </div>
            {tab === "metadata" && <SkillMetadata skill={skill} />}
          </div>
        </div>
      </dialog>

      {showRegister && (
        <RegisterSkillModal
          skill={skill}
          onClose={() => setShowRegister(false)}
          onCompleted={onChanged}
        />
      )}
      {showUninstall && (
        <UninstallSkillModal
          skill={skill}
          onClose={() => setShowUninstall(false)}
          onCompleted={onChanged}
        />
      )}
    </>
  );
}

function SkillMetadata({ skill }: { skill: SkillRecord }) {
  return (
    <div className="drawer-metadata">
      <dl className="detail-grid">
        <DetailItem label="Origin">
          {originPillDisplay(skill.origin, skill.sourceKind, skill.sourceType).label}
        </DetailItem>
        <DetailItem label="Version">{skill.version || "—"}</DetailItem>
        <DetailItem label="Commit">{skill.commit ? <HashValue value={skill.commit} /> : "—"}</DetailItem>
        <DetailItem label="Folder hash">
          {skill.folderHash ? <HashValue value={skill.folderHash} /> : "—"}
        </DetailItem>
        <DetailItem label="Install mode">{skill.installMode || "—"}</DetailItem>
        <DetailItem label="Plugin">{skill.pluginName || "—"}</DetailItem>
        <DetailItem label="Source">{skill.repoSlug || skill.sourceLocator || "—"}</DetailItem>
        <DetailItem label="Subpath" mono>{skill.subpath || "—"}</DetailItem>
        <DetailItem label="Installed" mono>{skill.installedAt || "—"}</DetailItem>
        <DetailItem label="Updated" mono>{skill.updatedAt || "—"}</DetailItem>
        <DetailItem label="Canonical path" mono wide>{skill.path}</DetailItem>
      </dl>

      <div className="raw-metadata">
        <h3>Lockfile metadata</h3>
        <pre>{Object.keys(skill.rawMetadata).length
          ? JSON.stringify(skill.rawMetadata, null, 2)
          : "No lockfile metadata for this skill."}</pre>
      </div>
    </div>
  );
}

function DetailItem({
  label,
  children,
  mono = false,
  wide = false,
}: {
  label: string;
  children: ReactNode;
  mono?: boolean;
  wide?: boolean;
}) {
  return (
    <div className={wide ? "is-wide" : undefined}>
      <dt>{label}</dt>
      <dd className={mono ? "mono-value tabular-nums" : ""}>{children}</dd>
    </div>
  );
}
