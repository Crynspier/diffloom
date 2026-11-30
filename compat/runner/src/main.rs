use diffloom_core::{
    diff_text1, diff_text2, diffs_to_dmp_tuples, match_main, patch_apply, patch_from_text,
    patch_make, patch_to_text, CleanupMode, CompatProfile, DiffEngine, DiffMode, DiffOptions,
    DivergenceKind, MatchOptions,
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(HashMap<String, Json>),
}

impl Json {
    fn as_obj(&self) -> Option<&HashMap<String, Json>> {
        match self {
            Self::Obj(m) => Some(m),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Self::Arr(a) => Some(a),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<&Json> {
        self.as_obj()?.get(key)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(Json::Str),
            Some(b't') => self.expect_lit(b"true", Json::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Json::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_num(),
            other => Err(format!("unexpected byte {other:?} at {}", self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at {}", self.pos))
        }
    }

    fn parse_num(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        s.parse::<i64>()
            .map(Json::Num)
            .map_err(|e| format!("bad number {s}: {e}"))
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected '\"' at {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "eof in escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(
                            self.bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "short \\u escape".to_string())?,
                        )
                        .map_err(|e| e.to_string())?;
                        self.pos += 4;
                        let code = u16::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                        {
                            self.pos += 2;
                            let hex2 = std::str::from_utf8(
                                self.bytes
                                    .get(self.pos..self.pos + 4)
                                    .ok_or_else(|| "short surrogate".to_string())?,
                            )
                            .map_err(|e| e.to_string())?;
                            self.pos += 4;
                            let lo = u16::from_str_radix(hex2, 16).map_err(|e| e.to_string())?;
                            let combined = String::from_utf16(&[code, lo])
                                .map_err(|_| "invalid surrogate pair".to_string())?;
                            out.push_str(&combined);
                        } else if let Some(ch) = char::from_u32(u32::from(code)) {
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("unknown escape \\{}", other as char)),
                }
            } else {
                // Multi-byte UTF-8 sequence.
                let start = self.pos - 1;
                let width = if b < 0x80 {
                    1
                } else if b & 0xE0 == 0xC0 {
                    2
                } else if b & 0xF0 == 0xE0 {
                    3
                } else {
                    4
                };
                let slice = self
                    .bytes
                    .get(start..start + width)
                    .ok_or_else(|| "truncated utf8".to_string())?;
                self.pos = start + width;
                let s = std::str::from_utf8(slice).map_err(|e| e.to_string())?;
                out.push_str(s);
            }
        }
        Err("unterminated string".to_string())
    }

    fn parse_arr(&mut self) -> Result<Json, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                other => return Err(format!("expected ',' or ']', got {other:?}")),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<Json, String> {
        self.pos += 1; // '{'
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            let key = self.parse_str()?;
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' after {key}"));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(map));
                }
                other => return Err(format!("expected ',' or '}}', got {other:?}")),
            }
        }
    }
}

fn check(cond: bool, label: &str, failures: &mut usize, passed: &mut usize) {
    if cond {
        *passed += 1;
        println!("ok - {label}");
    } else {
        *failures += 1;
        println!("FAIL - {label}");
    }
}

fn fail(label: &str, detail: &str, failures: &mut usize) {
    *failures += 1;
    println!("FAIL - {label}: {detail}");
}

fn parse_profile(name: &str) -> CompatProfile {
    match name {
        "dmp-python" => CompatProfile::DmpPython,
        "dmp-javascript" | "dmp-js" => CompatProfile::DmpJavaScript,
        "dmp-java" => CompatProfile::DmpJava,
        "dmp-cpp" => CompatProfile::DmpCpp,
        _ => CompatProfile::CanonicalDiffloom,
    }
}

fn parse_expected_tuples(val: &Json) -> Option<Vec<(i8, String)>> {
    let arr = val.as_arr()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let pair = item.as_arr()?;
        if pair.len() != 2 {
            return None;
        }
        let op = pair[0].as_i64()? as i8;
        let text = pair[1].as_str()?.to_string();
        out.push((op, text));
    }
    Some(out)
}

