import { useEffect, useState } from "react";
import {
  Braces,
  File,
  FileCode2,
  FileImage,
  FileText,
  ScrollText,
  Search,
  WrapText,
} from "lucide-react";
import { listSkillFiles, readSkillFile, type CommandResult } from "../lib/tauri";
import type {
  SkillFileCategory,
  SkillFileContent,
  SkillFileEntry,
  SkillFilesSummary,
} from "../lib/types";
import { MarkdownPreview } from "./MarkdownPreview";
import { CopyButton } from "./ui";

const FILTER_THRESHOLD = 8;

const CATEGORY_ICON: Record<SkillFileCategory, typeof File> = {
  markdown: FileText,
  script: FileCode2,
  config: Braces,
  text: ScrollText,
  asset: FileImage,
  other: File,
};

export type FilesListing = CommandResult<SkillFilesSummary> | { kind: "loading" };

export function useSkillFiles(skillId: string): FilesListing {
  const [listing, setListing] = useState<FilesListing>({ kind: "loading" });

  useEffect(() => {
    let stale = false;
    setListing({ kind: "loading" });
    void listSkillFiles(skillId).then((result) => {
      if (!stale) setListing(result);
    });
    return () => {
      stale = true;
    };
  }, [skillId]);

  return listing;
}

function formatSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function ViewerState({ title, detail }: { title: string; detail?: string }) {
  return (
    <div className="viewer-state">
      <File aria-hidden="true" size={22} />
      <strong>{title}</strong>
      {detail && <p>{detail}</p>}
    </div>
  );
}

export function SkillFileViewer({ listing }: { listing: FilesListing }) {
  if (listing.kind === "loading") return <ViewerState title="Reading skill folder…" />;
  if (listing.kind === "preview") {
    return (
      <ViewerState
        title="File access is unavailable"
        detail="Open the desktop app to read skill files."
      />
    );
  }
  if (listing.kind === "error") {
    return <ViewerState title="Files could not be listed" detail={listing.message} />;
  }
  return <FileBrowser summary={listing.data} />;
}

function FileBrowser({ summary }: { summary: SkillFilesSummary }) {
  const [selectedPath, setSelectedPath] = useState(summary.files[0]?.relativePath ?? null);
  const [filter, setFilter] = useState("");
  const selected = summary.files.find((file) => file.relativePath === selectedPath);
  const needle = filter.trim().toLowerCase();
  const visible = summary.files.filter((file) => file.relativePath.toLowerCase().includes(needle));

  return (
    <div className="file-browser">
      <div className="file-sidebar">
        {summary.files.length > FILTER_THRESHOLD && (
          <label className="file-filter">
            <Search aria-hidden="true" size={14} />
            <span className="sr-only">Filter files</span>
            <input
              type="search"
              placeholder="Filter files"
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
              onKeyDown={(event) => {
                // The first Escape clears the filter instead of closing the drawer.
                if (event.key === "Escape" && filter) {
                  event.preventDefault();
                  event.stopPropagation();
                  setFilter("");
                }
              }}
            />
          </label>
        )}
        <ul className="file-list" aria-label="Skill files">
          {visible.map((file) => (
            <FileRow
              key={file.relativePath}
              file={file}
              selected={file.relativePath === selectedPath}
              onSelect={() => setSelectedPath(file.relativePath)}
            />
          ))}
          {visible.length === 0 && <li className="file-list-empty">No matching files.</li>}
        </ul>
        {(summary.truncated || summary.skippedDirs.length > 0) && (
          <div className="file-notes">
            {summary.truncated && (
              <p>
                Showing {summary.files.length} of {summary.totalFiles.toLocaleString()} files found.
              </p>
            )}
            {summary.skippedDirs.length > 0 && (
              <p title={summary.skippedDirs.join("\n")}>
                Skipped: {summary.skippedDirs.join(", ")}
              </p>
            )}
          </div>
        )}
      </div>

      {selected ? (
        <FileContent
          key={selected.relativePath}
          skillId={summary.skillId}
          rootPath={summary.rootPath}
          file={selected}
        />
      ) : (
        <ViewerState title="This skill folder has no files" />
      )}
    </div>
  );
}

