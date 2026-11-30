// Generates deterministic, provenance-pinned JSON compatibility fixtures
// using compat/reference/dmp_reference.mjs.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ReferenceDmp } from "./dmp_reference.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const fixturesDir = path.resolve(__dirname, "../fixtures");
const dmp = new ReferenceDmp();

const REF_JS = {
  implementation: "diff-match-patch-js-reference",
  version: "1.0.5-oracle",
  revision: "compat/reference/dmp_reference.mjs",
};

const REF_PY = {
  implementation: "diff-match-patch-python-oracle",
  version: "20200713",
  revision: "compat/reference/dmp_reference.mjs",
};

function writeFixture(name, data) {
  const outPath = path.join(fixturesDir, name);
  fs.writeFileSync(outPath, JSON.stringify(data, null, 2) + "\n", "utf8");
  console.log("generated", name);
}

// 1. Diff vectors (exact expected diff tuples & reconstruction invariants)
writeFixture("reference-diff-basic.json", {
  profile: "dmp-python",
  operation: "diff",
  classification: "equivalent",
  reference: REF_PY,
  cases: [
    { name: "empty-to-empty", old: "", new: "", expected_diffs: [] },
    { name: "empty-to-text", old: "", new: "abc", expected_diffs: [[1, "abc"]] },
    { name: "text-to-empty", old: "abc", new: "", expected_diffs: [[-1, "abc"]] },
    { name: "identical", old: "same", new: "same", expected_diffs: [[0, "same"]] },
    {
      name: "single-char-replace",
      old: "abc",
      new: "axc",
      expected_diffs: [[0, "a"], [-1, "b"], [1, "x"], [0, "c"]],
    },
    {
      name: "insert-middle",
      old: "hello world",
      new: "hello brave world",
      expected_diffs: [[0, "hello "], [1, "brave "], [0, "world"]],
    },
    {
      name: "word-replace",
      old: "The quick brown fox",
      new: "The quick red fox",
      expected_diffs: [[0, "The quick "], [-1, "brown"], [1, "red"], [0, " fox"]],
    },
    {
      name: "unicode-bmp",
      old: "zażółć gęślą",
      new: "zażółć gęślą!",
      expected_diffs: [[0, "zażółć gęślą"], [1, "!"]],
    },
    {
      name: "unicode-emoji-scalar",
      old: "a😀b",
      new: "a😎b",
      expected_diffs: [[0, "a"], [-1, "😀"], [1, "😎"], [0, "b"]],
    },
    {
      name: "multiline-edit",
      old: "line1\nline2\nline3\n",
      new: "line1\nLINE2\nline3\n",
      expected_diffs: [[0, "line1\n"], [-1, "line"], [1, "LINE"], [0, "2\nline3\n"]],
    },
  ],
});

// 2. Match / Bitap vectors (computed live from ReferenceDmp!)
const matchCases = [
  ["exact-middle", "hello brave world", "brave", 0],
  ["exact-near-loc", "abcdefabcdef", "def", 8],
  ["exact-earlier-loc", "abcdefabcdef", "def", 1],
  ["fuzzy-deletion", "hello brve world", "brave", 6],
  ["fuzzy-substitution", "hello brove world", "brave", 6],
  ["unrelated-no-match", "zzzzzzzzzz", "abcde", 0],
  ["unrelated-long", "The quick brown fox jumps over the lazy dog", "zyxwvut", 10],
  ["empty-pattern", "abcdef", "", 3],
  ["empty-text", "", "abc", 0],
  ["pattern-at-end", "prefix suffix", "suffix", 0],
].map(([name, text, pattern, location]) => ({
  name,
  text,
  pattern,
  location,
  expected: dmp.match_main(text, pattern, location),
}));

writeFixture("reference-match-utf16.json", {
  profile: "dmp-javascript",
  operation: "match",
  classification: "equivalent",
  reference: REF_JS,
  cases: [
    ...matchCases,
    {
      name: "utf16-emoji-index",
      text: "a😀b",
      pattern: "b",
      location: 0,
      expected: dmp.match_main("a😀b", "b", 0), // 3 in UTF-16!
      expected_scalar: 2,
    },
    {
      name: "utf16-multi-emoji-index",
      text: "😀😎🚀end",
      pattern: "end",
      location: 0,
      expected: dmp.match_main("😀😎🚀end", "end", 0), // 6 in UTF-16!
      expected_scalar: 3,
    },
  ],
});

// 3. Patch wire format & fuzzy application vectors
writeFixture("reference-patch-basic.json", {
  profile: "dmp-python",
  operation: "patch",
  classification: "equivalent",
  reference: REF_PY,
  cases: [
    {
      name: "standard-ascii",
      old: "abc",
      new: "axc",
      target: "abc",
      expected_patch: "@@ -1,3 +1,3 @@\n a\n-b\n+x\n c\n",
      expected_text: "axc",
      expected_applied: [true],
    },
    {
      name: "spaces-literal-in-wire-format",
      old: "Hello world",
      new: "Hello Diffloom",
      target: "Hello world",
      expected_patch: `@@ -3,9 +3,12 @@\n${" " + dmp.encodePatchText("llo ")}\n-world\n+Diffloom\n`,
      expected_text: "Hello Diffloom",
      expected_applied: [true],
    },
    {
      name: "fuzzy-apply-with-concurrent-edit",
      old: "The quick brown fox jumps over the lazy dog.",
      new: "The quick red fox jumps over the lazy dog.",
      target: "The quick brown fox leaps over the lazy dog.",
      expected_text: "The quick red fox leaps over the lazy dog.",
      expected_applied: [true],
    },
    {
      name: "unrelated-target-must-fail",
      old: "The quick brown fox jumps over the lazy dog.",
      new: "The quick red fox jumps over the lazy dog.",
      target: "completely unrelated document content here!!",
      expected_text: "completely unrelated document content here!!",
      expected_applied: [false],
    },
    {
      name: "newline-and-percent-encoding",
      old: "a%b\nc",
      new: "a%b\nd",
      target: "a%b\nc",
      expected_patch: "@@ -1,5 +1,5 @@\n a%25b%0A\n-c\n+d\n",
      expected_text: "a%b\nd",
      expected_applied: [true],
    },
  ],
});

// 4. Cleanup vectors
writeFixture("reference-cleanup.json", {
  profile: "dmp-python",
  operation: "cleanup",
  classification: "equivalent",
  reference: REF_PY,
  cases: [
    {
      name: "semantic-word-boundary",
      old: "The quick brown fox",
      new: "The fast red fox",
      cleanup: "semantic",
      expected_diffs: [[0, "The "], [-1, "quick brown"], [1, "fast red"], [0, " fox"]],
    },
    {
      name: "lossless-sentence-boundary",
      old: "Hello.\nWorld",
      new: "Hello.\nBrave\nWorld",
      cleanup: "semantic-lossless",
      expected_diffs: [[0, "Hello.\n"], [1, "Brave\n"], [0, "World"]],
    },
    {
      name: "efficiency-merge-short-equal",
      old: "ab123456cd",
      new: "xy123456zw",
      cleanup: "efficiency",
      expected_reconstruct: "xy123456zw",
    },
  ],
});
