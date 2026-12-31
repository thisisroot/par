import { WELL_KNOWN_SITES } from "./wellKnownSites";

export interface VisitRecord {
  url: string;
  title: string;
  visitCount: number;
  typedCount: number;
  lastVisitMs: number;
}

export interface SuggestTabInput {
  id: string;
  title: string;
  url: string;
  pinned?: boolean;
  favicon?: string;
}

export interface SuggestShortcutInput {
  title: string;
  url: string;
}

export interface SuggestSearchKeyword {
  keyword: string;
  url: string;
}

export type SuggestRowKind = "complete" | "url" | "search" | "tab" | "pinned" | "visit" | "wellknown" | "ai";

export interface SuggestRow {
  id: string;
  kind: SuggestRowKind;
  title: string;
  subtitle: string;
  url?: string;
  tabId?: string;
  query?: string;
  hint?: string;
  iconLetter?: string;
  iconColor?: string;
  favicon?: string;
  removable?: boolean;
  /** The canonical URL stored in visits for removal */
  visitUrl?: string;
  /** Highlight prefix/words */
  matchQuery: string;
}

export interface BuildSuggestionsInput {
  query: string;
  emptyFocused: boolean;
  allowInline: boolean;
  activeTabId?: string;
  searchEngineName: string;
  searchKeywords: SuggestSearchKeyword[];
  openTabs: SuggestTabInput[];
  pinnedAndShortcuts: SuggestShortcutInput[];
  visits: VisitRecord[];
  nowMs?: number;
}

export interface BuildSuggestionsResult {
  rows: SuggestRow[];
  /** Inline completion suffix to append & select in the address bar (site host only, never path) */
  inlineCompletion: string;
  /** Full completed host if inlineCompletion is non-empty */
  inlineHost: string;
}

const HALF_LIFE_MS = 14 * 24 * 60 * 60 * 1000;

// Lowercase Cyrillic letters that visually resemble Latin letters (UTS #39 / Chromium spoof set).
const CYRILLIC_LATIN_CONFUSABLES = new Set<number>([
  0x0430, // а (a)
  0x0435, // е (e)
  0x043e, // о (o)
  0x0440, // р (p)
  0x0441, // с (c)
  0x0443, // у (y)
  0x0445, // х (x)
  0x0455, // ѕ (s)
  0x0456, // і (i)
  0x0458, // ј (j)
  0x0475, // ѵ (v)
  0x04bb, // һ (h)
  0x04c0, // Ӏ (I/l)
  0x04cf, // ӏ (l)
  0x0501, // ԁ (d)
  0x051b, // ԛ (q)
  0x051d, // ԝ (w)
]);

// Lowercase Greek letters that visually resemble Latin letters.
const GREEK_LATIN_CONFUSABLES = new Set<number>([
  0x03b1, // α (a)
  0x03b2, // β (b)
  0x03b5, // ε (e)
  0x03b7, // η (n)
  0x03b9, // ι (i)
  0x03ba, // κ (k)
  0x03bd, // ν (v)
  0x03bf, // ο (o)
  0x03c1, // ρ (p)
  0x03c2, // ς (c)
  0x03c4, // τ (t)
  0x03c5, // υ (u)
  0x03c7, // χ (x)
]);

function isCyrillicCp(cp: number): boolean {
  return (cp >= 0x0400 && cp <= 0x052f);
}

function isGreekCp(cp: number): boolean {
  return (cp >= 0x0370 && cp <= 0x03ff) || (cp >= 0x1f00 && cp <= 0x1fff);
}

function isLatinCp(cp: number): boolean {
  return (
    (cp >= 0x41 && cp <= 0x5a) ||
    (cp >= 0x61 && cp <= 0x7a) ||
    (cp >= 0x00c0 && cp <= 0x024f && cp !== 0x00d7 && cp !== 0x00f7)
  );
}

/** Detects mixed-script IDN look-alike labels (e.g. Cyrillic + Latin in the same label). */
export function hasMixedScriptLabel(host: string): boolean {
  for (const label of host.split(".")) {
    let hasLatin = false;
    let hasCyrillic = false;
    let hasGreek = false;
    let hasArabic = false;
    for (let i = 0; i < label.length; i++) {
      const cp = label.charCodeAt(i);
      if (isLatinCp(cp)) hasLatin = true;
      else if (isCyrillicCp(cp)) hasCyrillic = true;
      else if (isGreekCp(cp)) hasGreek = true;
      else if (cp >= 0x0600 && cp <= 0x06ff) hasArabic = true;
    }
    const scripts = [hasLatin, hasCyrillic, hasGreek, hasArabic].filter(Boolean).length;
    if (scripts > 1) return true;
  }
  return false;
}