fn check_json_fixture(path: &Path, failures: &mut usize, passed: &mut usize) {
    let label = path.display().to_string();
    let body = match fs::read_to_string(path) {
        Ok(body) => body,
        Err(e) => return fail(&label, &e.to_string(), failures),
    };
    let root = match Parser::new(&body).parse_value() {
        Ok(v) => v,
        Err(e) => return fail(&label, &format!("json parse error: {e}"), failures),
    };

    // Provenance gate (§81): every JSON fixture must pin reference.{implementation,version,revision}.
    let Some(ref_obj) = root.get("reference") else {
        return fail(&label, "missing reference metadata", failures);
    };
    let provenance = ["implementation", "version", "revision"].iter().all(|k| {
        ref_obj
            .get(k)
            .and_then(Json::as_str)
            .is_some_and(|v| !v.is_empty())
    });
    if !provenance {
        return fail(
            &label,
            "missing reference.{implementation,version,revision}",
            failures,
        );
    }

    let profile_str = root
        .get("profile")
        .and_then(Json::as_str)
        .unwrap_or("canonical-diffloom");
    let profile = parse_profile(profile_str);
    let operation = root.get("operation").and_then(Json::as_str).unwrap_or("");
    let classification = root
        .get("classification")
        .and_then(Json::as_str)
        .unwrap_or("equivalent");
    let known = [
        DivergenceKind::Equivalent.name(),
        DivergenceKind::NormalizationDifference.name(),
        DivergenceKind::DocumentedNativeImprovement.name(),
        DivergenceKind::CompatibilityBug.name(),
        DivergenceKind::HistoricalBug.name(),
        DivergenceKind::UndefinedBehavior.name(),
    ];
    if !known.contains(&classification) {
        return fail(&label, "unknown divergence classification", failures);
    }

    let Some(cases) = root.get("cases").and_then(Json::as_arr) else {
        return fail(
            &label,
            "fixture must contain non-empty 'cases' array",
            failures,
        );
    };
    if cases.is_empty() {
        return fail(&label, "fixture 'cases' array is empty", failures);
    }

    for case in cases {
        let name = case.get("name").and_then(Json::as_str).unwrap_or("unnamed");
        let case_label = format!("{label}::{name} [{profile_str}/{classification}]");

        match operation {
            "diff" => {
                let (Some(old), Some(new)) = (
                    case.get("old").and_then(Json::as_str),
                    case.get("new").and_then(Json::as_str),
                ) else {
                    fail(&case_label, "missing old/new", failures);
                    continue;
                };
                let opts = DiffOptions {
                    mode: DiffMode::DmpCompatible,
                    profile,
                    ..DiffOptions::default()
                };
                let diffs = DiffEngine::new(opts).diff(old, new);
                let recon_ok = diff_text1(&diffs) == old && diff_text2(&diffs) == new;
                if let Some(expected_val) = case.get("expected_diffs") {
                    let expected = parse_expected_tuples(expected_val).unwrap_or_default();
                    let actual = diffs_to_dmp_tuples(&diffs);
                    check(
                        recon_ok && actual == expected,
                        &format!("{case_label} exact={actual:?}"),
                        failures,
                        passed,
                    );
                } else {
                    check(
                        recon_ok,
                        &format!("{case_label} reconstruct"),
                        failures,
                        passed,
                    );
                }
            }
            "cleanup" => {
                let (Some(old), Some(new)) = (
                    case.get("old").and_then(Json::as_str),
                    case.get("new").and_then(Json::as_str),
                ) else {
                    fail(&case_label, "missing old/new", failures);
                    continue;
                };
                let cleanup = match case
                    .get("cleanup")
                    .and_then(Json::as_str)
                    .unwrap_or("semantic")
                {
                    "none" => CleanupMode::None,
                    "merge" => CleanupMode::Merge,
                    "semantic" => CleanupMode::Semantic,
                    "semantic-lossless" => CleanupMode::SemanticLossless,
                    "efficiency" => CleanupMode::Efficiency,
                    other => {
                        fail(&case_label, &format!("unknown cleanup {other}"), failures);
                        continue;
                    }
                };
                let opts = DiffOptions {
                    mode: DiffMode::DmpCompatible,
                    cleanup,
                    profile,
                    ..DiffOptions::default()
                };
                let diffs = DiffEngine::new(opts).diff(old, new);
                let recon_ok = diff_text1(&diffs) == old && diff_text2(&diffs) == new;
                if let Some(expected_val) = case.get("expected_diffs") {
                    let expected = parse_expected_tuples(expected_val).unwrap_or_default();
                    let actual = diffs_to_dmp_tuples(&diffs);
                    check(
                        recon_ok && actual == expected,
                        &format!("{case_label} cleanup={cleanup:?}"),
                        failures,
                        passed,
                    );
                } else {
                    check(
                        recon_ok,
                        &format!("{case_label} reconstruct"),
                        failures,
                        passed,
                    );
                }
            }
            "match" => {
                let (Some(text), Some(pattern), Some(loc), Some(expected)) = (
                    case.get("text").and_then(Json::as_str),
                    case.get("pattern").and_then(Json::as_str),
                    case.get("location").and_then(Json::as_i64),
                    case.get("expected").and_then(Json::as_i64),
                ) else {
                    fail(&case_label, "missing match fields", failures);
                    continue;
                };
                let opts = MatchOptions {
                    profile,
                    ..MatchOptions::default()
                };
                let actual = match_main(text, pattern, loc.max(0) as usize, opts)
                    .map_or(-1i64, |v| v as i64);
                let mut ok = actual == expected;
                if let Some(exp_scalar) = case.get("expected_scalar").and_then(Json::as_i64) {
                    let actual_scalar =
                        match_main(text, pattern, loc.max(0) as usize, MatchOptions::default())
                            .map_or(-1i64, |v| v as i64);
                    ok = ok && actual_scalar == exp_scalar;
                }
                check(
                    ok,
                    &format!("{case_label} got={actual} expected={expected}"),
                    failures,
                    passed,
                );
            }
            "patch" => {
                let (Some(old), Some(new), Some(target), Some(exp_text)) = (
                    case.get("old").and_then(Json::as_str),
                    case.get("new").and_then(Json::as_str),
                    case.get("target").and_then(Json::as_str),
                    case.get("expected_text").and_then(Json::as_str),
                ) else {
                    fail(&case_label, "missing patch fields", failures);
                    continue;
                };
                let patches = patch_make(old, new, DiffOptions::default());
                let serialized = patch_to_text(&patches);
                if let Some(exp_patch) = case.get("expected_patch").and_then(Json::as_str) {
                    check(
                        serialized == exp_patch,
                        &format!("{case_label} wire-format"),
                        failures,
                        passed,
                    );
                }
                let parsed = match patch_from_text(&serialized) {
                    Ok(p) => p,
                    Err(e) => {
                        fail(&case_label, &format!("parse failed: {e}"), failures);
                        continue;
                    }
                };
                let applied = match patch_apply(&parsed, target, MatchOptions::default()) {
                    Ok(a) => a,
                    Err(e) => {
                        fail(&case_label, &format!("apply failed: {e}"), failures);
                        continue;
                    }
                };
                let flags_ok = case
                    .get("expected_applied")
                    .and_then(Json::as_arr)
                    .is_none_or(|arr| {
                        let exp: Vec<bool> = arr.iter().filter_map(Json::as_bool).collect();
                        applied.applied == exp
                    });
                check(
                    applied.text == exp_text && flags_ok,
                    &format!("{case_label} apply"),
                    failures,
                    passed,
                );
            }
            other => fail(
                &case_label,
                &format!("unsupported operation {other}"),
                failures,
            ),
        }
    }
}

