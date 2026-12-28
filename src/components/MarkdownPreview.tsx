import { Fragment, useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { parseMarkdown, type Block, type Inline } from "../lib/markdown";
import { CopyButton } from "./ui";

type LinkHandler = (event: MouseEvent, href: string) => void;

function formatFrontmatterValue(value: string) {
  const lines = value.split("\n");
  const hasNestedYamlEntries = lines.some((line) => {
    const trimmed = line.trimStart();
    return (
      trimmed.length < line.length &&
      /^(?:[A-Za-z0-9_.-]+:\s*|[-?]\s)/.test(trimmed)
    );
  });
  const normalized = lines.map((line) => line.trim());

  if (hasNestedYamlEntries) {
    return normalized.join("\n").replace(/\n{3,}/g, "\n\n").trim();
  }

  return normalized
    .join("\n")
    .trim()
    .split(/\n{2,}/)
    .map((paragraph) => paragraph.split("\n").filter(Boolean).join(" "))
    .join("\n\n");
}

export function MarkdownPreview({ source }: { source: string }) {
  const blocks = useMemo(() => parseMarkdown(source), [source]);
  const container = useRef<HTMLDivElement>(null);
  const [notice, setNotice] = useState("");

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 2200);
    return () => window.clearTimeout(timer);
  }, [notice]);

  // Links never navigate: that would replace the app inside its own window.
  const followLink: LinkHandler = (event, href) => {
    event.preventDefault();
    if (href.startsWith("#")) {
      let slug = href.slice(1);
      try {
        slug = decodeURIComponent(slug);
      } catch {
        // Keep the literal fragment when it is not valid percent-encoding.
      }
      const headings = container.current?.querySelectorAll<HTMLElement>("[data-slug]") ?? [];
      [...headings]
        .find((heading) => heading.dataset.slug === slug.toLowerCase())
        ?.scrollIntoView({ block: "start" });
      return;
    }
    navigator.clipboard.writeText(href).then(
      () => setNotice(`Link copied: ${href}`),
      () => setNotice(`Could not copy link: ${href}`),
    );
  };

  return (
    <div className="markdown-preview" ref={container}>
      <Blocks blocks={blocks} onLink={followLink} />
      <div className={`link-notice ${notice ? "is-visible" : ""}`} role="status">{notice}</div>
    </div>
  );
}

function Blocks({
  blocks,
  onLink,
  tight = false,
}: {
  blocks: Block[];
  onLink: LinkHandler;
  tight?: boolean;
}) {
  return blocks.map((block, index) => {
    switch (block.type) {
      case "frontmatter":
        return (
          <details className="md-frontmatter" key={index} open>
            <summary>Frontmatter</summary>
            {block.entries.length ? (
              <dl>
                {block.entries.map((entry, position) => (
                  <div key={position}>
                    <dt>{entry.key}</dt>
                  <dd>{formatFrontmatterValue(entry.value) || "—"}</dd>
                  </div>
                ))}
              </dl>
            ) : (
              <pre>{block.raw}</pre>
            )}
          </details>
        );
      case "heading": {
        const Tag = `h${block.level}` as const;
        return (
          <Tag key={index} data-slug={block.slug}>
            <Inlines nodes={block.children} onLink={onLink} />
          </Tag>
        );
      }
      case "paragraph": {
        const content = <Inlines nodes={block.children} onLink={onLink} />;
        return tight ? <Fragment key={index}>{content}</Fragment> : <p key={index}>{content}</p>;
      }
      case "code":
        return (
          <div className="md-code" key={index}>
            <div className="md-code-bar">
              <span>{block.language || "text"}</span>
              <CopyButton value={block.code} label="Copy code" iconOnly />
            </div>
            <pre><code>{block.code}</code></pre>
          </div>
        );
      case "list": {
        const items = block.items.map((item, position) => (
          <li key={position} className={item.checked === null ? undefined : "md-task"}>
            {item.checked !== null && (
              <input type="checkbox" checked={item.checked} disabled aria-label="Task" />
            )}
            <Blocks blocks={item.blocks} onLink={onLink} tight={block.tight} />
          </li>
        ));
        return block.ordered
          ? <ol key={index} start={block.start}>{items}</ol>
          : <ul key={index}>{items}</ul>;
      }
      case "quote":
        return (
          <blockquote key={index}>
            <Blocks blocks={block.blocks} onLink={onLink} />
          </blockquote>
        );
      case "hr":
        return <hr key={index} />;
      case "table":
        return (
          <div className="md-table" key={index}>
            <table>
              <thead>
                <tr>
                  {block.header.map((cell, column) => (
                    <th key={column} style={{ textAlign: block.align[column] }}>
                      <Inlines nodes={cell} onLink={onLink} />
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {block.rows.map((row, position) => (
                  <tr key={position}>
                    {row.map((cell, column) => (
                      <td key={column} style={{ textAlign: block.align[column] }}>
                        <Inlines nodes={cell} onLink={onLink} />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
    }
  });
}

function Inlines({ nodes, onLink }: { nodes: Inline[]; onLink: LinkHandler }) {
  return nodes.map((node, index) => {
    switch (node.type) {
      case "text":
        return <Fragment key={index}>{node.value}</Fragment>;
      case "break":
        return <br key={index} />;
      case "code":
        return <code key={index}>{node.value}</code>;
      case "strong":
      case "em":
      case "del":
        return (
          <node.type key={index}>
            <Inlines nodes={node.children} onLink={onLink} />
          </node.type>
        );
      case "image":
        return (
          <span className="md-image" key={index} title={node.target}>
            Image: {node.alt || node.target}
          </span>
        );
      case "link": {
        const href = node.href;
        if (!href) {
          return (
            <span className="md-dead-link" key={index} title={node.target}>
              <Inlines nodes={node.children} onLink={onLink} />
            </span>
          );
        }
        return (
          <a
            key={index}
            href={href}
            title={href.startsWith("#") ? href : `${href}\nClick to copy`}
            onClick={(event) => onLink(event, href)}
            onAuxClick={(event) => event.preventDefault()}
          >
            <Inlines nodes={node.children} onLink={onLink} />
          </a>
        );
      }
    }
  });
}
