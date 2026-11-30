use crate::cleanup::cleanup_semantic;
use crate::compat::{diff_levenshtein, diff_text1, diff_text2, diff_xindex};
use crate::diff::DiffEngine;
use crate::error::{PatchApplyError, PatchParseError};
use crate::matching::match_units;
use crate::types::{
    ApplyResult, CancelToken, CleanupMode, Diff, DiffOptions, MatchOptions, Operation, Patch,
    PatchApplyRequest, PatchOptions, PatchParseOptions,
};
use std::fmt::Write as _;

/// Expand a patch's surrounding context using `text` until the context is unique
/// in `text` (or reaches `max_bits - margin * 2`), following Google DMP `patch_addContext_`.
pub fn patch_add_context(patch: &mut Patch, text: &str, options: PatchOptions) {
    if text.is_empty() {
        return;
    }
    let text_chars: Vec<char> = text.chars().collect();
    let margin = options.margin;
    let max_bits = options.max_bits.clamp(4, 64);
    let mut padding = 0usize;

    let start = patch.old_start.min(text_chars.len());
    let end = start.saturating_add(patch.old_len).min(text_chars.len());
    let mut pattern: Vec<char> = text_chars[start..end].to_vec();

    while pattern.len() < max_bits.saturating_sub(margin.saturating_mul(2)) {
        let first = find_first(&text_chars, &pattern);
        let last = find_last(&text_chars, &pattern);
        if first == last {
            break;
        }
        padding += margin;
        let new_start = patch.old_start.saturating_sub(padding);
        let new_end = patch
            .old_start
            .saturating_add(patch.old_len)
            .saturating_add(padding)
            .min(text_chars.len());
        if new_start == 0 && new_end == text_chars.len() {
            break;
        }
        pattern = text_chars[new_start..new_end].to_vec();
    }

    // Add one extra margin chunk for human readability and fuzzy anchor stability.
    padding += margin;

    let prefix_start = patch.old_start.saturating_sub(padding);
    let prefix_len = patch.old_start.saturating_sub(prefix_start);
    if prefix_len > 0 && prefix_start + prefix_len <= text_chars.len() {
        let prefix: String = text_chars[prefix_start..prefix_start + prefix_len]
            .iter()
            .collect();
        patch.diffs.insert(0, Diff::new(Operation::Equal, prefix));
        patch.old_start -= prefix_len;
        patch.new_start = patch.new_start.saturating_sub(prefix_len);
        patch.old_len += prefix_len;
        patch.new_len += prefix_len;
    }

    let suffix_start = patch
        .old_start
        .saturating_add(patch.old_len)
        .min(text_chars.len());
    let suffix_end = suffix_start.saturating_add(padding).min(text_chars.len());
    let suffix_len = suffix_end.saturating_sub(suffix_start);
    if suffix_len > 0 {
        let suffix: String = text_chars[suffix_start..suffix_end].iter().collect();
        patch.diffs.push(Diff::new(Operation::Equal, suffix));
        patch.old_len += suffix_len;
        patch.new_len += suffix_len;
    }
}