fn check_descriptor_fixture(path: &str, failures: &mut usize, passed: &mut usize) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => return fail(path, &e.to_string(), failures),
    };
    let mut old = None;
    let mut new = None;
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("old=") {
            old = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("new=") {
            new = Some(v.to_string());
        }
    }
    if let (Some(old), Some(new)) = (old, new) {
        let diffs = DiffEngine::default().diff(&old, &new);
        let ok = diff_text1(&diffs) == old && diff_text2(&diffs) == new;
        check(ok, &format!("{path} execute old->new"), failures, passed);
    } else if content.contains("@@ ") {
        let body: String = content
            .lines()
            .skip_while(|l| !l.starts_with("@@"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        check(
            patch_from_text(&body).is_ok(),
            &format!("{path} parse patch body"),
            failures,
            passed,
        );
    } else {
        check(!content.is_empty(), path, failures, passed);
    }
}

fn main() {
    let mut failures = 0usize;
    let mut passed = 0usize;

    // 1. Execute all provenance-pinned JSON reference fixtures against expected outputs.
    match fs::read_dir("compat/fixtures") {
        Ok(entries) => {
            let mut paths: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
                .collect();
            paths.sort();
            check(
                !paths.is_empty(),
                "json reference fixtures present",
                &mut failures,
                &mut passed,
            );
            for path in paths {
                check_json_fixture(&path, &mut failures, &mut passed);
            }
        }
        Err(e) => fail("compat/fixtures", &e.to_string(), &mut failures),
    }

    // 2. Execute descriptor fixtures (basic.txt, unicode-bmp.txt, standard-ascii.patch).
    for name in [
        "compat/fixtures/basic.txt",
        "compat/fixtures/patch-format.txt",
        "compat/fixtures/unicode-bmp.txt",
        "compat/fixtures/standard-ascii.patch",
    ] {
        check_descriptor_fixture(name, &mut failures, &mut passed);
    }

    // 3. Cross-mode reconstruction matrix (Native / DmpCompatible / Exact).
    for mode in [DiffMode::Native, DiffMode::DmpCompatible, DiffMode::Exact] {
        let opts = DiffOptions {
            mode,
            ..DiffOptions::default()
        };
        for (old, new) in [
            ("abc", "abd"),
            ("", "x"),
            ("hello", "hullo"),
            ("The quick brown fox", "The quick red fox!"),
        ] {
            let diffs = DiffEngine::new(opts).diff(old, new);
            check(
                diff_text1(&diffs) == old && diff_text2(&diffs) == new,
                &format!("reconstruct {mode:?} {old:?}->{new:?}"),
                &mut failures,
                &mut passed,
            );
        }
    }

    println!("\ncompat summary: {passed} passed, {failures} failed");
    if failures > 0 {
        std::process::exit(1);
    }
}
