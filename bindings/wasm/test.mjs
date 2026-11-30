import assert from "node:assert/strict";
import test from "node:test";
import { loadDiffloom, DIFF_DELETE, DIFF_EQUAL, DIFF_INSERT } from "./index.mjs";
import { ReferenceDmp } from "../../compat/reference/dmp_reference.mjs";

const diffloom = await loadDiffloom();
const refDmp = new ReferenceDmp();

test("diff basic and reconstruction", () => {
  const diffs = diffloom.diff("hello world", "hello brave world");
  assert.deepEqual(diffs, [
    [DIFF_EQUAL, "hello "],
    [DIFF_INSERT, "brave "],
    [DIFF_EQUAL, "world"],
  ]);
});

test("UTF-16 surrogate-pair match parity with JS DMP oracle", () => {
  for (const [text, pat, loc] of [
    ["a😀b", "b", 0],
    ["😀😎🚀end", "end", 0],
    ["hello brve world", "brave", 6],
    ["zzzzzzzzzz", "abcde", 0],
  ]) {
    assert.equal(diffloom.matchMain(text, pat, loc), refDmp.match_main(text, pat, loc));
  }
});

test("raw UTF-16 diff splits emoji surrogate pairs identically to JS DMP", () => {
  const diffs = diffloom.diffUtf16("a😀b", "a😎b");
  // First chunk shares 'a' + high surrogate 0xD83D
  assert.equal(diffs[0][0], DIFF_EQUAL);
  assert.equal(diffs[0][1].charCodeAt(1), 0xd83d);
  // Reconstruct new string from UTF-16 chunks
  const rebuilt = diffs
    .filter(([op]) => op !== DIFF_DELETE)
    .map(([, s]) => s)
    .join("");
  assert.equal(rebuilt, "a😎b");
});

test("patch make, wire format, fuzzy apply, and hostile patch rejection", () => {
  const oldText = "The quick brown fox jumps over the lazy dog.";
  const newText = "The quick red fox jumps over the lazy dog.";
  const patchText = diffloom.patchMake(oldText, newText);
  assert.ok(patchText.includes("@@ ") && !patchText.includes("%20"));

  const applied = diffloom.patchApply(patchText, "The quick brown fox leaps over the lazy dog.");
  assert.equal(applied.text, "The quick red fox leaps over the lazy dog.");
  assert.deepEqual(applied.applied, [true]);

  const rejected = diffloom.patchApply(patchText, "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz");
  assert.deepEqual(rejected.applied, [false]);

  assert.throws(() => diffloom.patchApply("@@ -1,1 +1,1 @@\n😀\n", "x"));
});
