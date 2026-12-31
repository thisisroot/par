import assert from "node:assert/strict";
import { parseInline, parseMarkdown, sanitizeHttpUrl, type InlineToken } from "../src/lib/markdown.ts";

function flattenText(tokens: InlineToken[]): string {
  return tokens
    .map((t) => {
      if (t.type === "text" || t.type === "code") return t.text;
      if (t.type === "link") return t.label;
      return flattenText(t.children);
    })
    .join("");
}

function runTests() {
  // 1. Screenshot text: bold labels, bullets, inline code, autolink
  const screenshotText = `Yes, I can see its text, but not the page visually. It's the GitHub homepage (https://github.com/), and you appear to be signed out, since it shows "Sign in" and "Sign up" prompts.

The page includes:
- **Headline:** "Software still starts with you", with an email sign-up box and a link to download the GitHub Copilot app
- **Live activity feed:** recent stars, pushes, forks and merges, such as someone starring \`2dust/v2rayNG\`
- **Stats:** 225M+ developers, 230+ repositories created every minute, and 43M+ pull requests merged each month`;

  const blocks = parseMarkdown(screenshotText, false);
  assert.equal(blocks.length, 3);
  assert.equal(blocks[0].type, "paragraph");
  assert.ok(blocks[0].inline.some((t) => t.type === "link" && t.href === "https://github.com/"));
  assert.equal(blocks[2].type, "list");
  assert.equal(blocks[2].items.length, 3);
  assert.equal(blocks[2].items[0].inline[0].type, "strong");
  assert.ok(blocks[2].items[1].inline.some((t) => t.type === "code" && t.text === "2dust/v2rayNG"));

  // 2. Streaming split at every character: never crashes, unclosed ** / ` / ``` never flash raw markers
  const streamSample = "**Headline:** check `code` and\n```ts\nconst x = 1;\n```";
  for (let i = 1; i <= streamSample.length; i++) {
    const partial = streamSample.slice(0, i);
    const parsed = parseMarkdown(partial, true);
    assert.ok(Array.isArray(parsed));
  }
  const openBold = parseInline("Hello **wor", true);
  assert.equal(openBold[1]?.type, "strong");
  assert.equal(flattenText(openBold), "Hello wor");

  const openCode = parseInline("Run `npm run", true);
  assert.equal(openCode[1]?.type, "code");
  assert.equal(flattenText(openCode), "Run npm run");

  const openFence = parseMarkdown("```rust\nlet a = 1;", true);
  assert.equal(openFence[0]?.type, "code");
  if (openFence[0]?.type === "code") {
    assert.equal(openFence[0].lang, "rust");
    assert.equal(openFence[0].code, "let a = 1;");
  }

  // 3. Nested lists & task lists
  const nested = `- [x] Parent done\n  - Nested bullet\n- [ ] Parent todo`;
  const nestedBlocks = parseMarkdown(nested, false);
  assert.equal(nestedBlocks[0]?.type, "list");
  if (nestedBlocks[0]?.type === "list") {
    assert.equal(nestedBlocks[0].items[0].checked, true);
    assert.equal(nestedBlocks[0].items[0].children[0]?.type, "list");
    assert.equal(nestedBlocks[0].items[1].checked, false);
  }

  // 4. Persian answer
  const persian = "## خلاصه صفحه\n\n- **عنوان:** صفحه اصلی گیت‌هاب با `TypeScript`";
  const persianBlocks = parseMarkdown(persian, false);
  assert.equal(persianBlocks[0]?.type, "heading");
  assert.equal(persianBlocks[1]?.type, "list");

  // 5. Security: <img onerror> and <script> stay plain text, javascript: link does nothing, markdown image becomes link
  const xss = `<img src=x onerror=alert(1)> <script>alert(2)</script> [click](javascript:alert(3)) ![pic](https://example.com/a.png)`;
  const xssTokens = parseInline(xss, false);
  assert.ok(!xssTokens.some((t) => t.type === "link" && t.href.startsWith("javascript:")));
  const fullText = flattenText(xssTokens);
  assert.ok(fullText.includes("<img src=x onerror=alert(1)>"));
  assert.ok(fullText.includes("<script>alert(2)</script>"));
  assert.ok(xssTokens.some((t) => t.type === "link" && t.label === "pic" && t.href === "https://example.com/a.png"));
  assert.equal(sanitizeHttpUrl("javascript:alert(1)"), null);
  assert.equal(sanitizeHttpUrl("par://settings"), null);
  assert.equal(sanitizeHttpUrl("https://github.com/thisisroot/par"), "https://github.com/thisisroot/par");

  console.log("All markdown tests passed (7 groups).");
}

runTests();
