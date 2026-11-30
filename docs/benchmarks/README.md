# Benchmarks

The benchmark smoke program is intentionally dependency-free.

Run from the repository root:

```sh
cargo bench -p diffloom-core --bench basic
```

## Included Suites (`crates/diffloom-core/benches/basic.rs`)

- **Diff (`diff/*`, 11 cases):** `tiny`, `short`, `medium-prose`, `source-code`, `json-like`, `xml-like`, `repetitive`, `divergent`, `similar`, `unicode`, `large-2k-lines`. Each prints iterations, elapsed time, diff count, and throughput (`MB/s`), and enforces a minimum `floor_mbps` regression threshold.
- **Match (`match/*`, 2 cases):** `bitap-exact`, `bitap-fuzzy`. Each prints iterations, elapsed time, `us/op`, and `hits`.
- **Patch pipeline (`patch/*`, 2 cases):** `prose-roundtrip`, `multiline`. Each verifies full `patch_make -> patch_to_text -> patch_from_text -> patch_apply` roundtrip equality and prints iterations, elapsed time, and `us/op`.

Benchmark output is observational rather than an API guarantee. The correctness acceptance bar is reconstruction and patch invariants, not a single throughput number.

Do not publish results without toolchain (`rust-toolchain.toml`), exact command, inputs, and machine description.