/**
 * Detects whole-script Cyrillic or Greek labels where every letter looks like a Latin letter
 * and the TLD is not in that alphabet (e.g. `аррӏе.com` = `xn--80ak6aa92e.com`).
 */
export function hasWholeScriptConfusableLabel(host: string): boolean {
  const labels = host.toLowerCase().split(".").filter(Boolean);
  if (labels.length < 2) return false;
  const tld = labels[labels.length - 1];

  let tldHasCyrillic = false;
  let tldHasGreek = false;
  for (let i = 0; i < tld.length; i++) {
    const cp = tld.charCodeAt(i);
    if (isCyrillicCp(cp)) tldHasCyrillic = true;
    else if (isGreekCp(cp)) tldHasGreek = true;
  }

  for (let li = 0; li < labels.length - 1; li++) {
    const label = labels[li];
    let cyrCount = 0;
    let cyrAllConfusable = true;
    let grkCount = 0;
    let grkAllConfusable = true;

    for (let i = 0; i < label.length; i++) {
      const cp = label.charCodeAt(i);
      if (isCyrillicCp(cp)) {
        cyrCount++;
        if (!CYRILLIC_LATIN_CONFUSABLES.has(cp)) cyrAllConfusable = false;
      } else if (isGreekCp(cp)) {
        grkCount++;
        if (!GREEK_LATIN_CONFUSABLES.has(cp)) grkAllConfusable = false;
      }
    }

    if (cyrCount > 0 && cyrAllConfusable && !tldHasCyrillic) return true;
    if (grkCount > 0 && grkAllConfusable && !tldHasGreek) return true;
  }

  return false;
}

/** Formats a URL's host safely: if mixed-script look-alike, keeps punycode (`xn--`) form. */
/** RFC 3492 Punycode decoder for a single `xn--` label. Returns null on invalid input. */
function decodePunycodeLabel(label: string): string | null {
  if (!label.toLowerCase().startsWith("xn--")) return label;
  const input = label.slice(4);
  const base = 36;
  const tMin = 1;
  const tMax = 26;
  const skew = 38;
  const damp = 700;
  let n = 128;
  let bias = 72;
  let i = 0;

  const output: number[] = [];
  const delim = input.lastIndexOf("-");
  let pos = 0;
  if (delim > 0) {
    for (let j = 0; j < delim; j++) {
      const cp = input.charCodeAt(j);
      if (cp >= 0x80) return null;
      output.push(cp);
    }
    pos = delim + 1;
  }

  const adapt = (delta: number, numPoints: number, firstTime: boolean): number => {
    let d = firstTime ? Math.floor(delta / damp) : delta >> 1;
    d += Math.floor(d / numPoints);
    let k = 0;
    while (d > ((base - tMin) * tMax) >> 1) {
      d = Math.floor(d / (base - tMin));
      k += base;
    }
    return k + Math.floor(((base - tMin + 1) * d) / (d + skew));
  };

  while (pos < input.length) {
    const oldi = i;
    let w = 1;
    for (let k = base; ; k += base) {
      if (pos >= input.length) return null;
      const code = input.charCodeAt(pos++);
      let digit: number;
      if (code >= 0x30 && code <= 0x39) digit = code - 0x30 + 26;
      else if (code >= 0x41 && code <= 0x5a) digit = code - 0x41;
      else if (code >= 0x61 && code <= 0x7a) digit = code - 0x61;
      else return null;
      i += digit * w;
      const t = k <= bias ? tMin : k >= bias + tMax ? tMax : k - bias;
      if (digit < t) break;
      w *= base - t;
    }
    const outLen = output.length + 1;
    bias = adapt(i - oldi, outLen, oldi === 0);
    n += Math.floor(i / outLen);
    i %= outLen;
    if (n > 0x10ffff) return null;
    output.splice(i, 0, n);
    i++;
  }
  try {
    return String.fromCodePoint(...output);
  } catch {
    return null;
  }
}

function decodePunycodeHost(asciiHost: string): string {
  if (!asciiHost.includes("xn--")) return asciiHost;
  return asciiHost
    .split(".")
    .map((lbl) => decodePunycodeLabel(lbl) ?? lbl)
    .join(".");
}

