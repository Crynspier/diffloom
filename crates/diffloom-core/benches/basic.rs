use diffloom_core::{
    match_main, patch_apply, patch_from_text, patch_make, patch_to_text, DiffEngine, DiffOptions,
    MatchOptions,
};
use std::hint::black_box;
use std::time::Instant;

fn bench_diff(label: &str, old: &str, new: &str, iters: usize, floor_mbps: f64) {
    let engine = DiffEngine::new(DiffOptions::default());
    let start = Instant::now();
    let mut count = 0usize;
    let mut bytes = 0usize;
    for _ in 0..iters {
        let diffs = engine.diff(black_box(old), black_box(new));
        count += diffs.len();
        bytes += old.len() + new.len();
    }
    let dt = start.elapsed();
    let mbps = bytes as f64 / dt.as_secs_f64() / 1e6;
    println!("diff/{label:14}: {iters:5} iters in {dt:9.2?} ({count:6} diffs, {mbps:6.1} MB/s)");
    assert!(count > 0, "{label}: expected diffs");
    assert!(
        mbps >= floor_mbps,
        "{label}: {mbps:.2} MB/s below floor {floor_mbps:.2} MB/s"
    );
}

fn bench_patch_pipeline(label: &str, old: &str, new: &str, iters: usize) {
    let start = Instant::now();
    for _ in 0..iters {
        let patches = patch_make(black_box(old), black_box(new), DiffOptions::default());
        let text = patch_to_text(&patches);
        let parsed = patch_from_text(&text).expect("parse");
        let applied = patch_apply(&parsed, old, MatchOptions::default()).expect("apply");
        assert_eq!(applied.text, new);
    }
    let dt = start.elapsed();
    let per_iter_us = dt.as_secs_f64() * 1e6 / iters as f64;
    println!("patch/{label:13}: {iters:5} iters in {dt:9.2?} ({per_iter_us:7.1} us/op)");
}

fn bench_match(label: &str, text: &str, pattern: &str, loc: usize, iters: usize) {
    let opts = MatchOptions::default();
    let start = Instant::now();
    let mut hits = 0usize;
    for _ in 0..iters {
        if match_main(black_box(text), black_box(pattern), loc, opts).is_some() {
            hits += 1;
        }
    }
    let dt = start.elapsed();
    let per_iter_us = dt.as_secs_f64() * 1e6 / iters as f64;
    println!(
        "match/{label:13}: {iters:5} iters in {dt:9.2?} ({per_iter_us:7.1} us/op, hits={hits})"
    );
    assert_eq!(hits, iters);
}

fn main() {
    bench_diff("tiny", "abc", "abd", 5000, 0.1);
    bench_diff("short", "hello world", "hello brave world", 2000, 0.1);

    let medium_old = "alpha beta gamma ".repeat(200);
    let medium_new = "alpha beta delta ".repeat(200);
    bench_diff("medium-prose", &medium_old, &medium_new, 50, 0.05);

    let code_old = "fn main() {\n    println!(\"hello\");\n}\n".repeat(200);
    let code_new = "fn main() {\n    println!(\"hullo\");\n}\n".repeat(200);
    bench_diff("source-code", &code_old, &code_new, 50, 0.1);

    bench_diff(
        "json-like",
        "{\"a\":1,\"b\":[1,2,3],\"c\":\"ok\"}",
        "{\"a\":1,\"b\":[1,2,4],\"c\":\"ok\"}",
        2000,
        0.1,
    );
    bench_diff(
        "xml-like",
        "<doc><item id=\"1\">hello</item></doc>",
        "<doc><item id=\"2\">hullo</item></doc>",
        2000,
        0.1,
    );
    bench_diff(
        "repetitive",
        &"ab".repeat(2000),
        &"ab".repeat(1999),
        20,
        0.5,
    );
    bench_diff("divergent", &"a".repeat(2000), &"b".repeat(2000), 10, 0.05);
    bench_diff(
        "similar",
        &"x".repeat(2000),
        &("x".repeat(1999) + "y"),
        100,
        0.5,
    );
    bench_diff("unicode", "zażółć 😀😀😀", "zażółć 😎😀😀", 2000, 0.1);

    let mut large_old = String::new();
    let mut large_new = String::new();
    for i in 0..2000 {
        large_old.push_str(&format!("record_{i:04}=value\n"));
        if i % 100 == 0 {
            large_new.push_str(&format!("record_{i:04}=UPDATED\n"));
        } else {
            large_new.push_str(&format!("record_{i:04}=value\n"));
        }
    }
    bench_diff("large-2k-lines", &large_old, &large_new, 10, 0.5);

    bench_match("bitap-exact", &code_old, "println!(\"hello\");", 500, 2000);
    bench_match("bitap-fuzzy", &code_old, "println!(\"hullo\");", 500, 500);

    bench_patch_pipeline(
        "prose-roundtrip",
        "The quick brown fox jumps over the lazy dog.",
        "The quick red fox leaps over the sleepy dog!",
        1000,
    );
    bench_patch_pipeline("multiline", &code_old[..800], &code_new[..800], 200);

    println!("benchmark suite: all regression floors held");
}