fn find_first(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_last(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(haystack.len());
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// Split patches larger than `options.max_bits` into smaller overlapping patches
/// so Bitap approximate matching can locate every hunk (Google DMP `patch_splitMax`).
pub fn patch_split_max(patches: &mut Vec<Patch>, options: PatchOptions) {
    let max_bits = options.max_bits.clamp(4, 64);
    let margin = options.margin;
    let mut x = 0usize;

    while x < patches.len() {
        if patches[x].old_len <= max_bits {
            x += 1;
            continue;
        }
        let mut bigpatch = patches.remove(x);
        let mut start1 = bigpatch.old_start;
        let mut start2 = bigpatch.new_start;
        let mut precontext: Vec<char> = Vec::new();

        while !bigpatch.diffs.is_empty() {
            let mut patch = Patch::new(
                start1.saturating_sub(precontext.len()),
                0,
                start2.saturating_sub(precontext.len()),
                0,
                Vec::new(),
            );
            let mut empty = true;
            if !precontext.is_empty() {
                patch.old_len = precontext.len();
                patch.new_len = precontext.len();
                patch.diffs.push(Diff::new(
                    Operation::Equal,
                    precontext.iter().collect::<String>(),
                ));
            }

            while !bigpatch.diffs.is_empty() && patch.old_len < max_bits.saturating_sub(margin) {
                let diff_type = bigpatch.diffs[0].operation;
                let diff_chars: Vec<char> = bigpatch.diffs[0].text.chars().collect();
                match diff_type {
                    Operation::Insert => {
                        patch.new_len += diff_chars.len();
                        start2 += diff_chars.len();
                        patch.diffs.push(bigpatch.diffs.remove(0));
                        empty = false;
                    }
                    Operation::Delete
                        if patch.diffs.len() == 1
                            && patch.diffs[0].operation == Operation::Equal
                            && diff_chars.len() > 2 * max_bits =>
                    {
                        // Large deletion: emit atomically to preserve context.
                        patch.old_len += diff_chars.len();
                        start1 += diff_chars.len();
                        empty = false;
                        patch.diffs.push(bigpatch.diffs.remove(0));
                    }
                    Operation::Delete | Operation::Equal => {
                        let room = max_bits
                            .saturating_sub(patch.old_len)
                            .saturating_sub(margin)
                            .max(1);
                        let take = diff_chars.len().min(room);
                        let chunk: String = diff_chars[..take].iter().collect();
                        patch.old_len += take;
                        start1 += take;
                        if diff_type == Operation::Equal {
                            patch.new_len += take;
                            start2 += take;
                        } else {
                            empty = false;
                        }
                        patch.diffs.push(Diff::new(diff_type, chunk));
                        if take == diff_chars.len() {
                            bigpatch.diffs.remove(0);
                        } else {
                            bigpatch.diffs[0].text = diff_chars[take..].iter().collect();
                        }
                    }
                }
            }

            // Compute precontext for the next sub-patch.
            let patch_t2: Vec<char> = diff_text2(&patch.diffs).chars().collect();
            let pre_start = patch_t2.len().saturating_sub(margin);
            precontext = patch_t2[pre_start..].to_vec();

            // Append postcontext from remaining bigpatch text1.
            let remaining_t1: Vec<char> = diff_text1(&bigpatch.diffs).chars().collect();
            let post_len = remaining_t1.len().min(margin);
            if post_len > 0 {
                let post: String = remaining_t1[..post_len].iter().collect();
                patch.old_len += post_len;
                patch.new_len += post_len;
                if let Some(last) = patch.diffs.last_mut() {
                    if last.operation == Operation::Equal {
                        last.text.push_str(&post);
                    } else {
                        patch.diffs.push(Diff::new(Operation::Equal, post));
                    }
                } else {
                    patch.diffs.push(Diff::new(Operation::Equal, post));
                }
            }

            if !empty {
                patches.insert(x, patch);
                x += 1;
            }
        }
    }
}

pub fn patch_make(old: &str, new: &str, options: DiffOptions) -> Vec<Patch> {
    patch_make_with_options(old, new, PatchOptions::default(), options)
}

pub fn patch_make_with_options(
    old: &str,
    new: &str,
    patch_options: PatchOptions,
    diff_options: DiffOptions,
) -> Vec<Patch> {
    let (_, _, max_input_units) = diff_options.effective_limits();
    let old_len = old.chars().count();
    let new_len = new.chars().count();
    if old_len > max_input_units || new_len > max_input_units {
        return vec![Patch::new(
            0,
            old_len,
            0,
            new_len,
            vec![
                Diff::new(Operation::Delete, old),
                Diff::new(Operation::Insert, new),
            ],
        )];
    }

    let mut diffs = DiffEngine::new(diff_options).diff(old, new);
    if diffs.len() > 2 && diff_options.cleanup == CleanupMode::None {
        cleanup_semantic(&mut diffs);
    }
    patch_make_from_diffs(old, &diffs, patch_options)
}

/// Build patches directly from an existing diff list against `old` text
/// (Google DMP `patch_make(text1, diffs)`).
pub fn patch_make_from_diffs(old: &str, diffs: &[Diff], options: PatchOptions) -> Vec<Patch> {
    if diffs.is_empty() {
        return Vec::new();
    }
    let margin = options.margin.max(options.context);
    let mut patches: Vec<Patch> = Vec::new();
    let mut patch = Patch::new(0, 0, 0, 0, Vec::new());
    let mut prepatch_text = old.to_string();
    let mut postpatch_text = old.to_string();
    let mut char_count1 = 0usize;
    let mut char_count2 = 0usize;

    for (idx, diff) in diffs.iter().enumerate() {
        let diff_len = diff.text.chars().count();
        if patch.diffs.is_empty() && diff.operation != Operation::Equal {
            patch.old_start = char_count1;
            patch.new_start = char_count2;
        }

        match diff.operation {
            Operation::Insert => {
                patch.diffs.push(diff.clone());
                patch.new_len += diff_len;
                postpatch_text = insert_at_char(&postpatch_text, char_count2, &diff.text);
                char_count2 += diff_len;
            }
            Operation::Delete => {
                patch.old_len += diff_len;
                patch.diffs.push(diff.clone());
                postpatch_text = remove_char_range(&postpatch_text, char_count2, diff_len);
                char_count1 += diff_len;
            }
            Operation::Equal => {
                if diff_len <= 2 * margin && !patch.diffs.is_empty() && idx + 1 != diffs.len() {
                    patch.diffs.push(diff.clone());
                    patch.old_len += diff_len;
                    patch.new_len += diff_len;
                } else if diff_len >= 2 * margin && !patch.diffs.is_empty() {
                    patch_add_context(&mut patch, &prepatch_text, options);
                    patches.push(patch);
                    patch = Patch::new(0, 0, 0, 0, Vec::new());
                    prepatch_text = postpatch_text.clone();
                    char_count1 = char_count2;
                }
                char_count1 += diff_len;
                char_count2 += diff_len;
            }
        }
    }

    if !patch.diffs.is_empty() {
        patch_add_context(&mut patch, &prepatch_text, options);
        patches.push(patch);
    }

    patches
}

fn insert_at_char(s: &str, char_idx: usize, insert: &str) -> String {
    let byte_idx = s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b);
    let mut out = String::with_capacity(s.len() + insert.len());
    out.push_str(&s[..byte_idx]);
    out.push_str(insert);
    out.push_str(&s[byte_idx..]);
    out
}

fn remove_char_range(s: &str, char_idx: usize, char_len: usize) -> String {
    let start_b = s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b);
    let end_b = s
        .char_indices()
        .nth(char_idx + char_len)
        .map_or(s.len(), |(b, _)| b);
    let mut out = String::with_capacity(s.len().saturating_sub(end_b - start_b));
    out.push_str(&s[..start_b]);
    out.push_str(&s[end_b..]);
    out
}