/** Formats a URL's host safely: preserves non-default port, shows normal IDN readable, keeps punycode (`xn--`) for mixed-script or whole-script Latin-confusable look-alikes. */
export function safeDisplayHost(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    const asciiHostname = u.hostname.toLowerCase();
    const decoded = decodePunycodeHost(asciiHostname);
    const isSpoof = hasMixedScriptLabel(decoded) || hasWholeScriptConfusableLabel(decoded);
    const chosen = isSpoof ? asciiHostname : decoded;
    const clean = chosen.replace(/^www\./, "");
    return u.port ? `${clean}:${u.port}` : clean;
  } catch {
    return rawUrl.replace(/^https?:\/\//i, "").replace(/^www\./i, "").split("/")[0];
  }
}

export function safeDisplayUrl(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    const host = safeDisplayHost(rawUrl);
    const path = u.pathname === "/" && !u.search ? "" : u.pathname + u.search;
    return host + path;
  } catch {
    return rawUrl;
  }
}

function canonicalKey(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    const host = u.host.toLowerCase().replace(/^www\./, "");
    const path = u.pathname.replace(/\/+$/, "");
    return `${host}${path}${u.search}`.toLowerCase();
  } catch {
    return rawUrl.trim().toLowerCase().replace(/\/+$/, "");
  }
}

function originOf(rawUrl: string): string {
  try {
    const u = new URL(rawUrl);
    return u.origin;
  } catch {
    return rawUrl;
  }
}

function hashColor(host: string): string {
  const palette = ["#2563eb", "#7c3aed", "#0891b2", "#059669", "#d97706", "#e11d48", "#4f46e5", "#0284c7"];
  let h = 0;
  for (let i = 0; i < host.length; i++) h = (h * 31 + host.charCodeAt(i)) | 0;
  return palette[Math.abs(h) % palette.length];
}

