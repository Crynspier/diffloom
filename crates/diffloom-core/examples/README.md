# Examples

```rust
let engine = diffloom_core::DiffEngine::new(diffloom_core::DiffOptions::default());
let diffs = engine.diff("hello world", "hello brave world");
let patch = diffloom_core::patch_make("hello world", "hello brave world", diffloom_core::DiffOptions::default());
let text = diffloom_core::patch_to_text(&patch);
let parsed = diffloom_core::patch_from_text(&text).unwrap();
let result = diffloom_core::patch_apply(&parsed, "hello world", diffloom_core::MatchOptions::default()).unwrap();
assert_eq!(result.text, "hello brave world");
```

Run it: `cargo run -p diffloom-core --example basic`.
