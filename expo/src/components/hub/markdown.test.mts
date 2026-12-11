// Unit tests for the release-notes Markdown subset. Run: node --test src/components/hub/

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { clip, parseInline, parseMarkdown, plainText, safeUrl } from "./markdown.ts";

test("a GitHub alert is dropped, with all its quoted lines", () => {
  const blocks = parseMarkdown("> [!NOTE]\n> Drafted by my AI agent (Model), reviewed by me.\n\nHello.");
  assert.deepEqual(blocks, [{ kind: "paragraph", inlines: [{ kind: "text", text: "Hello." }] }]);
});

test("a plain quote becomes a note", () => {
  assert.deepEqual(parseMarkdown("> Back up first.\n> Really."), [
    { kind: "note", inlines: [{ kind: "text", text: "Back up first. Really." }] },
  ]);
});

test("paragraphs join their lines and split on blank lines", () => {
  const blocks = parseMarkdown("One\ntwo.\n\nThree.");
  assert.equal(blocks.length, 2);
  assert.equal(plainText((blocks[0] as { inlines: never }).inlines), "One two.");
});

test("dash lists, with indented continuation lines", () => {
  const blocks = parseMarkdown("Intro.\n- **A:** first\n  more\n- second\n\nAfter.");
  assert.deepEqual(
    blocks.map((b) => b.kind),
    ["paragraph", "list", "paragraph"],
  );
  const list = blocks[1] as { kind: "list"; items: never[][] };
  assert.equal(list.items.length, 2);
  assert.equal(plainText(list.items[0]), "A: first more");
});

test("bold, italic, code and links", () => {
  assert.deepEqual(parseInline("a **b** *c* `d` [e](https://x.y/z)"), [
    { kind: "text", text: "a " },
    { kind: "bold", children: [{ kind: "text", text: "b" }] },
    { kind: "text", text: " " },
    { kind: "italic", children: [{ kind: "text", text: "c" }] },
    { kind: "text", text: " " },
    { kind: "code", text: "d" },
    { kind: "text", text: " " },
    { kind: "link", url: "https://x.y/z", children: [{ kind: "text", text: "e" }] },
  ]);
});

test("code keeps its stars; a lone star is text", () => {
  assert.deepEqual(parseInline("`a**b**` 2 * 3"), [
    { kind: "code", text: "a**b**" },
    { kind: "text", text: " 2 * 3" },
  ]);
});

test("unsafe links show only their text", () => {
  for (const url of ["javascript:alert(1)", "data:text/html,x", "/relative", "ftp://x"]) {
    assert.equal(safeUrl(url), null);
    assert.deepEqual(parseInline(`[go](${url})`), [{ kind: "text", text: "go" }]);
  }
  assert.equal(safeUrl("mailto:a@b.c"), "mailto:a@b.c");
});

test("HTML stays text", () => {
  assert.deepEqual(parseMarkdown("<script>x</script>"), [
    { kind: "paragraph", inlines: [{ kind: "text", text: "<script>x</script>" }] },
  ]);
});

test("headings", () => {
  assert.deepEqual(parseMarkdown("## What's new ##"), [{ kind: "heading", inlines: [{ kind: "text", text: "What's new" }] }]);
});

test("clip counts paragraphs and list items", () => {
  const blocks = parseMarkdown("Intro.\n\n- a\n- b\n- c\n\nEnd.");
  const short = clip(blocks, 3);
  assert.equal(short.clipped, true);
  assert.deepEqual(short.blocks.map((b) => (b.kind === "list" ? b.items.length : b.kind)), ["paragraph", 2]);
  assert.equal(clip(blocks, 5).clipped, false);
});

test("the 0.3.0 notes parse without leftover Markdown", () => {
  const source = readFileSync(new URL("../../../../docs/releases/0.3.0.md", import.meta.url), "utf8");
  const blocks = parseMarkdown(source);
  assert.deepEqual(
    blocks.map((b) => b.kind),
    ["paragraph", "list", "paragraph"],
  );
  const text = blocks.map((b) => (b.kind === "list" ? b.items.map(plainText).join("\n") : plainText(b.inlines))).join("\n");
  assert.doesNotMatch(text, /\*\*|\]\(|`|\[!NOTE\]|Drafted by/);
});