function looksLikeDirectUrl(q: string): boolean {
  const s = q.trim();
  if (!s || /\s/.test(s)) return false;
  if (/^https?:\/\//i.test(s) || /^par:\/\//i.test(s)) return true;
  if (/^localhost(:\d+)?(\/|$)/i.test(s)) return true;
  if (/^\d{1,3}(\.\d{1,3}){3}(:\d+)?(\/|$)/.test(s)) return true;
  return /^[a-z0-9-]+(\.[a-z0-9-]+)+(\/|$)/i.test(s);
}

function normalizeToUrl(q: string): string {
  const s = q.trim();
  if (/^[a-z]+:\/\//i.test(s)) return s;
  if (/^(localhost|\d{1,3}(\.\d{1,3}){3})(:\d+)?(\/|$)/i.test(s)) return `http://${s}`;
  return `https://${s}`;
}

function matchTier(words: string[], host: string, title: string, path: string): number {
  const h = host.toLowerCase();
  const t = title.toLowerCase();
  const p = path.toLowerCase();
  const all = `${h} ${t} ${p}`;

  // All typed words must match somewhere
  for (const w of words) {
    if (!all.includes(w)) return -1;
  }

  const isWordStartIn = (str: string, w: string, sepRe: RegExp): boolean => {
    let idx = str.indexOf(w);
    while (idx !== -1) {
      if (idx === 0 || sepRe.test(str[idx - 1])) return true;
      idx = str.indexOf(w, idx + 1);
    }
    return false;
  };

  const wordStartRe = (w: string) =>
    isWordStartIn(t, w, /[\s\-_./:]/) || isWordStartIn(h, w, /[\-._:]/);

  const pathSegStart = (w: string) =>
    p.split("/").some((seg) => seg.length > 0 && seg.startsWith(w));

  const first = words[0];
  // Tier 3: start of host
  if (words.length === 1 && h.startsWith(first)) return 3;
  // Tier 2: start of a word in title or host
  if (words.every(wordStartRe)) return 2;
  // Tier 1: start of path part (all words at word start or path segment start)
  if (words.every((w) => wordStartRe(w) || pathSegStart(w))) return 1;
  // For 1-2 letter words, leave out matches in the middle of a word
  if (words.some((w) => w.length <= 2)) return -1;
  // Tier 0: substring match (only for 3+ letter words)
  return 0;
}

function recencyScore(typedCount: number, visitCount: number, lastVisitMs: number, now: number): number {
  const age = Math.max(0, now - lastVisitMs);
  const decay = Math.pow(0.5, age / HALF_LIFE_MS);
  return (typedCount * 3 + Math.max(1, visitCount)) * decay;
}

export function engineDisplayName(engine: string): string {
  switch (engine) {
    case "google": return "Google";
    case "bing": return "Bing";
    case "startpage": return "Startpage";
    case "custom": return "Custom search";
    default: return "DuckDuckGo";
  }
}

export function buildAddressSuggestions(input: BuildSuggestionsInput): BuildSuggestionsResult {
  const now = input.nowMs ?? Date.now();
  const raw = input.query;
  const trimmed = raw.trim();

  // Case A: Empty focused bar (Home or cleared text) -> up to 6 pinned & most used sites
  if (!trimmed) {
    if (!input.emptyFocused) {
      return { rows: [], inlineCompletion: "", inlineHost: "" };
    }
    const seen = new Set<string>();
    const rows: SuggestRow[] = [];

    for (const item of input.pinnedAndShortcuts) {
      if (rows.length >= 6) break;
      const key = canonicalKey(item.url);
      if (seen.has(key)) continue;
      seen.add(key);
      const host = safeDisplayHost(item.url);
      rows.push({
        id: `pin:${item.url}`,
        kind: "pinned",
        title: item.title || host,
        subtitle: safeDisplayUrl(item.url),
        url: item.url,
        iconLetter: (host[0] || "P").toUpperCase(),
        iconColor: hashColor(host),
        matchQuery: "",
      });
    }

    const sortedVisits = [...input.visits].sort((a, b) => {
      const diff = recencyScore(b.typedCount, b.visitCount, b.lastVisitMs, now) -
        recencyScore(a.typedCount, a.visitCount, a.lastVisitMs, now);
      return diff !== 0 ? diff : a.url.localeCompare(b.url);
    });
    for (const v of sortedVisits) {
      if (rows.length >= 6) break;
      const key = canonicalKey(v.url);
      if (seen.has(key)) continue;
      seen.add(key);
      const host = safeDisplayHost(v.url);
      rows.push({
        id: `visit:${v.url}`,
        kind: "visit",
        title: v.title || host,
        subtitle: safeDisplayUrl(v.url),
        url: v.url,
        visitUrl: v.url,
        removable: true,
        iconLetter: (host[0] || "V").toUpperCase(),
        iconColor: hashColor(host),
        matchQuery: "",
      });
    }

    for (const wk of WELL_KNOWN_SITES) {
      if (rows.length >= 6) break;
      const url = `https://${wk.host}`;
      const key = canonicalKey(url);
      if (seen.has(key)) continue;
      seen.add(key);
      rows.push({
        id: `wk:${wk.host}`,
        kind: "wellknown",
        title: wk.host,
        subtitle: wk.title,
        url,
        iconLetter: wk.host[0].toUpperCase(),
        iconColor: wk.color,
        matchQuery: "",
      });
    }

    return { rows, inlineCompletion: "", inlineHost: "" };
  }

  // Case B: Non-empty query
  const qLower = trimmed.toLowerCase();
  const hostPrefixQuery = qLower.replace(/^https?:\/\//, "").replace(/^www\./, "");
  const hasSpace = /\s/.test(trimmed);
  const words = qLower.split(/\s+/).filter(Boolean);

  // Check custom search keyword (e.g. "gh solidjs")
  let matchedKeyword: { kw: SuggestSearchKeyword; rest: string } | null = null;
  if (words.length >= 2) {
    const kw = input.searchKeywords.find((k) => k.keyword.toLowerCase() === words[0]);
    if (kw) {
      matchedKeyword = { kw, rest: trimmed.slice(words[0].length).trim() };
    }
  }

  // Collect ranked candidates across tabs, pinned, visits, well-known
  interface Candidate {
    priority: number; // tab=4, pinned=3, visit=2, wellknown=1
    tier: number;
    score: number;
    row: SuggestRow;
    host: string;
    origin: string;
    canonical: string;
    isSiteRoot: boolean;
  }

  const byCanonical = new Map<string, Candidate>();
  const addCandidate = (cand: Candidate) => {
    const existing = byCanonical.get(cand.canonical);
    if (!existing || cand.priority > existing.priority) {
      byCanonical.set(cand.canonical, cand);
    }
  };

  // 1. Open tabs in this workspace (exclude the tab the user is already on)
  for (const tab of input.openTabs) {
    if (input.activeTabId && tab.id === input.activeTabId) continue;
    if (!tab.url || tab.url.startsWith("par://")) continue;
    const host = safeDisplayHost(tab.url);
    const disp = safeDisplayUrl(tab.url);
    const path = disp.slice(host.length);
    const tier = matchTier(words, host, tab.title || "", path);
    if (tier < 0) continue;
    addCandidate({
      priority: 4,
      tier,
      score: 1000,
      host,
      origin: originOf(tab.url),
      canonical: canonicalKey(tab.url),
      isSiteRoot: path === "" || path === "/",
      row: {
        id: `tab:${tab.id}`,
        kind: "tab",
        title: tab.title || host,
        subtitle: disp,
        url: tab.url,
        tabId: tab.id,
        hint: "Switch to tab",
        favicon: tab.favicon,
        iconLetter: (host[0] || "T").toUpperCase(),
        iconColor: hashColor(host),
        matchQuery: trimmed,
      },
    });
  }

  // 2. Pinned tabs and Home shortcuts
  for (const pin of input.pinnedAndShortcuts) {
    if (!pin.url || pin.url.startsWith("par://")) continue;
    const host = safeDisplayHost(pin.url);
    const disp = safeDisplayUrl(pin.url);
    const path = disp.slice(host.length);
    const tier = matchTier(words, host, pin.title || "", path);
    if (tier < 0) continue;
    addCandidate({
      priority: 3,
      tier,
      score: 500,
      host,
      origin: originOf(pin.url),
      canonical: canonicalKey(pin.url),
      isSiteRoot: path === "" || path === "/",
      row: {
        id: `pin:${pin.url}`,
        kind: "pinned",
        title: pin.title || host,
        subtitle: disp,
        url: pin.url,
        iconLetter: (host[0] || "P").toUpperCase(),
        iconColor: hashColor(host),
        matchQuery: trimmed,
      },
    });
  }

  // 3. Visited pages (fast pre-filter avoids URL parsing for non-matching entries)
  for (const v of input.visits) {
    const uLow = v.url.toLowerCase();
    let tLow: string | null = null;
    let allPresent = true;
    for (let wi = 0; wi < words.length; wi++) {
      const w = words[wi];
      if (uLow.includes(w)) continue;
      if (tLow === null) tLow = (v.title || "").toLowerCase();
      if (!tLow.includes(w)) {
        allPresent = false;
        break;
      }
    }
    if (!allPresent) continue;
    const host = safeDisplayHost(v.url);
    const disp = safeDisplayUrl(v.url);
    const path = disp.slice(host.length);
    const tier = matchTier(words, host, v.title || "", path);
    if (tier < 0) continue;
    addCandidate({
      priority: 2,
      tier,
      score: recencyScore(v.typedCount, v.visitCount, v.lastVisitMs, now),
      host,
      origin: originOf(v.url),
      canonical: canonicalKey(v.url),
      isSiteRoot: path === "" || path === "/",
      row: {
        id: `visit:${v.url}`,
        kind: "visit",
        title: v.title || host,
        subtitle: disp,
        url: v.url,
        visitUrl: v.url,
        removable: true,
        iconLetter: (host[0] || "V").toUpperCase(),
        iconColor: hashColor(host),
        matchQuery: trimmed,
      },
    });
  }

  // 4. Well-known sites (only to fill free rows & inline completion)
  for (let i = 0; i < WELL_KNOWN_SITES.length; i++) {
    const wk = WELL_KNOWN_SITES[i];
    const tier = matchTier(words, wk.host, wk.title, "");
    if (tier < 0) continue;
    const url = `https://${wk.host}`;
    addCandidate({
      priority: 1,
      tier,
      score: Math.max(0.01, (350 - i) / 350),
      host: wk.host,
      origin: url,
      canonical: canonicalKey(url),
      isSiteRoot: true,
      row: {
        id: `wk:${wk.host}`,
        kind: "wellknown",
        title: wk.host,
        subtitle: wk.title,
        url,
        iconLetter: wk.host[0].toUpperCase(),
        iconColor: wk.color,
        matchQuery: trimmed,
      },
    });
  }

  const ranked = Array.from(byCanonical.values()).sort((a, b) => {
    if (b.tier !== a.tier) return b.tier - a.tier;
    const aUser = a.priority > 1 ? 1 : 0;
    const bUser = b.priority > 1 ? 1 : 0;
    if (bUser !== aUser) return bUser - aUser;
    if (b.score !== a.score) return b.score - a.score;
    if (b.priority !== a.priority) return b.priority - a.priority;
    return a.canonical.localeCompare(b.canonical);
  });

  // Determine inline completion (site host ONLY, never path, never with space)
  let inlineHost = "";
  let inlineCompletion = "";
  let inlineOrigin = "";
  let inlineSiteTitle = "";
  let inlineSiteColor = "";
  if (
    input.allowInline &&
    !hasSpace &&
    hostPrefixQuery.length > 0 &&
    !hostPrefixQuery.includes("/")
  ) {
    // Pick best host whose start matches hostPrefixQuery (prefer higher tier/score visits/pinned, then well-known)
    const hostCand = ranked.find(
      (c) => c.host.toLowerCase().startsWith(hostPrefixQuery) && c.host.length > hostPrefixQuery.length
    );
    if (hostCand) {
      inlineHost = hostCand.host;
      inlineCompletion = hostCand.host.slice(hostPrefixQuery.length);
      inlineOrigin = hostCand.origin;
      inlineSiteTitle = hostCand.row.kind === "wellknown" ? hostCand.row.subtitle : hostCand.row.title;
      inlineSiteColor = hostCand.row.iconColor || hashColor(hostCand.host);
    }
  }

  const rows: SuggestRow[] = [];
  const usedCanon = new Set<string>();

  // Row 1: ALWAYS exactly what Enter does!
  if (matchedKeyword) {
    const searchUrl = matchedKeyword.kw.url.replace("%s", encodeURIComponent(matchedKeyword.rest));
    rows.push({
      id: `search-kw:${trimmed}`,
      kind: "search",
      title: matchedKeyword.rest,
      subtitle: `Search ${matchedKeyword.kw.keyword}`,
      url: searchUrl,
      query: trimmed,
      hint: "Enter",
      matchQuery: matchedKeyword.rest,
    });
  } else if (inlineCompletion && inlineHost) {
    const completedUrl = inlineOrigin || `https://${inlineHost}`;
    usedCanon.add(canonicalKey(completedUrl));
    rows.push({
      id: `complete:${completedUrl}`,
      kind: "complete",
      title: inlineHost,
      subtitle: inlineSiteTitle && inlineSiteTitle.toLowerCase() !== inlineHost.toLowerCase() ? inlineSiteTitle : "",
      url: completedUrl,
      hint: "Enter",
      iconLetter: inlineHost[0].toUpperCase(),
      iconColor: inlineSiteColor || hashColor(inlineHost),
      matchQuery: hostPrefixQuery,
    });
  } else if (looksLikeDirectUrl(trimmed)) {
    const directUrl = normalizeToUrl(trimmed);
    const host = safeDisplayHost(directUrl);
    usedCanon.add(canonicalKey(directUrl));
    rows.push({
      id: `url:${directUrl}`,
      kind: "url",
      title: safeDisplayUrl(directUrl),
      subtitle: "Open address",
      url: directUrl,
      hint: "Enter",
      iconLetter: (host[0] || "W").toUpperCase(),
      iconColor: hashColor(host),
      matchQuery: trimmed,
    });
  } else {
    rows.push({
      id: `search:${trimmed}`,
      kind: "search",
      title: trimmed,
      subtitle: `Search with ${input.searchEngineName}`,
      query: trimmed,
      hint: "Enter",
      matchQuery: trimmed,
    });
  }

  // Always include a search row if Row 1 wasn't already a search row
  if (rows[0].kind !== "search") {
    rows.push({
      id: `search:${trimmed}`,
      kind: "search",
      title: trimmed,
      subtitle: `Search with ${input.searchEngineName}`,
      query: trimmed,
      matchQuery: trimmed,
    });
  }

  // Fill remaining up to 7 rows: genuine user matches (tabs, pinned, visits) first, well-known fills free slots
  const userMatches = ranked.filter((c) => c.priority > 1);
  const wellKnownMatches = ranked.filter((c) => c.priority === 1);
  for (const cand of [...userMatches, ...wellKnownMatches]) {
    if (rows.length >= 7) break;
    if (usedCanon.has(cand.canonical)) continue;
    usedCanon.add(cand.canonical);
    rows.push(cand.row);
  }

  // Last row after thin divider: Ask Par AI (Alt+Enter)
  rows.push({
    id: `ai:${trimmed}`,
    kind: "ai",
    title: "Ask Par AI",
    subtitle: trimmed,
    query: trimmed,
    hint: "Alt+Enter",
    matchQuery: trimmed,
  });

  return { rows, inlineCompletion, inlineHost };
}