/// Serialize patches using the Google Diff Match Patch text wire format
/// (`encodeURI` unescaped set + literal spaces).
pub fn patch_to_text(patches: &[Patch]) -> String {
    let mut out = String::new();
    for patch in patches {
        out.push_str("@@ -");
        out.push_str(&header_position(patch.old_start, patch.old_len));
        out.push_str(" +");
        out.push_str(&header_position(patch.new_start, patch.new_len));
        out.push_str(" @@\n");
        for diff in &patch.diffs {
            let prefix = match diff.operation {
                Operation::Delete => '-',
                Operation::Insert => '+',
                Operation::Equal => ' ',
            };
            out.push(prefix);
            out.push_str(&dmp_encode_uri(&diff.text));
            out.push('\n');
        }
    }
    out
}

fn header_position(start: usize, len: usize) -> String {
    if len == 0 {
        format!("{start},0")
    } else if len == 1 {
        (start + 1).to_string()
    } else {
        format!("{},{}", start + 1, len)
    }
}

/// Google DMP `encodeURI` with `%20` restored to literal `' '`.
pub(crate) fn dmp_encode_uri(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b' '
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')'
            | b';'
            | b'/'
            | b'?'
            | b':'
            | b'@'
            | b'&'
            | b'='
            | b'+'
            | b'$'
            | b','
            | b'#' => out.push(byte as char),
            _ => {
                let _ = write!(&mut out, "%{:02X}", byte);
            }
        }
    }
    out
}

pub(crate) fn percent_decode(input: &str) -> Result<String, PatchParseError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(PatchParseError::InvalidPercentEncoding);
            }
            let hi = hex(bytes[i + 1]).ok_or(PatchParseError::InvalidPercentEncoding)?;
            let lo = hex(bytes[i + 2]).ok_or(PatchParseError::InvalidPercentEncoding)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| PatchParseError::InvalidPercentEncoding)
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

