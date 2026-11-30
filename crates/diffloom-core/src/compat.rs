use crate::cleanup::merge_diffs;
use crate::error::{ErrorKind, InvalidDmpOperation};
use crate::patch::{dmp_encode_uri, percent_decode};
use crate::types::{CompatProfile, Diff, Operation, SequenceModel};

/// Historical Diff Match Patch operation constants.
pub const DMP_DELETE: i8 = -1;
pub const DMP_INSERT: i8 = 1;
pub const DMP_EQUAL: i8 = 0;

pub const COMPAT_CONTRACT_VERSION: &str = "DMP-COMPATIBILITY-V1";

/// Converts native operations to the traditional Diff Match Patch tuple form.
pub fn diffs_to_dmp_tuples(diffs: &[Diff]) -> Vec<(i8, String)> {
    diffs
        .iter()
        .map(|diff| {
            let operation = match diff.operation {
                Operation::Delete => DMP_DELETE,
                Operation::Insert => DMP_INSERT,
                Operation::Equal => DMP_EQUAL,
            };
            (operation, diff.text.clone())
        })
        .collect()
}

/// Converts traditional Diff Match Patch tuples into native operations.
pub fn diffs_from_dmp_tuples(tuples: &[(i8, &str)]) -> Result<Vec<Diff>, InvalidDmpOperation> {
    let mut diffs = Vec::with_capacity(tuples.len());
    for (operation, text) in tuples {
        let operation = match *operation {
            DMP_DELETE => Operation::Delete,
            DMP_INSERT => Operation::Insert,
            DMP_EQUAL => Operation::Equal,
            value => return Err(InvalidDmpOperation(value)),
        };
        diffs.push(Diff::new(operation, *text));
    }
    merge_diffs(&mut diffs);
    Ok(diffs)
}

pub fn compatibility_matrix_row(
    profile: CompatProfile,
    feature: &str,
) -> (&'static str, &'static str) {
    match feature {
        "basic-diff" | "semantic-cleanup" | "match" | "patch-creation" | "patch-format"
        | "fuzzy-apply" => ("yes", "yes"),
        "unicode" => match profile.sequence_model() {
            SequenceModel::Utf16 => ("utf-16", "utf-16-code-units"),
            SequenceModel::Scalar => ("scalar", "unicode-scalars"),
            SequenceModel::Bytes => ("bytes", "raw-bytes"),
        },
        "deterministic-budget" => ("no", "yes"),
        "resource-limits" => ("limited", "yes"),
        _ => ("unknown", "unknown"),
    }
}

/// Google DMP `diff_levenshtein`: edit distance implied by a diff list.
pub fn diff_levenshtein(diffs: &[Diff]) -> usize {
    let mut total = 0usize;
    let mut insertions = 0usize;
    let mut deletions = 0usize;
    for d in diffs {
        match d.operation {
            Operation::Insert => insertions += d.text.chars().count(),
            Operation::Delete => deletions += d.text.chars().count(),
            Operation::Equal => {
                total += insertions.max(deletions);
                insertions = 0;
                deletions = 0;
            }
        }
    }
    total + insertions.max(deletions)
}

/// Google DMP `diff_text1`: source text implied by a diff list.
pub fn diff_text1(diffs: &[Diff]) -> String {
    diffs
        .iter()
        .filter(|d| d.operation != Operation::Insert)
        .map(|d| d.text.as_str())
        .collect()
}

/// Google DMP `diff_text2`: destination text implied by a diff list.
pub fn diff_text2(diffs: &[Diff]) -> String {
    diffs
        .iter()
        .filter(|d| d.operation != Operation::Delete)
        .map(|d| d.text.as_str())
        .collect()
}

/// Google DMP `diff_xIndex`: map an old-text location to the corresponding new-text location.
pub fn diff_xindex(diffs: &[Diff], loc: usize) -> usize {
    let mut chars1 = 0usize;
    let mut chars2 = 0usize;
    let mut last_chars1 = 0usize;
    let mut last_chars2 = 0usize;
    let mut last_diff: Option<&Diff> = None;

    for d in diffs {
        let len = d.text.chars().count();
        if d.operation != Operation::Insert {
            chars1 += len;
        }
        if d.operation != Operation::Delete {
            chars2 += len;
        }
        if chars1 > loc {
            last_diff = Some(d);
            break;
        }
        last_chars1 = chars1;
        last_chars2 = chars2;
    }

    if let Some(d) = last_diff {
        if d.operation == Operation::Delete {
            return last_chars2;
        }
    }
    last_chars2 + loc.saturating_sub(last_chars1)
}

/// Google DMP `diff_toDelta`: `=3\t-2\t+ing` encoding.
pub fn diff_to_delta(diffs: &[Diff]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(diffs.len());
    for d in diffs {
        match d.operation {
            Operation::Insert => parts.push(format!("+{}", dmp_encode_uri(&d.text))),
            Operation::Delete => parts.push(format!("-{}", d.text.chars().count())),
            Operation::Equal => parts.push(format!("={}", d.text.chars().count())),
        }
    }
    parts.join("\t")
}

/// Google DMP `diff_fromDelta`: panic-free inverse of `diff_to_delta`.
pub fn diff_from_delta(old: &str, delta: &str) -> Result<Vec<Diff>, ErrorKind> {
    let old_chars: Vec<char> = old.chars().collect();
    let mut diffs: Vec<Diff> = Vec::new();
    let mut pointer = 0usize;
    if delta.is_empty() {
        return if old_chars.is_empty() {
            Ok(diffs)
        } else {
            Err(ErrorKind::InvalidInput)
        };
    }

    for token in delta.split('\t') {
        if token.is_empty() {
            continue;
        }
        if let Some(param) = token.strip_prefix('+') {
            let text = percent_decode(param).map_err(|_| ErrorKind::InvalidInput)?;
            diffs.push(Diff::new(Operation::Insert, text));
        } else if let Some(param) = token.strip_prefix('-') {
            let n: usize = param.parse().map_err(|_| ErrorKind::InvalidInput)?;
            let end = pointer.checked_add(n).ok_or(ErrorKind::InvalidInput)?;
            if end > old_chars.len() {
                return Err(ErrorKind::InvalidInput);
            }
            let text: String = old_chars[pointer..end].iter().collect();
            pointer = end;
            diffs.push(Diff::new(Operation::Delete, text));
        } else if let Some(param) = token.strip_prefix('=') {
            let n: usize = param.parse().map_err(|_| ErrorKind::InvalidInput)?;
            let end = pointer.checked_add(n).ok_or(ErrorKind::InvalidInput)?;
            if end > old_chars.len() {
                return Err(ErrorKind::InvalidInput);
            }
            let text: String = old_chars[pointer..end].iter().collect();
            pointer = end;
            diffs.push(Diff::new(Operation::Equal, text));
        } else {
            return Err(ErrorKind::InvalidInput);
        }
    }

    if pointer != old_chars.len() {
        return Err(ErrorKind::InvalidInput);
    }
    merge_diffs(&mut diffs);
    Ok(diffs)
}

/// Google DMP `diff_prettyHtml`: HTML rendering of a diff list.
pub fn diff_pretty_html(diffs: &[Diff]) -> String {
    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\n', "&para;<br>")
    }
    let mut out = String::new();
    for d in diffs {
        match d.operation {
            Operation::Insert => out.push_str(&format!("<ins>{}</ins>", escape(&d.text))),
            Operation::Delete => out.push_str(&format!("<del>{}</del>", escape(&d.text))),
            Operation::Equal => out.push_str(&format!("<span>{}</span>", escape(&d.text))),
        }
    }
    out
}
