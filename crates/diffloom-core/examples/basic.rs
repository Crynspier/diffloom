fn main() {
    let engine = diffloom_core::DiffEngine::new(diffloom_core::DiffOptions::default());
    let diffs = engine.diff("hello world", "hello brave world");
    assert_eq!(diffs.len(), 3);
    let mut out = String::new();
    for d in &diffs {
        if d.operation != diffloom_core::Operation::Delete {
            out.push_str(&d.text);
        }
    }
    assert!(out.contains("brave"));
    let patch = diffloom_core::patch_make(
        "hello world",
        "hello brave world",
        diffloom_core::DiffOptions::default(),
    );
    let text = diffloom_core::patch_to_text(&patch);
    let parsed = diffloom_core::patch_from_text(&text).unwrap();
    let result = diffloom_core::patch_apply(
        &parsed,
        "hello world",
        diffloom_core::MatchOptions::default(),
    )
    .unwrap();
    assert_eq!(result.text, "hello brave world");
    println!("basic example ok: {} diffs", diffs.len());
}
