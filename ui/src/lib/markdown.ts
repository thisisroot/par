export type InlineToken =
  | { type: "text"; text: string }
  | { type: "strong"; children: InlineToken[] }
  | { type: "em"; children: InlineToken[] }
  | { type: "del"; children: InlineToken[] }
  | { type: "code"; text: string }
  | { type: "link"; label: string; href: string };

export interface ListItemNode {
  checked?: boolean;
  inline: InlineToken[];
  children: MdBlock[];
}

export type MdBlock =
  | { type: "paragraph"; inline: InlineToken[] }
  | { type: "heading"; level: number; inline: InlineToken[] }
  | { type: "code"; lang: string; code: string }
  | { type: "blockquote"; blocks: MdBlock[] }
  | { type: "list"; ordered: boolean; start: number; items: ListItemNode[] }
  | { type: "table"; headers: InlineToken[][]; rows: InlineToken[][][] }
  | { type: "hr" };

/** Returns normalized http/https URL or null for unsafe schemes (javascript:, data:, file:, par:, etc.). */
export function sanitizeHttpUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed.toString();
    }
    return null;
  } catch {
    return null;
  }
}

/**
 * Parses inline markdown into safe AST tokens.
 * When `streaming` is true, unclosed `**`, `*`, `~~`, or `` ` `` at the end are treated as open formatting
 * so raw markers never flash while tokens arrive.
 */
