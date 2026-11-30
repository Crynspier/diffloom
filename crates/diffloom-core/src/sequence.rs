use crate::types::{CompatProfile, Operation, SequenceModel, Utf16Diff};
use std::hash::Hash;

/// Sequence element trait shared across Scalar (`char`), UTF-16 (`u16`),
/// byte (`u8`), and line-ID (`u32`) diff/match engines.
pub(crate) trait Unit: Copy + Eq + Hash {
    fn is_newline(self) -> bool {
        false
    }
}

impl Unit for char {
    fn is_newline(self) -> bool {
        self == '\n'
    }
}

impl Unit for u16 {
    fn is_newline(self) -> bool {
        self == b'\n' as u16
    }
}

impl Unit for u8 {
    fn is_newline(self) -> bool {
        self == b'\n'
    }
}

impl Unit for u32 {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnitDiff<T> {
    pub(crate) operation: Operation,
    pub(crate) units: Vec<T>,
}

impl<T> UnitDiff<T> {
    pub(crate) fn new(operation: Operation, units: Vec<T>) -> Self {
        Self { operation, units }
    }
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn byte_len(text: &str) -> usize {
    text.len()
}

pub fn scalar_len(text: &str) -> usize {
    text.chars().count()
}

pub fn count_units(text: &str, model: SequenceModel) -> usize {
    match model {
        SequenceModel::Scalar => scalar_len(text),
        SequenceModel::Utf16 => utf16_len(text),
        SequenceModel::Bytes => byte_len(text),
    }
}

/// Profile-aware length: JavaScript and Java profiles count UTF-16 code units,
/// while Canonical/Python/C++ count Unicode scalar values.
pub fn profile_len(text: &str, profile: CompatProfile) -> usize {
    count_units(text, profile.sequence_model())
}

pub(crate) fn is_high_surrogate(u: u16) -> bool {
    (0xD800..=0xDBFF).contains(&u)
}

pub(crate) fn is_low_surrogate(u: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&u)
}

/// Converts a UTF-16 unit-index to the nearest scalar-value index in `text`.
pub(crate) fn utf16_index_to_scalar(text: &str, utf16_idx: usize) -> usize {
    let mut seen_u16 = 0usize;
    let mut seen_chars = 0usize;
    for ch in text.chars() {
        if seen_u16 >= utf16_idx {
            break;
        }
        seen_u16 += ch.len_utf16();
        seen_chars += 1;
    }
    seen_chars
}

/// Converts a scalar-value index to a UTF-16 code-unit index in `text`.
pub(crate) fn scalar_index_to_utf16(text: &str, scalar_idx: usize) -> usize {
    text.chars().take(scalar_idx).map(char::len_utf16).sum()
}

/// Converts UTF-16 diffs into valid UTF-8 `Diff`s by snapping any diff boundary
/// that fell between a high and low surrogate pair onto the full scalar boundary.
/// Preserves exact reconstruction of both `old` and `new`.
pub(crate) fn utf16_diffs_to_utf8(raw: Vec<Utf16Diff>) -> Vec<crate::types::Diff> {
    let mut out: Vec<Utf16Diff> = Vec::with_capacity(raw.len());
    for d in raw {
        if d.units.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.operation == d.operation {
                last.units.extend_from_slice(&d.units);
                continue;
            }
        }
        out.push(d);
    }

    // Repair any boundary where an Equal ends with a high surrogate or starts
    // with a low surrogate by expanding the adjacent edits to cover the pair.
    let mut i = 0usize;
    while i < out.len() {
        if out[i].operation == Operation::Equal {
            // Trailing high surrogate on Equal: pull it into following Delete/Insert run.
            if out[i].units.last().copied().is_some_and(is_high_surrogate) {
                let hi = out[i].units.pop().unwrap();
                let mut j = i + 1;
                let mut saw_del = false;
                let mut saw_ins = false;
                while j < out.len() && out[j].operation != Operation::Equal {
                    if out[j].operation == Operation::Delete {
                        out[j].units.insert(0, hi);
                        saw_del = true;
                    } else if out[j].operation == Operation::Insert {
                        out[j].units.insert(0, hi);
                        saw_ins = true;
                    }
                    j += 1;
                }
                if !saw_del {
                    out.insert(i + 1, Utf16Diff::new(Operation::Delete, vec![hi]));
                }
                if !saw_ins {
                    out.insert(i + 1, Utf16Diff::new(Operation::Insert, vec![hi]));
                }
            }
            // Leading low surrogate on Equal: pull it into preceding Delete/Insert run.
            if out[i].units.first().copied().is_some_and(is_low_surrogate) {
                let lo = out[i].units.remove(0);
                let mut j = i;
                let mut saw_del = false;
                let mut saw_ins = false;
                while j > 0 && out[j - 1].operation != Operation::Equal {
                    j -= 1;
                    if out[j].operation == Operation::Delete {
                        out[j].units.push(lo);
                        saw_del = true;
                    } else if out[j].operation == Operation::Insert {
                        out[j].units.push(lo);
                        saw_ins = true;
                    }
                }
                if !saw_del {
                    out.insert(i, Utf16Diff::new(Operation::Delete, vec![lo]));
                    i += 1;
                }
                if !saw_ins {
                    out.insert(i, Utf16Diff::new(Operation::Insert, vec![lo]));
                    i += 1;
                }
            }
        }
        i += 1;
    }

    let mut result: Vec<crate::types::Diff> = Vec::with_capacity(out.len());
    for d in out {
        if d.units.is_empty() {
            continue;
        }
        let text = String::from_utf16_lossy(&d.units);
        if let Some(last) = result.last_mut() {
            if last.operation == d.operation {
                last.text.push_str(&text);
                continue;
            }
        }
        result.push(crate::types::Diff::new(d.operation, text));
    }
    result
}
