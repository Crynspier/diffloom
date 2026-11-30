# Benchmarks

The benchmark smoke program is intentionally dependency-free.

Run:

    cargo bench -p diffloom-core --bench basic

Cases: tiny, short, medium-prose, source-code, json-like, repetitive,
divergent, similar, unicode. Each prints iterations, elapsed time, diff
records, bytes and MB/s.

Benchmark output is observational rather than an API guarantee. The correctness acceptance bar is reconstruction and patch invariants, not a single throughput number.

Do not publish results without toolchain (`rust-toolchain.toml`), exact
command, inputs and machine description.
