// A small Markdown subset parser. It only produces data, so untrusted files can
// never become HTML: the renderer turns every node into React elements and text.

export type Inline =
  | { type: "text"; value: string }
  | { type: "break" }
  | { type: "code"; value: string }
  | { type: "strong" | "em" | "del"; children: Inline[] }
  | { type: "link"; href: string | null; target: string; children: Inline[] }
  | { type: "image"; alt: string; target: string };

export type Align = "left" | "center" | "right" | undefined;

export interface ListItem {
  checked: boolean | null;
  blocks: Block[];
}

export type Block =
  | { type: "frontmatter"; entries: { key: string; value: string }[]; raw: string }
  | { type: "heading"; level: 1 | 2 | 3 | 4; slug: string; children: Inline[] }
  | { type: "paragraph"; children: Inline[] }
  | { type: "code"; language: string; code: string }
  | { type: "list"; ordered: boolean; start: number; tight: boolean; items: ListItem[] }
  | { type: "quote"; blocks: Block[] }
  | { type: "hr" }
  | { type: "table"; align: Align[]; header: Inline[][]; rows: Inline[][][] };

const MAX_DEPTH = 8;
const MAX_LINK_TEXT = 1000;
const MAX_LINK_TARGET = 2000;

const FENCE = /^( {0,3})(`{3,}|~{3,})[ \t]*([^`]*)$/;
const HEADING = /^ {0,3}(#{1,6})(?:[ \t]+(.*))?$/;
const RULE = /^ {0,3}([-*_])[ \t]*(?:\1[ \t]*){2,}$/;
const QUOTE = /^ {0,3}> ?/;
const LIST_MARKER = /^( {0,3})([-*+]|(\d{1,9})[.)])(?:( +)(.*))?$/;
const PUNCTUATION = /[!-/:-@[-`{-~]/;
const WORD = /[\p{L}\p{N}]/u;

/** Returns the href only for protocols that are safe to expose. */
export function safeHref(target: string): string | null {
  const value = target.trim();
  return value.startsWith("#") || /^(?:https?:\/\/|mailto:)/i.test(value) ? value : null;
}

export function parseMarkdown(source: string): Block[] {
  const lines = source.replace(/\r\n?/g, "\n").replace(/\t/g, "    ").split("\n");
  const blocks: Block[] = [];
  let body = lines;

  if (lines[0]?.trimEnd() === "---") {
    const end = lines.findIndex((line, index) => index > 0 && /^(?:---|\.\.\.)\s*$/.test(line));
    if (end > 0) {
      blocks.push(parseFrontmatter(lines.slice(1, end)));
      body = lines.slice(end + 1);
    }
  }

  return blocks.concat(parseBlocks(body, 0, new Map()));
}

function parseFrontmatter(lines: string[]): Block {
  const entries: { key: string; value: string }[] = [];
  let pendingBlankLines = 0;
  for (const line of lines) {
    const match = /^([A-Za-z0-9_.-]+):(.*)$/.exec(line);
    if (match) {
      entries.push({ key: match[1], value: unquote(match[2].trim()) });
      pendingBlankLines = 0;
    } else if (!line.trim()) {
      if (entries.length) pendingBlankLines += 1;
    } else if (!line.startsWith("#") && entries.length) {
      const entry = entries[entries.length - 1];
      const separator = "\n".repeat(1 + pendingBlankLines);
      entry.value = entry.value
        ? `${entry.value}${separator}${line.trimEnd()}`
        : `${"\n".repeat(pendingBlankLines)}${line.trimEnd()}`;
      pendingBlankLines = 0;
    }
  }
  return { type: "frontmatter", entries, raw: lines.join("\n") };
}

function unquote(value: string) {
  if (/^[>|][+-]?\d*$/.test(value)) return "";
  const quote = value[0];
  return value.length > 1 && (quote === '"' || quote === "'") && value.endsWith(quote)
    ? value.slice(1, -1)
    : value;
}

function indentOf(line: string) {
  return line.length - line.trimStart().length;
}

function isDelimiterRow(line: string | undefined) {
  if (!line || !line.includes("-") || !line.includes("|")) return false;
  return splitRow(line).every((cell) => /^:?-+:?$/.test(cell));
}

function splitRow(line: string) {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|") && !row.endsWith("\\|")) row = row.slice(0, -1);
  return row.split(/(?<!\\)\|/).map((cell) => cell.trim().replace(/\\\|/g, "|"));
}

function startsBlock(lines: string[], index: number) {
  const line = lines[index];
  const marker = LIST_MARKER.exec(line);
  return (
    FENCE.test(line) ||
    HEADING.test(line) ||
    RULE.test(line) ||
    QUOTE.test(line) ||
    // As in CommonMark, only a list starting at 1 may interrupt a paragraph.
    Boolean(marker?.[5] && (marker[3] === undefined || marker[3] === "1")) ||
    (line.includes("|") && isDelimiterRow(lines[index + 1]))
  );
}

function parseBlocks(lines: string[], depth: number, slugs: Map<string, number>): Block[] {
  if (depth > MAX_DEPTH) {
    return [{ type: "paragraph", children: [{ type: "text", value: lines.join("\n") }] }];
  }

  const blocks: Block[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    const fence = FENCE.exec(line);
    if (fence) {
      const [, indent, marker, info] = fence;
      const code: string[] = [];
      index += 1;
      while (index < lines.length) {
        const next = lines[index].trim();
        if (next.startsWith(marker) && next === marker[0].repeat(next.length)) break;
        code.push(lines[index].slice(Math.min(indent.length, indentOf(lines[index]))));
        index += 1;
      }
      index += 1;
      blocks.push({ type: "code", language: info.trim().split(/\s+/)[0], code: code.join("\n") });
      continue;
    }

    if (line.startsWith("    ")) {
      const code: string[] = [];
      while (index < lines.length && (lines[index].startsWith("    ") || !lines[index].trim())) {
        code.push(lines[index].slice(4));
        index += 1;
      }
      blocks.push({ type: "code", language: "", code: code.join("\n").trimEnd() });
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      const children = parseInline(stripClosingHashes(heading[2] ?? ""));
      blocks.push({
        type: "heading",
        level: Math.min(heading[1].length, 4) as 1 | 2 | 3 | 4,
        slug: slugify(plainText(children), slugs),
        children,
      });
      index += 1;
      continue;
    }

    if (RULE.test(line)) {
      blocks.push({ type: "hr" });
      index += 1;
      continue;
    }

    if (QUOTE.test(line)) {
      const quoted: string[] = [];
      while (index < lines.length && lines[index].trim()) {
        if (QUOTE.test(lines[index])) quoted.push(lines[index].replace(QUOTE, ""));
        else if (!startsBlock(lines, index)) quoted.push(lines[index]);
        else break;
        index += 1;
      }
      blocks.push({ type: "quote", blocks: parseBlocks(quoted, depth + 1, slugs) });
      continue;
    }

    if (LIST_MARKER.test(line)) {
      index = parseList(lines, index, depth, slugs, blocks);
      continue;
    }

    if (line.includes("|") && isDelimiterRow(lines[index + 1])) {
      const header = splitRow(line);
      const align: Align[] = splitRow(lines[index + 1]).map((cell) => {
        if (cell.endsWith(":")) return cell.startsWith(":") ? "center" : "right";
        return cell.startsWith(":") ? "left" : undefined;
      });
      const rows: Inline[][][] = [];
      index += 2;
      while (index < lines.length && lines[index].trim() && lines[index].includes("|")) {
        const cells = splitRow(lines[index]);
        rows.push(header.map((_, column) => parseInline(cells[column] ?? "")));
        index += 1;
      }
      blocks.push({ type: "table", align, header: header.map((cell) => parseInline(cell)), rows });
      continue;
    }

    let text = "";
    do {
      const current = lines[index];
      const trimmed = current.trim();
      const hardBreak = current.endsWith("  ") || trimmed.endsWith("\\");
      const content = trimmed.endsWith("\\") ? trimmed.slice(0, -1) : trimmed;
      text += content;
      index += 1;
      if (index < lines.length && lines[index].trim() && !startsBlock(lines, index)) {
        text += hardBreak ? "\n" : " ";
      } else {
        break;
      }
    } while (index < lines.length);
    blocks.push({ type: "paragraph", children: parseInline(text) });
  }
  return blocks;
}

function parseList(
  lines: string[],
  start: number,
  depth: number,
  slugs: Map<string, number>,
  blocks: Block[],
) {
  const first = LIST_MARKER.exec(lines[start])!;
  const baseIndent = first[1].length;
  const ordered = first[3] !== undefined;
  const items: ListItem[] = [];
  let tight = true;
  let index = start;

  while (index < lines.length) {
    const marker = LIST_MARKER.exec(lines[index]);
    if (!marker || marker[1].length > baseIndent || (marker[3] !== undefined) !== ordered) break;
    if (RULE.test(lines[index])) break;

    const spaces = marker[4]?.length ?? 1;
    const contentIndent = marker[1].length + marker[2].length + (spaces > 4 ? 1 : spaces);
    const content = [marker[5] ?? ""];
    index += 1;

    let blank = false;
    while (index < lines.length) {
      const next = lines[index];
      if (!next.trim()) {
        blank = true;
        content.push("");
      } else if (indentOf(next) > baseIndent) {
        if (blank && content.some((item) => item.trim())) tight = false;
        blank = false;
        content.push(next.slice(Math.min(indentOf(next), contentIndent)));
      } else if (!blank && !LIST_MARKER.test(next) && !startsBlock(lines, index)) {
        content.push(next.trim());
      } else {
        break;
      }
      index += 1;
    }
    if (blank && index < lines.length) {
      const sibling = LIST_MARKER.exec(lines[index]);
      if (sibling && (sibling[3] !== undefined) === ordered) tight = false;
    }

    const task = /^\[([ xX])\][ \t]+/.exec(content[0]);
    if (task) content[0] = content[0].slice(task[0].length);
    items.push({
      checked: task ? task[1] !== " " : null,
      blocks: parseBlocks(content, depth + 1, slugs),
    });
  }

  blocks.push({ type: "list", ordered, start: ordered ? Number(first[3]) : 1, tight, items });
  return index;
}

function stripClosingHashes(value: string) {
  const text = value.trimEnd();
  let end = text.length;
  while (end > 0 && text[end - 1] === "#") end -= 1;
  return end === 0 || text[end - 1] === " " ? text.slice(0, end).trimEnd() : text;
}

function slugify(text: string, slugs: Map<string, number>) {
  const base = text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-");
  const count = slugs.get(base) ?? 0;
  slugs.set(base, count + 1);
  return count ? `${base}-${count}` : base;
}

function plainText(nodes: Inline[]): string {
  return nodes
    .map((node) => {
      if (node.type === "text" || node.type === "code") return node.value;
      if (node.type === "image") return node.alt;
      return node.type === "break" ? " " : plainText(node.children);
    })
    .join("");
}

/** Index of the bracket that closes the one at `open`, within `limit` characters. */
function matchingBracket(text: string, open: number, pair: "[]" | "()", limit: number) {
  let depth = 0;
  const end = Math.min(text.length, open + limit);
  for (let index = open; index < end; index += 1) {
    if (text[index] === "\\") index += 1;
    else if (text[index] === pair[0]) depth += 1;
    else if (text[index] === pair[1] && --depth === 0) return index;
  }
  return -1;
}

function parseInline(text: string, depth = 0): Inline[] {
  if (depth > MAX_DEPTH) return [{ type: "text", value: text }];

  const nodes: Inline[] = [];
  // Delimiters already known to have no closer, so long inputs are not rescanned.
  const unclosed = new Set<string>();
  let buffer = "";
  let index = 0;

  function flush() {
    if (buffer) nodes.push({ type: "text", value: buffer });
    buffer = "";
  }

  function push(node: Inline, next: number) {
    flush();
    nodes.push(node);
    index = next;
  }

  while (index < text.length) {
    const char = text[index];

    if (char === "\\" && PUNCTUATION.test(text[index + 1] ?? "")) {
      buffer += text[index + 1];
      index += 2;
      continue;
    }

    if (char === "\n") {
      push({ type: "break" }, index + 1);
      continue;
    }

    if (char === "`") {
      let length = 1;
      while (text[index + length] === "`") length += 1;
      const ticks = "`".repeat(length);
      let close = unclosed.has(ticks) ? -1 : text.indexOf(ticks, index + length);
      while (close !== -1 && (text[close + length] === "`" || text[close - 1] === "`")) {
        close = text.indexOf(ticks, close + 1);
      }
      if (close !== -1) {
        let value = text.slice(index + length, close);
        if (value.startsWith(" ") && value.endsWith(" ") && value.trim()) value = value.slice(1, -1);
        push({ type: "code", value }, close + length);
      } else {
        unclosed.add(ticks);
        buffer += ticks;
        index += length;
      }
      continue;
    }

    const isImage = char === "!" && text[index + 1] === "[";
    if (char === "[" || isImage) {
      const open = isImage ? index + 1 : index;
      const labelEnd = matchingBracket(text, open, "[]", MAX_LINK_TEXT);
      if (labelEnd !== -1 && text[labelEnd + 1] === "(") {
        const targetEnd = matchingBracket(text, labelEnd + 1, "()", MAX_LINK_TARGET);
        if (targetEnd !== -1) {
          const label = text.slice(open + 1, labelEnd);
          const inside = text.slice(labelEnd + 2, targetEnd).trim();
          const target = inside.startsWith("<")
            ? inside.slice(1, inside.indexOf(">"))
            : inside.split(/\s/)[0];
          push(
            isImage
              ? { type: "image", alt: label, target }
              : {
                  type: "link",
                  href: safeHref(target),
                  target,
                  children: parseInline(label, depth + 1),
                },
            targetEnd + 1,
          );
          continue;
        }
      }
    }

    if (char === "<") {
      const autolink = /<((?:https?:\/\/|mailto:)[^<>\s]*)>/iy;
      autolink.lastIndex = index;
      const match = autolink.exec(text);
      if (match) {
        push(linkTo(match[1]), autolink.lastIndex);
        continue;
      }
    }

    if ((char === "h" || char === "H") && !WORD.test(text[index - 1] ?? "")) {
      const bare = /https?:\/\/[^\s<>"'`]+/iy;
      bare.lastIndex = index;
      const match = bare.exec(text);
      if (match) {
        const url = trimUrl(match[0]);
        push(linkTo(url), index + url.length);
        continue;
      }
    }

    if (char === "*" || char === "_" || char === "~") {
      let run = 1;
      while (text[index + run] === char) run += 1;
      const length = char === "~" ? 2 : Math.min(run, 3);
      const delimiter = char.repeat(length);
      const opens =
        run >= length &&
        /\S/.test(text[index + run] ?? "") &&
        !(char === "_" && WORD.test(text[index - 1] ?? ""));
      const close = opens && !unclosed.has(delimiter)
        ? closingDelimiter(text, delimiter, index + length)
        : -1;
      if (close !== -1) {
        const children = parseInline(text.slice(index + length, close), depth + 1);
        const node: Inline =
          char === "~"
            ? { type: "del", children }
            : length === 3
              ? { type: "strong", children: [{ type: "em", children }] }
              : { type: length === 2 ? "strong" : "em", children };
        push(node, close + length);
      } else {
        if (opens) unclosed.add(delimiter);
        buffer += char.repeat(run);
        index += run;
      }
      continue;
    }

    buffer += char;
    index += 1;
  }

  flush();
  return nodes;
}

function closingDelimiter(text: string, delimiter: string, from: number) {
  const char = delimiter[0];
  let close = text.indexOf(delimiter, from + 1);
  while (close !== -1) {
    // Skip over a longer run so `*a **b** c*` pairs the outer asterisks.
    let end = close + 1;
    while (text[end] === char) end += 1;
    let start = close;
    while (text[start - 1] === char) start -= 1;
    const length = end - start;
    const fits = length === delimiter.length || (length > delimiter.length && length >= 3);
    const closes =
      /\S/.test(text[start - 1] ?? "") &&
      text[start - 1] !== "\\" &&
      !(char === "_" && WORD.test(text[end] ?? ""));
    if (fits && closes) return end - delimiter.length;
    close = text.indexOf(delimiter, end);
  }
  return -1;
}

function trimUrl(url: string) {
  let result = url;
  while (result.length) {
    const last = result[result.length - 1];
    const unbalanced =
      last === ")" && result.split(")").length > result.split("(").length;
    if (!unbalanced && !".,;:!?]*_~".includes(last)) break;
    result = result.slice(0, -1);
  }
  return result;
}

function linkTo(url: string): Inline {
  return { type: "link", href: safeHref(url), target: url, children: [{ type: "text", value: url }] };
}