pub fn patch_from_text(input: &str) -> Result<Vec<Patch>, PatchParseError> {
    patch_from_text_with_options(input, PatchParseOptions::default())
}

/// Defensive, panic-free DMP patch parser with strict UTF-8 boundary handling,
/// overflow checks, length verification, and resource limits.
pub fn patch_from_text_with_options(
    input: &str,
    options: PatchParseOptions,
) -> Result<Vec<Patch>, PatchParseError> {
    if input.len() > options.max_input_bytes {
        return Err(PatchParseError::LimitExceeded);
    }

    let mut patches = Vec::new();
    let mut current: Option<Patch> = None;

    for raw in input.lines() {
        let line = raw.trim_end_matches('\r');
        if line.len() > options.max_line_bytes {
            return Err(PatchParseError::LimitExceeded);
        }
        if line.starts_with("@@ ") {
            if let Some(patch) = current.take() {
                patches.push(patch);
                if patches.len() > options.max_patches {
                    return Err(PatchParseError::LimitExceeded);
                }
            }
            current = Some(parse_header(line)?);
            continue;
        }
        if line.is_empty() {
            continue;
        }

        let patch = current
            .as_mut()
            .ok_or_else(|| PatchParseError::InvalidDiffLine(line.to_string()))?;

        // Check first ASCII byte safely — never slice at byte index 1 before checking ASCII.
        let (operation, payload) = if let Some(rest) = line.strip_prefix('-') {
            (Operation::Delete, rest)
        } else if let Some(rest) = line.strip_prefix('+') {
            (Operation::Insert, rest)
        } else if let Some(rest) = line.strip_prefix(' ') {
            (Operation::Equal, rest)
        } else {
            return Err(PatchParseError::InvalidDiffLine(line.to_string()));
        };

        patch
            .diffs
            .push(Diff::new(operation, percent_decode(payload)?));
    }

    if let Some(patch) = current.take() {
        patches.push(patch);
        if patches.len() > options.max_patches {
            return Err(PatchParseError::LimitExceeded);
        }
    }

    for patch in &patches {
        let mut old_len = 0usize;
        let mut new_len = 0usize;
        for diff in &patch.diffs {
            let n = diff.text.chars().count();
            match diff.operation {
                Operation::Delete => {
                    old_len = old_len
                        .checked_add(n)
                        .ok_or(PatchParseError::InvalidLength)?;
                }
                Operation::Insert => {
                    new_len = new_len
                        .checked_add(n)
                        .ok_or(PatchParseError::InvalidLength)?;
                }
                Operation::Equal => {
                    old_len = old_len
                        .checked_add(n)
                        .ok_or(PatchParseError::InvalidLength)?;
                    new_len = new_len
                        .checked_add(n)
                        .ok_or(PatchParseError::InvalidLength)?;
                }
            }
        }
        if old_len != patch.old_len || new_len != patch.new_len {
            return Err(PatchParseError::InvalidLength);
        }
    }

    Ok(patches)
}

fn parse_header(line: &str) -> Result<Patch, PatchParseError> {
    let body = line
        .strip_prefix("@@ -")
        .and_then(|value| value.strip_suffix(" @@"))
        .ok_or_else(|| PatchParseError::InvalidHeader(line.to_string()))?;
    let (old_range, new_range) = body
        .split_once(" +")
        .ok_or_else(|| PatchParseError::InvalidHeader(line.to_string()))?;
    let (old_start, old_len) = parse_header_range(old_range)?;
    let (new_start, new_len) = parse_header_range(new_range)?;
    // Verify start + len cannot overflow usize.
    let _ = old_start
        .checked_add(old_len)
        .ok_or_else(|| PatchParseError::InvalidHeader(line.to_string()))?;
    let _ = new_start
        .checked_add(new_len)
        .ok_or_else(|| PatchParseError::InvalidHeader(line.to_string()))?;
    Ok(Patch::new(
        old_start,
        old_len,
        new_start,
        new_len,
        Vec::new(),
    ))
}