function FileRow({
  file,
  selected,
  onSelect,
}: {
  file: SkillFileEntry;
  selected: boolean;
  onSelect: () => void;
}) {
  const Icon = CATEGORY_ICON[file.category];
  const directory = file.relativePath.slice(0, file.relativePath.length - file.name.length);

  return (
    <li>
      <button
        type="button"
        className={`file-row ${selected ? "is-selected" : ""} ${file.isSkillMd ? "is-skill-md" : ""}`}
        aria-current={selected ? "true" : undefined}
        title={`${file.relativePath} · ${file.category}`}
        onClick={onSelect}
      >
        <Icon aria-hidden="true" size={14} className={`category-${file.category}`} />
        <span className="file-name">
          {directory && <small>{directory}</small>}
          <span>{file.name}</span>
        </span>
        <span className="file-size tabular-nums">{formatSize(file.sizeBytes)}</span>
      </button>
    </li>
  );
}

function FileContent({
  skillId,
  rootPath,
  file,
}: {
  skillId: string;
  rootPath: string;
  file: SkillFileEntry;
}) {
  const [result, setResult] = useState<CommandResult<SkillFileContent> | null>(null);
  const [mode, setMode] = useState<"preview" | "raw">("preview");
  const [wrap, setWrap] = useState(false);

  useEffect(() => {
    let stale = false;
    void readSkillFile(skillId, file.relativePath).then((next) => {
      if (!stale) setResult(next);
    });
    return () => {
      stale = true;
    };
  }, [skillId, file.relativePath]);

  const data = result?.kind === "ok" ? result.data : null;
  const content = data?.content ?? null;
  const isMarkdown = file.category === "markdown";
  const showPreview = isMarkdown && mode === "preview";
  const separator = rootPath.includes("\\") ? "\\" : "/";
  const fullPath = [rootPath, ...file.relativePath.split("/")].join(separator);

  return (
    <div className="file-content">
      <div className="content-toolbar">
        <code className="content-path" title={file.relativePath}>{file.relativePath}</code>
        <span className="size-badge tabular-nums">{formatSize(data?.sizeBytes ?? file.sizeBytes)}</span>
        <div className="toolbar-actions">
          {isMarkdown && content !== null && (
            <div className="segmented" role="group" aria-label="View mode">
              {(["preview", "raw"] as const).map((value) => (
                <button
                  type="button"
                  key={value}
                  aria-pressed={mode === value}
                  onClick={() => setMode(value)}
                >
                  {value === "preview" ? "Preview" : "Raw"}
                </button>
              ))}
            </div>
          )}
          {content !== null && !showPreview && (
            <button
              type="button"
              className="toolbar-toggle"
              aria-pressed={wrap}
              onClick={() => setWrap(!wrap)}
            >
              <WrapText aria-hidden="true" size={13} />
              <span>Wrap</span>
            </button>
          )}
          <CopyButton
            value={content ?? ""}
            label="Copy content"
            title={data?.isTruncated ? "Copies only the shown portion" : undefined}
            disabled={content === null}
          />
          <CopyButton value={fullPath} label="Copy path" title={fullPath} />
        </div>
      </div>

      {data?.note && content !== null && <p className="content-note">{data.note}</p>}

      <div className="content-scroll" tabIndex={0} aria-label={`Content of ${file.relativePath}`}>
        {result === null ? (
          <ViewerState title="Reading file…" />
        ) : result.kind === "error" ? (
          <ViewerState title="This file could not be read" detail={result.message} />
        ) : content === null ? (
          <ViewerState
            title={data ? "Preview not available" : "File access is unavailable"}
            detail={data?.note ?? "Open the desktop app to read skill files."}
          />
        ) : content === "" ? (
          <ViewerState title="This file is empty" />
        ) : showPreview ? (
          <MarkdownPreview source={content} />
        ) : (
          <CodeView content={content} wrap={wrap} />
        )}
      </div>
    </div>
  );
}

function CodeView({ content, wrap }: { content: string; wrap: boolean }) {
  const lines = content.split(/\r\n|\r|\n/);
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();

  return (
    <div
      className={`code-view ${wrap ? "is-wrapped" : ""}`}
      style={{ ["--line-digits" as string]: String(lines.length).length }}
    >
      {lines.map((line, index) => (
        <div className="code-line" key={index}>
          <span className="line-number" aria-hidden="true">{index + 1}</span>
          <code>{line || "\u200b"}</code>
        </div>
      ))}
    </div>
  );
}
