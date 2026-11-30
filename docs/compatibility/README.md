# Compatibility Lab

Fixtures are provenance-first. Each fixture records the historical implementation, exact version or revision, profile, operation, mismatch classification, and test cases.

## Running the Lab

Run all committed compatibility fixtures from the repository root:

```sh
cargo run -p compat-runner
```

Committed JSON fixtures in `compat/fixtures/` include `reference-diff-basic.json`, `reference-cleanup.json`, `reference-match-utf16.json`, and `reference-patch-basic.json` (covering ASCII, Unicode BMP, supplementary emoji / UTF-16 offsets, cleanups, patch wire format, and fuzzy patch apply), alongside descriptor fixtures (`basic.txt`, `patch-format.txt`, `unicode-bmp.txt`, `standard-ascii.patch`).

## Reference Fixture Format (JSON)

```json
{
  "profile": "dmp-python",
  "operation": "diff",
  "classification": "equivalent",
  "reference": {
    "implementation": "diff-match-patch-python-oracle",
    "version": "20200713",
    "revision": "compat/reference/dmp_reference.mjs"
  },
  "cases": [
    {
      "name": "single-char-replace",
      "old": "abc",
      "new": "axc",
      "expected_diffs": [[0, "a"], [-1, "b"], [1, "x"], [0, "c"]]
    }
  ]
}
```

- Every `compat/fixtures/*.json` file must include a non-empty `cases` array and `reference.*` provenance fields; `compat-runner` rejects fixtures missing either.
- Supported `operation` values: `diff`, `cleanup`, `match`, `patch`.
- Supported `profile` values: `canonical-diffloom`, `dmp-python`, `dmp-javascript` (`dmp-js`), `dmp-java`, `dmp-cpp`.
- Supported `classification` values: `equivalent`, `normalization-difference`, `documented-native-improvement`, `compatibility-bug`, `historical-bug`, `undefined-behavior`.

## Related Documentation

- [Compatibility Matrix](MATRIX.md)
- [DMP Compatibility Specification v1](../spec/DMP-COMPATIBILITY-V1.md)
- [COMPATIBILITY.md](../../COMPATIBILITY.md)
