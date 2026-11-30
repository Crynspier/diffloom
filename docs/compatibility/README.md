# Compatibility lab

Fixtures are provenance-first.

Each fixture should record the historical implementation, exact version or commit, input and options, observed output, expected Diffloom output, and mismatch classification.

The committed fixtures cover basic replacement and Unicode BMP behavior. Expanded historical corpora can be added without changing the native contract.

## Reference fixture format (JSON, §81)

```json
{
  "profile": "dmp-python",
  "operation": "diff",
  "input": {"old": "abc", "new": "axc", "options": {}},
  "expected": [{"op": 0, "text": "a"}],
  "reference": {"implementation": "diff-match-patch-python", "version": "x.y.z", "revision": "<sha>"}
}
```

`compat/fixtures/*.json` (when added) must carry `reference.*`; the
`compat/runner` rejects fixtures without provenance. Status values:
`equivalent`, `normalization-difference`,
`documented-native-improvement`, `compatibility-bug`, `historical-bug`,
`undefined-behavior`.
