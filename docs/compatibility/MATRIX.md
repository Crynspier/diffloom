# Compatibility matrix

Contract `DMP-COMPATIBILITY-V1`.

| Feature | DMP | Diffloom native | DMP-compatible |
|---|---|---|---|
| Basic diff | Yes | Yes | Yes |
| Semantic / lossless / efficiency cleanup | Yes | Yes | Yes |
| Exact & Bitap approximate match | Yes | Yes | Yes |
| Patch creation & `patch_split_max` | Yes | Yes | Yes |
| Patch text format (`encodeURI` + literal spaces) | Yes | Yes | Yes |
| Fuzzy patch application (`delete_threshold`) | Yes | Yes | Yes |
| Unicode profile (Scalar vs UTF-16) | historical | Scalar | Scalar & UTF-16 (`DmpJavaScript`/`DmpJava`) |
| Deterministic work budget & cancellation | No | Yes | Yes |
| Resource limits (`Strict`/`Bounded`/`Unlimited`) | limited | Yes | Yes |
| Language bindings | fragmented | Rust, C ABI v3, WASM/JS, Python | Rust, C ABI v3, WASM/JS, Python |