fn parse_header_range(s: &str) -> Result<(usize, usize), PatchParseError> {
    let (start_text, len_text) = s
        .split_once(',')
        .map_or((s, None), |(start, len)| (start, Some(len)));

    let start = start_text
        .parse::<usize>()
        .map_err(|_| PatchParseError::InvalidHeader(s.to_string()))?;

    match len_text {
        None if start == 0 => Ok((0, 0)),
        None => Ok((start - 1, 1)),
        Some("0") => Ok((start, 0)),
        Some(len) => {
            let len = len
                .parse::<usize>()
                .map_err(|_| PatchParseError::InvalidHeader(s.to_string()))?;
            if start == 0 && len > 0 {
                return Err(PatchParseError::InvalidHeader(s.to_string()));
            }
            Ok((start.saturating_sub(1), len))
        }
    }
}

/// Apply patches with default [`PatchOptions`].
pub fn patch_apply(
    patches: &[Patch],
    text: &str,
    match_options: MatchOptions,
) -> Result<ApplyResult, PatchApplyError> {
    patch_apply_with_options(patches, text, PatchOptions::default(), match_options, None)
}

/// Full Google DMP fuzzy patch application with boundary padding, `patch_split_max`,
/// Bitap matching, diff-based fuzzy splicing, `delete_threshold` protection, and
/// cooperative cancellation.
pub fn patch_apply_with_options(
    patches: &[Patch],
    text: &str,
    patch_options: PatchOptions,
    match_options: MatchOptions,
    cancel: Option<CancelToken>,
) -> Result<ApplyResult, PatchApplyError> {
    if patches.is_empty() {
        return Ok(ApplyResult {
            text: text.to_owned(),
            applied: Vec::new(),
        });
    }
    if patches.len() > 10_000 {
        return Err(PatchApplyError::SearchLimit);
    }

    let mut work_patches: Vec<Patch> = patches.to_vec();
    let pad_len = patch_options.margin;
    let null_padding: Vec<char> = (1..=pad_len)
        .map(|i| char::from_u32(i as u32).unwrap_or('\x01'))
        .collect();
    add_padding(&mut work_patches, &null_padding);
    patch_split_max(&mut work_patches, patch_options);

    let mut current: Vec<char> = Vec::with_capacity(text.chars().count() + 2 * pad_len);
    current.extend_from_slice(&null_padding);
    current.extend(text.chars());
    current.extend_from_slice(&null_padding);

    let max_bits = patch_options.max_bits.clamp(4, 64);
    let mut delta: isize = 0;
    let mut results = vec![false; work_patches.len()];

    for (x, patch) in work_patches.iter().enumerate() {
        if cancel.as_ref().is_some_and(CancelToken::cancelled) {
            return Err(PatchApplyError::Cancelled);
        }

        let expected_loc =
            (patch.new_start as isize + delta).clamp(0, current.len() as isize) as usize;
        let text1: Vec<char> = diff_text1(&patch.diffs).chars().collect();

        let (start_loc, end_loc) = if text1.len() > max_bits {
            let head = &text1[..max_bits];
            let s = match_units(&current, head, expected_loc, match_options, cancel.clone());
            let e = if s.is_some() {
                let tail = &text1[text1.len() - max_bits..];
                let e_hint = expected_loc + text1.len() - max_bits;
                match_units(&current, tail, e_hint, match_options, cancel.clone())
            } else {
                None
            };
            match (s, e) {
                (Some(sv), Some(ev)) if sv < ev => (Some(sv), Some(ev)),
                _ => (None, None),
            }
        } else {
            let s = match_units(
                &current,
                &text1,
                expected_loc,
                match_options,
                cancel.clone(),
            );
            (s, None)
        };

        let Some(start_loc) = start_loc else {
            results[x] = false;
            delta -= patch.new_len as isize - patch.old_len as isize;
            continue;
        };

        results[x] = true;
        delta = start_loc as isize - expected_loc as isize;

        let span_end = match end_loc {
            Some(ev) => (ev + max_bits).min(current.len()),
            None => (start_loc + text1.len()).min(current.len()),
        };
        let text2 = &current[start_loc..span_end];

        if text1.as_slice() == text2 {
            // Perfect match — apply directly.
            let replacement: Vec<char> = diff_text2(&patch.diffs).chars().collect();
            current.splice(start_loc..span_end, replacement);
        } else {
            // Fuzzy match — diff expected vs actual window and map edits via xIndex.
            let text1_str: String = text1.iter().collect();
            let text2_str: String = text2.iter().collect();
            let fuzzy_opts = DiffOptions {
                use_line_mode: false,
                cleanup: CleanupMode::None,
                semantic_cleanup: false,
                ..DiffOptions::default()
            };
            let diffs = DiffEngine::new(fuzzy_opts).diff_with_cancel(
                &text1_str,
                &text2_str,
                cancel.clone(),
            );
            if text1.len() > max_bits
                && (diff_levenshtein(&diffs.diffs) as f64 / text1.len() as f64)
                    > patch_options.delete_threshold
            {
                results[x] = false;
                continue;
            }
            // Check delete_threshold even on shorter fuzzy windows to prevent clobbering.
            if !text1.is_empty()
                && (diff_levenshtein(&diffs.diffs) as f64 / text1.len() as f64)
                    > patch_options.delete_threshold
            {
                results[x] = false;
                continue;
            }

            let mut index1 = 0usize;
            for diff in &patch.diffs {
                let dlen = diff.text.chars().count();
                if diff.operation != Operation::Equal {
                    let index2 = diff_xindex(&diffs.diffs, index1);
                    match diff.operation {
                        Operation::Insert => {
                            let pos = (start_loc + index2).min(current.len());
                            current.splice(pos..pos, diff.text.chars());
                        }
                        Operation::Delete => {
                            let end_idx2 = diff_xindex(&diffs.diffs, index1 + dlen);
                            let del_start = (start_loc + index2).min(current.len());
                            let del_end = (start_loc + end_idx2).min(current.len());
                            if del_start <= del_end {
                                current.splice(del_start..del_end, std::iter::empty());
                            }
                        }
                        Operation::Equal => {}
                    }
                }
                if diff.operation != Operation::Delete {
                    index1 += dlen;
                }
            }
        }
    }

    // Strip padding safely from both ends.
    let strip_start = pad_len.min(current.len());
    let strip_end = current.len().saturating_sub(pad_len).max(strip_start);
    let final_text: String = current[strip_start..strip_end].iter().collect();

    Ok(ApplyResult {
        text: final_text,
        applied: results,
    })
}

