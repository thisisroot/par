import { describe, expect, it } from "vitest";
import {
  buildAddressSuggestions,
  hasMixedScriptLabel,
  safeDisplayHost,
  safeDisplayUrl,
  type VisitRecord,
} from "./addressSuggest";

describe("addressSuggest", () => {
  it("completes 'g' to github.com on first run with zero visits and includes search + Ask Par AI", () => {
    const res = buildAddressSuggestions({
      query: "g",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [{ keyword: "gh", url: "https://github.com/search?q=%s" }],
      openTabs: [],
      pinnedAndShortcuts: [],
      visits: [],
    });

    expect(res.inlineHost).toBe("github.com");
    expect(res.inlineCompletion).toBe("ithub.com");
    expect(res.rows[0].kind).toBe("complete");
    expect(res.rows[0].url).toBe("https://github.com");
    expect(res.rows[0].hint).toBe("Enter");
    expect(res.rows[1].kind).toBe("search");
    expect(res.rows[1].subtitle).toBe("Search with DuckDuckGo");
    expect(res.rows[res.rows.length - 1].kind).toBe("ai");
    expect(res.rows[res.rows.length - 1].hint).toBe("Alt+Enter");
    expect(res.rows.filter((r) => r.kind !== "ai").length).toBeLessThanOrEqual(7);
  });

  it("deduplicates by canonical URL with priority tab > pinned > visit > well-known and excludes activeTabId", () => {
    const res = buildAddressSuggestions({
      query: "git",
      emptyFocused: false,
      allowInline: false,
      activeTabId: "t-active",
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [
        { id: "t-active", title: "GitHub Active", url: "https://github.com/active" },
        { id: "t1", title: "GitHub Home", url: "https://github.com/" },
      ],
      pinnedAndShortcuts: [{ title: "GitHub Pin", url: "https://www.github.com" }],
      visits: [{ url: "https://github.com", title: "GitHub", visitCount: 20, typedCount: 5, lastVisitMs: Date.now() }],
    });
    const ghHomeRows = res.rows.filter((r) => r.url === "https://github.com/");
    expect(ghHomeRows.length).toBe(1);
    expect(ghHomeRows[0].kind).toBe("tab");
    expect(ghHomeRows[0].hint).toBe("Switch to tab");
    // Active tab must never be offered as "Switch to tab"
    expect(res.rows.some((r) => r.tabId === "t-active")).toBe(false);
  });

  it("preserves http scheme and non-default port in display and inline completion", () => {
    expect(safeDisplayHost("http://localhost:3000/app")).toBe("localhost:3000");
    expect(safeDisplayUrl("http://127.0.0.1:18795/g")).toBe("127.0.0.1:18795/g");

    const res = buildAddressSuggestions({
      query: "loc",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [],
      pinnedAndShortcuts: [],
      visits: [
        { url: "http://localhost:3000/dashboard", title: "Local App", visitCount: 10, typedCount: 3, lastVisitMs: Date.now() },
      ],
    });
    expect(res.inlineHost).toBe("localhost:3000");
    expect(res.inlineCompletion).toBe("alhost:3000");
    expect(res.rows[0].kind).toBe("complete");
    expect(res.rows[0].url).toBe("http://localhost:3000");
  });

  it("excludes middle-of-word matches for 1-2 letter queries so 'Local Page' does not rank for 'g'", () => {
    const res = buildAddressSuggestions({
      query: "g",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [{ id: "t-local", title: "Local Page", url: "http://127.0.0.1:18795/" }],
      pinnedAndShortcuts: [],
      visits: [],
    });
    expect(res.rows.some((r) => r.tabId === "t-local")).toBe(false);
    expect(res.rows[0].title).toBe("github.com");
  });

  it("ranks genuine visited page title/path matches ahead of well-known sites for 2-letter queries", () => {
    const res = buildAddressSuggestions({
      query: "ne",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [],
      pinnedAndShortcuts: [],
      visits: [
        { url: "http://127.0.0.1:18791/new", title: "New Local Page", visitCount: 1, typedCount: 1, lastVisitMs: Date.now() },
      ],
    });
    const newRow = res.rows.find((r) => r.url === "http://127.0.0.1:18791/new");
    expect(newRow).toBeDefined();
    expect(newRow?.subtitle).toBe("127.0.0.1:18791/new");
  });

  it("shows readable normal international domains and keeps punycode for mixed-script and whole-script look-alikes", () => {
    // Cyrillic 'а' (\u0430) mixed with Latin 'pple.com'
    expect(hasMixedScriptLabel("\u0430pple.com")).toBe(true);
    expect(hasMixedScriptLabel("github.com")).toBe(false);
    expect(hasMixedScriptLabel("münchen.de")).toBe(false);
    // Normal Latin-extended IDN (münchen.de) decodes to readable Unicode
    expect(safeDisplayHost("https://xn--mnchen-3ya.de/info")).toBe("münchen.de");
    // Mixed-script look-alike (Cyrillic а + Latin pple.com = xn--pple-43d.com) stays punycode
    expect(safeDisplayHost("https://xn--pple-43d.com/login")).toBe("xn--pple-43d.com");
    // Whole-script Cyrillic look-alike (аррӏе.com = xn--80ak6aa92e.com) stays punycode on non-Cyrillic TLD
    expect(safeDisplayHost("https://xn--80ak6aa92e.com/")).toBe("xn--80ak6aa92e.com");
    // Whole-script Greek look-alike (ορρο.com = xn--0xaafa.com) stays punycode on non-Greek TLD
    expect(safeDisplayHost("https://\u03bf\u03c1\u03c1\u03bf.com/")).toBe("xn--0xaafa.com");
    // Normal Greek name (ελλάδα.gr) stays readable
    expect(safeDisplayHost("https://\u03b5\u03bb\u03bb\u03ac\u03b4\u03b1.gr/")).toBe("ελλάδα.gr");
    // Normal Russian name (привет.com and яндекс.рф) stays readable
    expect(safeDisplayHost("https://\u043f\u0440\u0438\u0432\u0435\u0442.com/")).toBe("привет.com");
    expect(safeDisplayHost("https://\u044f\u043d\u0434\u0435\u043a\u0441.\u0440\u0444/")).toBe("яндекс.рф");
    // Cyrillic confusable letters on a Cyrillic TLD (.рф) stays readable
    expect(safeDisplayHost("https://\u0430\u0440\u0440\u04cf\u0435.\u0440\u0444/")).toBe("аррӏе.рф");
    // Normal Persian name (فروشگاه.ir / تست.ir) stays readable
    expect(safeDisplayHost("https://\u062a\u0633\u062a.ir/")).toBe("تست.ir");
    expect(safeDisplayHost("https://\u0641\u0631\u0648\u0634\u06af\u0627\u0647.com/")).toBe("فروشگاه.com");
  });

  it("matches 5,000 visits in under 8 ms", () => {
    const now = Date.now();
    const visits: VisitRecord[] = [];
    for (let i = 0; i < 5000; i++) {
      visits.push({
        url: `https://site${i}.example.com/path/item-${i}`,
        title: `Example Page Number ${i} Documentation`,
        visitCount: (i % 40) + 1,
        typedCount: i % 5,
        lastVisitMs: now - (i % 60) * 86_400_000,
      });
    }
    // Warm up JIT once
    buildAddressSuggestions({
      query: "site42",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [],
      pinnedAndShortcuts: [],
      visits,
      nowMs: now,
    });

    const t0 = performance.now();
    const res = buildAddressSuggestions({
      query: "site42",
      emptyFocused: false,
      allowInline: true,
      searchEngineName: "DuckDuckGo",
      searchKeywords: [],
      openTabs: [],
      pinnedAndShortcuts: [],
      visits,
      nowMs: now,
    });
    const dt = performance.now() - t0;
    console.log(`ADDRESS_SUGGEST_5000_MS=${dt.toFixed(2)}`);
    expect(res.rows.length).toBeGreaterThan(2);
    expect(dt).toBeLessThan(8);
  });
});