export function parseInline(src: string, streaming = false): InlineToken[] {
  const tokens: InlineToken[] = [];
  let i = 0;
  let textBuf = "";

  const flushText = () => {
    if (textBuf.length > 0) {
      tokens.push({ type: "text", text: textBuf });
      textBuf = "";
    }
  };

  while (i < src.length) {
    // Escaped character
    if (src[i] === "\\" && i + 1 < src.length && /[\\`*_{}[\]()#+\-.!~|]/.test(src[i + 1])) {
      textBuf += src[i + 1];
      i += 2;
      continue;
    }

    // Inline code `...`
    if (src[i] === "`") {
      let ticks = 0;
      while (i + ticks < src.length && src[i + ticks] === "`") ticks++;
      const delim = "`".repeat(ticks);
      const close = src.indexOf(delim, i + ticks);
      if (close !== -1) {
        flushText();
        tokens.push({ type: "code", text: src.slice(i + ticks, close) });
        i = close + ticks;
        continue;
      }
      if (streaming) {
        flushText();
        const rest = src.slice(i + ticks);
        if (rest.length > 0) tokens.push({ type: "code", text: rest });
        i = src.length;
        continue;
      }
    }

    // Image ![alt](url) -> NEVER load images; show alt text as a safe link (or plain text)
    if (src[i] === "!" && src[i + 1] === "[") {
      const closeBracket = src.indexOf("]", i + 2);
      if (closeBracket !== -1 && src[closeBracket + 1] === "(") {
        const closeParen = findClosingParen(src, closeBracket + 2);
        if (closeParen !== -1) {
          flushText();
          const alt = src.slice(i + 2, closeBracket).trim();
          const rawUrl = src.slice(closeBracket + 2, closeParen).trim();
          const safe = sanitizeHttpUrl(rawUrl);
          if (safe) {
            tokens.push({ type: "link", label: alt || safe, href: safe });
          } else {
            tokens.push({ type: "text", text: alt || rawUrl });
          }
          i = closeParen + 1;
          continue;
        }
      }
    }

    // Link [label](url)
    if (src[i] === "[") {
      const closeBracket = src.indexOf("]", i + 1);
      if (closeBracket !== -1 && src[closeBracket + 1] === "(") {
        const closeParen = findClosingParen(src, closeBracket + 2);
        if (closeParen !== -1) {
          flushText();
          const label = src.slice(i + 1, closeBracket);
          const rawUrl = src.slice(closeBracket + 2, closeParen).trim();
          const safe = sanitizeHttpUrl(rawUrl);
          if (safe) {
            tokens.push({ type: "link", label: label || safe, href: safe });
          } else {
            // Unsafe scheme (e.g. javascript:) renders as inert text
            tokens.push({ type: "text", text: label || rawUrl });
          }
          i = closeParen + 1;
          continue;
        }
      }
    }

    // Bold **...** or __...__
    if ((src[i] === "*" && src[i + 1] === "*") || (src[i] === "_" && src[i + 1] === "_")) {
      const delim = src.slice(i, i + 2);
      const close = src.indexOf(delim, i + 2);
      if (close !== -1) {
        flushText();
        tokens.push({ type: "strong", children: parseInline(src.slice(i + 2, close), false) });
        i = close + 2;
        continue;
      }
      if (streaming) {
        flushText();
        const rest = src.slice(i + 2);
        if (rest.length > 0) {
          tokens.push({ type: "strong", children: parseInline(rest, true) });
        }
        i = src.length;
        continue;
      }
    }

    // Strikethrough ~~...~~
    if (src[i] === "~" && src[i + 1] === "~") {
      const close = src.indexOf("~~", i + 2);
      if (close !== -1) {
        flushText();
        tokens.push({ type: "del", children: parseInline(src.slice(i + 2, close), false) });
        i = close + 2;
        continue;
      }
      if (streaming) {
        flushText();
        const rest = src.slice(i + 2);
        if (rest.length > 0) {
          tokens.push({ type: "del", children: parseInline(rest, true) });
        }
        i = src.length;
        continue;
      }
    }

    // Italic *...* (single asterisk, not followed by whitespace)
    if (src[i] === "*" && src[i + 1] !== "*" && src[i + 1] !== " " && i + 1 < src.length) {
      const close = findSingleDelimiter(src, "*", i + 1);
      if (close !== -1) {
        flushText();
        tokens.push({ type: "em", children: parseInline(src.slice(i + 1, close), false) });
        i = close + 1;
        continue;
      }
      if (streaming) {
        flushText();
        const rest = src.slice(i + 1);
        if (rest.length > 0) {
          tokens.push({ type: "em", children: parseInline(rest, true) });
        }
        i = src.length;
        continue;
      }
    }

    // Bare autolink http:// or https://
    if (
      (src.startsWith("https://", i) || src.startsWith("http://", i)) &&
      (i === 0 || /[\s([<]/.test(src[i - 1]))
    ) {
      let end = i;
      while (end < src.length && !/[\s<>\]"]/.test(src[end])) end++;
      let raw = src.slice(i, end);
      // Trim trailing punctuation like ), ., ,, ;, :
      while (raw.length > 0 && /[.,;:!?)]$/.test(raw)) {
        if (raw.endsWith(")") && (raw.match(/\(/g)?.length ?? 0) >= (raw.match(/\)/g)?.length ?? 0)) {
          break;
        }
        raw = raw.slice(0, -1);
      }
      const safe = sanitizeHttpUrl(raw);
      if (safe) {
        flushText();
        tokens.push({ type: "link", label: raw, href: safe });
        i += raw.length;
        continue;
      }
    }

    textBuf += src[i];
    i++;
  }

  flushText();
  return tokens;
}

function findClosingParen(src: string, start: number): number {
  let depth = 0;
  for (let i = start; i < src.length; i++) {
    if (src[i] === "(") depth++;
    else if (src[i] === ")") {
      if (depth === 0) return i;
      depth--;
    } else if (src[i] === "\n") {
      return -1;
    }
  }
  return -1;
}

function findSingleDelimiter(src: string, ch: string, start: number): number {
  for (let i = start; i < src.length; i++) {
    if (src[i] === "\\" && i + 1 < src.length) {
      i++;
      continue;
    }
    if (src[i] === ch && src[i + 1] !== ch && src[i - 1] !== " ") {
      return i;
    }
  }
  return -1;
}

function splitTableRow(line: string): string[] {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|")) s = s.slice(0, -1);
  return s.split("|").map((c) => c.trim());
}

function isTableSeparator(line: string): boolean {
  const cells = splitTableRow(line);
  return cells.length > 0 && cells.every((c) => /^:?-{3,}:?$/.test(c));
}

function isHr(line: string): boolean {
  return /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/.test(line);
}

function matchListLine(line: string): {
  indent: number;
  ordered: boolean;
  start: number;
  checked?: boolean;
  content: string;
} | null {
  const m = /^(\s*)(?:([-*+])|(\d+)\.)\s+(.*)$/.exec(line);
  if (!m) return null;
  const indent = m[1].replace(/\t/g, "  ").length;
  const ordered = Boolean(m[3]);
  const start = m[3] ? Number(m[3]) : 1;
  let content = m[4];
  let checked: boolean | undefined;
  const task = /^\[([ xX])\]\s+(.*)$/.exec(content);
  if (task) {
    checked = task[1].toLowerCase() === "x";
    content = task[2];
  }
  return { indent, ordered, start, checked, content };
}

/**
 * Parses markdown into a list of block AST nodes.
 * Safe for untrusted model/web output: never produces raw HTML nodes.
 */
export function parseMarkdown(source: string, streaming = false): MdBlock[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  return parseLines(lines, streaming);
}

function parseLines(lines: string[], streaming: boolean): MdBlock[] {
  const blocks: MdBlock[] = [];
  let i = 0;

  const isLastLine = (idx: number) => streaming && idx >= lines.length - 1;

  while (i < lines.length) {
    const line = lines[i];

    // Blank line
    if (line.trim() === "") {
      i++;
      continue;
    }

    // Fenced code block ``` or ~~~ (unclosed fence stays open while streaming)
    const fenceMatch = /^\s{0,3}(`{3,}|~{3,})([^\n]*)$/.exec(line);
    if (fenceMatch) {
      const fenceChar = fenceMatch[1][0];
      const fenceLen = fenceMatch[1].length;
      const lang = fenceMatch[2].trim();
      const codeLines: string[] = [];
      i++;
      const closeRe = new RegExp(`^\\s{0,3}${fenceChar}{${fenceLen},}\\s*$`);
      while (i < lines.length && !closeRe.test(lines[i])) {
        codeLines.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++; // skip closing fence
      blocks.push({ type: "code", lang, code: codeLines.join("\n") });
      continue;
    }

    // Horizontal rule
    if (isHr(line)) {
      blocks.push({ type: "hr" });
      i++;
      continue;
    }

    // ATX Heading (# .. ######)
    const headingMatch = /^\s{0,3}(#{1,6})\s+(.+?)\s*#*$/.exec(line);
    if (headingMatch) {
      blocks.push({
        type: "heading",
        level: headingMatch[1].length,
        inline: parseInline(headingMatch[2], isLastLine(i))
      });
      i++;
      continue;
    }

    // Blockquote
    if (/^\s{0,3}>\s?/.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length && /^\s{0,3}>\s?/.test(lines[i])) {
        quoteLines.push(lines[i].replace(/^\s{0,3}>\s?/, ""));
        i++;
      }
      blocks.push({
        type: "blockquote",
        blocks: parseLines(quoteLines, streaming && i >= lines.length)
      });
      continue;
    }

    // GFM Table
    if (
      line.includes("|") &&
      i + 1 < lines.length &&
      lines[i + 1].includes("|") &&
      isTableSeparator(lines[i + 1])
    ) {
      const headerCells = splitTableRow(line).map((c) => parseInline(c, false));
      i += 2;
      const rows: InlineToken[][][] = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim() !== "") {
        const lastRow = isLastLine(i);
        rows.push(splitTableRow(lines[i]).map((c) => parseInline(c, lastRow)));
        i++;
      }
      blocks.push({ type: "table", headers: headerCells, rows });
      continue;
    }

    // List (bullet, numbered, task, nested)
    const listFirst = matchListLine(line);
    if (listFirst) {
      const baseIndent = listFirst.indent;
      const ordered = listFirst.ordered;
      const start = listFirst.start;
      const items: ListItemNode[] = [];

      while (i < lines.length) {
        const cur = matchListLine(lines[i]);
        if (!cur || cur.indent !== baseIndent || cur.ordered !== ordered) break;

        const itemLines = [cur.content];
        const nestedLines: string[] = [];
        i++;

        while (i < lines.length) {
          const next = lines[i];
          if (next.trim() === "") {
            // Look ahead: if next non-empty line is indented more, keep inside item
            let peek = i + 1;
            while (peek < lines.length && lines[peek].trim() === "") peek++;
            const peekIndent = peek < lines.length ? nextIndentOf(lines[peek]) : -1;
            if (peekIndent > baseIndent) {
              nestedLines.push("");
              i++;
              continue;
            }
            break;
          }
          const nextMatch = matchListLine(next);
          if (nextMatch && nextMatch.indent <= baseIndent) break;
          const nextInd = nextIndentOf(next);
          if (nextInd > baseIndent && (nextMatch || nestedLines.length > 0)) {
            nestedLines.push(stripIndent(next, baseIndent + 2));
            i++;
          } else if (nextInd > baseIndent) {
            itemLines.push(next.trim());
            i++;
          } else {
            break;
          }
        }

        const atEnd = streaming && i >= lines.length;
        items.push({
          checked: cur.checked,
          inline: parseInline(itemLines.join(" "), atEnd && nestedLines.length === 0),
          children: nestedLines.length > 0 ? parseLines(nestedLines, atEnd) : []
        });
      }

      blocks.push({ type: "list", ordered, start, items });
      continue;
    }

    // Paragraph (collect until blank line or start of another block)
    const paraLines: string[] = [line];
    i++;
    while (i < lines.length) {
      const next = lines[i];
      if (
        next.trim() === "" ||
        /^\s{0,3}(`{3,}|~{3,})/.test(next) ||
        /^\s{0,3}#{1,6}\s+/.test(next) ||
        /^\s{0,3}>\s?/.test(next) ||
        isHr(next) ||
        matchListLine(next) !== null
      ) {
        break;
      }
      if (
        next.includes("|") &&
        i + 1 < lines.length &&
        lines[i + 1].includes("|") &&
        isTableSeparator(lines[i + 1])
      ) {
        break;
      }
      paraLines.push(next);
      i++;
    }
    const atEnd = streaming && i >= lines.length;
    blocks.push({
      type: "paragraph",
      inline: parseInline(paraLines.join("\n"), atEnd)
    });
  }

  return blocks;
}

function nextIndentOf(line: string): number {
  const m = /^(\s*)/.exec(line);
  return m ? m[1].replace(/\t/g, "  ").length : 0;
}

function stripIndent(line: string, count: number): string {
  let removed = 0;
  let idx = 0;
  while (idx < line.length && removed < count) {
    if (line[idx] === "\t") {
      removed += 2;
      idx++;
    } else if (line[idx] === " ") {
      removed += 1;
      idx++;
    } else {
      break;
    }
  }
  return line.slice(idx);
}