fn add_padding(patches: &mut [Patch], padding: &[char]) {
    if padding.is_empty() || patches.is_empty() {
        return;
    }
    let pad_len = padding.len();
    let pad_str: String = padding.iter().collect();

    for patch in patches.iter_mut() {
        patch.old_start += pad_len;
        patch.new_start += pad_len;
    }

    // Pad first patch if needed.
    if let Some(first) = patches.first_mut() {
        let needs_prepend = first.diffs.is_empty() || first.diffs[0].operation != Operation::Equal;
        if needs_prepend {
            first
                .diffs
                .insert(0, Diff::new(Operation::Equal, pad_str.clone()));
            first.old_start = first.old_start.saturating_sub(pad_len);
            first.new_start = first.new_start.saturating_sub(pad_len);
            first.old_len += pad_len;
            first.new_len += pad_len;
        } else {
            let existing = first.diffs[0].text.chars().count();
            if pad_len > existing {
                let extra = pad_len - existing;
                let prefix: String = padding[existing..].iter().collect();
                first.diffs[0].text = format!("{prefix}{}", first.diffs[0].text);
                first.old_start = first.old_start.saturating_sub(extra);
                first.new_start = first.new_start.saturating_sub(extra);
                first.old_len += extra;
                first.new_len += extra;
            }
        }
    }

    // Pad last patch if needed.
    if let Some(last) = patches.last_mut() {
        let needs_append = last
            .diffs
            .last()
            .is_none_or(|d| d.operation != Operation::Equal);
        if needs_append {
            last.diffs.push(Diff::new(Operation::Equal, pad_str));
            last.old_len += pad_len;
            last.new_len += pad_len;
        } else if let Some(tail) = last.diffs.last_mut() {
            let existing = tail.text.chars().count();
            if pad_len > existing {
                let extra = pad_len - existing;
                let suffix: String = padding[..extra].iter().collect();
                tail.text.push_str(&suffix);
                last.old_len += extra;
                last.new_len += extra;
            }
        }
    }
}

impl PatchApplyRequest<'_> {
    pub fn execute(&self) -> Result<ApplyResult, PatchApplyError> {
        patch_apply_with_options(
            &self.patches,
            self.text,
            self.patch_options,
            self.options,
            self.cancel.clone(),
        )
    }
}
