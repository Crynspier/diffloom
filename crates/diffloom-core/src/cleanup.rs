use crate::sequence::{Unit, UnitDiff};
use crate::types::{CleanupMode, Diff, DiffOptions, Operation};

/// Length of the longest suffix of `a` that is a prefix of `b` (DMP `diff_commonOverlap_`).
pub fn common_overlap(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    common_overlap_units(&a_chars, &b_chars)
}

pub(crate) fn common_overlap_units<T: Unit>(a: &[T], b: &[T]) -> usize {
    let a_len = a.len();
    let b_len = b.len();
    if a_len == 0 || b_len == 0 {
        return 0;
    }
    let (a, b, max_len) = if a_len > b_len {
        (&a[a_len - b_len..], b, b_len)
    } else {
        (a, &b[..a_len], a_len)
    };
    if a == b {
        return max_len;
    }
    // Exponential probing followed by binary refinement (Google DMP algorithm).
    let mut best = 0usize;
    let mut length = 1usize;
    loop {
        let pattern = &a[a.len() - length..];
        let found = find_subslice(b, pattern);
        match found {
            None => return best,
            Some(pos) => {
                length += pos;
                if pos == 0 || a[a.len() - length..] == b[..length] {
                    best = length;
                    length += 1;
                }
                if length > max_len {
                    return best;
                }
            }
        }
    }
}

pub(crate) fn find_subslice<T: Eq>(haystack: &[T], needle: &[T]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub(crate) fn common_prefix_len<T: Eq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

pub(crate) fn common_suffix_len<T: Eq>(a: &[T], b: &[T]) -> usize {
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

/// Exact Google DMP `diff_cleanupMerge` over generic sequence units.
/// Strictly preserves reconstruction of both source and destination sequences.
pub(crate) fn cleanup_merge_units<T: Unit>(diffs: &mut Vec<UnitDiff<T>>) {
    loop {
        diffs.push(UnitDiff::new(Operation::Equal, Vec::new()));
        let mut pointer = 0usize;
        let mut count_delete = 0usize;
        let mut count_insert = 0usize;
        let mut text_delete: Vec<T> = Vec::new();
        let mut text_insert: Vec<T> = Vec::new();

        while pointer < diffs.len() {
            match diffs[pointer].operation {
                Operation::Insert => {
                    count_insert += 1;
                    text_insert.extend_from_slice(&diffs[pointer].units);
                    pointer += 1;
                }
                Operation::Delete => {
                    count_delete += 1;
                    text_delete.extend_from_slice(&diffs[pointer].units);
                    pointer += 1;
                }
                Operation::Equal => {
                    if count_delete + count_insert > 1 {
                        if count_delete != 0 && count_insert != 0 {
                            // Factor out any common prefix.
                            let common_pre = common_prefix_len(&text_delete, &text_insert);
                            if common_pre > 0 {
                                let common: Vec<T> = text_delete[..common_pre].to_vec();
                                if pointer > count_delete + count_insert {
                                    let prev = pointer - count_delete - count_insert - 1;
                                    diffs[prev].units.extend_from_slice(&common);
                                } else {
                                    diffs.insert(0, UnitDiff::new(Operation::Equal, common));
                                    pointer += 1;
                                }
                                text_delete.drain(..common_pre);
                                text_insert.drain(..common_pre);
                            }
                            // Factor out any common suffix.
                            let common_suf = common_suffix_len(&text_delete, &text_insert);
                            if common_suf > 0 {
                                let mut combined =
                                    text_delete[text_delete.len() - common_suf..].to_vec();
                                combined.extend_from_slice(&diffs[pointer].units);
                                diffs[pointer].units = combined;
                                text_delete.truncate(text_delete.len() - common_suf);
                                text_insert.truncate(text_insert.len() - common_suf);
                            }
                        }
                        let start = pointer - count_delete - count_insert;
                        let mut replacement = Vec::new();
                        if !text_delete.is_empty() {
                            replacement.push(UnitDiff::new(
                                Operation::Delete,
                                std::mem::take(&mut text_delete),
                            ));
                        }
                        if !text_insert.is_empty() {
                            replacement.push(UnitDiff::new(
                                Operation::Insert,
                                std::mem::take(&mut text_insert),
                            ));
                        }
                        let repl_len = replacement.len();
                        diffs.splice(start..pointer, replacement);
                        pointer = start + repl_len + 1;
                    } else if pointer != 0 && diffs[pointer - 1].operation == Operation::Equal {
                        let tail = std::mem::take(&mut diffs[pointer].units);
                        diffs[pointer - 1].units.extend_from_slice(&tail);
                        diffs.remove(pointer);
                    } else {
                        pointer += 1;
                    }
                    count_insert = 0;
                    count_delete = 0;
                    text_delete.clear();
                    text_insert.clear();
                }
            }
        }

        if diffs.last().is_some_and(|d| d.units.is_empty()) {
            diffs.pop();
        }
        diffs.retain(|d| !d.units.is_empty());

        // Second pass: shift single edits surrounded by equalities to expose merges.
        let mut changes = false;
        let mut i = 1usize;
        while i + 1 < diffs.len() {
            if diffs[i - 1].operation == Operation::Equal
                && diffs[i + 1].operation == Operation::Equal
            {
                let prev_len = diffs[i - 1].units.len();
                let next_len = diffs[i + 1].units.len();
                let cur_len = diffs[i].units.len();
                if cur_len >= prev_len
                    && diffs[i].units[cur_len - prev_len..] == diffs[i - 1].units[..]
                {
                    // Shift edit left over the previous equality.
                    let prev_units = std::mem::take(&mut diffs[i - 1].units);
                    let mut new_cur = prev_units.clone();
                    new_cur.extend_from_slice(&diffs[i].units[..cur_len - prev_len]);
                    diffs[i].units = new_cur;
                    let mut new_next = prev_units;
                    new_next.extend_from_slice(&diffs[i + 1].units);
                    diffs[i + 1].units = new_next;
                    diffs.remove(i - 1);
                    changes = true;
                    continue;
                } else if cur_len >= next_len
                    && diffs[i].units[..next_len] == diffs[i + 1].units[..]
                {
                    // Shift edit right over the next equality.
                    let next_units = std::mem::take(&mut diffs[i + 1].units);
                    diffs[i - 1].units.extend_from_slice(&next_units);
                    let mut new_cur = diffs[i].units[next_len..].to_vec();
                    new_cur.extend_from_slice(&next_units);
                    diffs[i].units = new_cur;
                    diffs.remove(i + 1);
                    changes = true;
                    continue;
                }
            }
            i += 1;
        }

        if !changes {
            break;
        }
    }
}

/// Exact Google DMP `diff_cleanupMerge` on `Vec<Diff>`.
pub fn cleanup_merge(diffs: &mut Vec<Diff>) {
    let mut units = diffs_to_char_units(diffs);
    cleanup_merge_units(&mut units);
    *diffs = char_units_to_diffs(units);
}

/// Legacy compatibility alias for [`cleanup_merge`].
pub fn merge_diffs_with(diffs: &mut Vec<Diff>, _edit_cost: u32) {
    cleanup_merge(diffs);
}

pub(crate) fn merge_diffs(diffs: &mut Vec<Diff>) {
    cleanup_merge(diffs);
}

/// Google DMP `diff_cleanupSemanticScore_`:
/// 6 = start/end of string, 5 = blank line, 4 = line break,
/// 3 = end of sentence, 2 = whitespace, 1 = non-alphanumeric, 0 = alphanumeric.
pub fn semantic_score(one: &str, two: &str) -> i32 {
    if one.is_empty() || two.is_empty() {
        return 6;
    }
    let c1 = one.chars().last().unwrap_or('\0');
    let c2 = two.chars().next().unwrap_or('\0');
    let non_alpha1 = !c1.is_alphanumeric();
    let non_alpha2 = !c2.is_alphanumeric();
    let ws1 = non_alpha1 && c1.is_whitespace();
    let ws2 = non_alpha2 && c2.is_whitespace();
    let lb1 = ws1 && matches!(c1, '\r' | '\n');
    let lb2 = ws2 && matches!(c2, '\r' | '\n');
    let bl1 = lb1 && (one.ends_with("\n\n") || one.ends_with("\n\r\n"));
    let bl2 = lb2 && (two.starts_with("\n\n") || two.starts_with("\r\n\r\n"));

    if bl1 || bl2 {
        5
    } else if lb1 || lb2 {
        4
    } else if non_alpha1 && !ws1 && ws2 {
        3
    } else if ws1 || ws2 {
        2
    } else if non_alpha1 || non_alpha2 {
        1
    } else {
        0
    }
}

/// Exact Google DMP `diff_cleanupSemanticLossless`: shifts single edits to align
/// with word, sentence, or line boundaries without increasing edit distance.
pub fn cleanup_semantic_lossless(diffs: &mut Vec<Diff>) {
    let mut pointer = 1usize;
    while pointer + 1 < diffs.len() {
        if diffs[pointer - 1].operation == Operation::Equal
            && diffs[pointer + 1].operation == Operation::Equal
        {
            let mut eq1: Vec<char> = diffs[pointer - 1].text.chars().collect();
            let mut edit: Vec<char> = diffs[pointer].text.chars().collect();
            let mut eq2: Vec<char> = diffs[pointer + 1].text.chars().collect();

            // Shift edit as far left as possible.
            let common_offset = common_suffix_len(&eq1, &edit);
            if common_offset > 0 {
                let common: Vec<char> = edit[edit.len() - common_offset..].to_vec();
                eq1.truncate(eq1.len() - common_offset);
                let mut new_edit = common.clone();
                new_edit.extend_from_slice(&edit[..edit.len() - common_offset]);
                edit = new_edit;
                let mut new_eq2 = common;
                new_eq2.extend_from_slice(&eq2);
                eq2 = new_eq2;
            }

            let mut best_eq1 = eq1.clone();
            let mut best_edit = edit.clone();
            let mut best_eq2 = eq2.clone();
            let mut best_score = score_chars(&eq1, &edit) + score_chars(&edit, &eq2);

            while !edit.is_empty() && !eq2.is_empty() && edit[0] == eq2[0] {
                let ch = edit.remove(0);
                eq1.push(ch);
                edit.push(eq2.remove(0));
                let score = score_chars(&eq1, &edit) + score_chars(&edit, &eq2);
                if score >= best_score {
                    best_score = score;
                    best_eq1 = eq1.clone();
                    best_edit = edit.clone();
                    best_eq2 = eq2.clone();
                }
            }

            let best_eq1_str: String = best_eq1.into_iter().collect();
            if diffs[pointer - 1].text != best_eq1_str {
                if !best_eq1_str.is_empty() {
                    diffs[pointer - 1].text = best_eq1_str;
                } else {
                    diffs.remove(pointer - 1);
                    pointer -= 1;
                }
                diffs[pointer].text = best_edit.into_iter().collect();
                let best_eq2_str: String = best_eq2.into_iter().collect();
                if !best_eq2_str.is_empty() {
                    diffs[pointer + 1].text = best_eq2_str;
                } else {
                    diffs.remove(pointer + 1);
                    pointer = pointer.saturating_sub(1);
                }
            }
        }
        pointer += 1;
    }
}

fn score_chars(a: &[char], b: &[char]) -> i32 {
    let sa: String = a.iter().collect();
    let sb: String = b.iter().collect();
    semantic_score(&sa, &sb)
}

/// Exact Google DMP `diff_cleanupSemantic`: eliminates semantically trivial
/// equalities by splitting them into `Delete` + `Insert`, runs lossless
/// boundary alignment, and extracts large delete/insert overlaps.
pub fn cleanup_semantic(diffs: &mut Vec<Diff>) {
    let mut changes = false;
    let mut equalities: Vec<usize> = Vec::new();
    let mut last_equality: Option<String> = None;
    let mut pointer = 0usize;
    let mut len_ins1 = 0usize;
    let mut len_del1 = 0usize;
    let mut len_ins2 = 0usize;
    let mut len_del2 = 0usize;

    while pointer < diffs.len() {
        if diffs[pointer].operation == Operation::Equal {
            equalities.push(pointer);
            len_ins1 = len_ins2;
            len_del1 = len_del2;
            len_ins2 = 0;
            len_del2 = 0;
            last_equality = Some(diffs[pointer].text.clone());
        } else {
            let n = diffs[pointer].text.chars().count();
            if diffs[pointer].operation == Operation::Insert {
                len_ins2 += n;
            } else {
                len_del2 += n;
            }
            if let Some(ref eq_text) = last_equality {
                let eq_len = eq_text.chars().count();
                if eq_len <= len_ins1.max(len_del1) && eq_len <= len_ins2.max(len_del2) {
                    if let Some(eq_idx) = equalities.pop() {
                        // Lossless split: Equal(x) -> Delete(x) + Insert(x).
                        let text = diffs[eq_idx].text.clone();
                        diffs[eq_idx] = Diff::new(Operation::Delete, text.clone());
                        diffs.insert(eq_idx + 1, Diff::new(Operation::Insert, text));
                        equalities.pop();
                        pointer = equalities.last().copied().map_or(0, |p| p + 1);
                        len_ins1 = 0;
                        len_del1 = 0;
                        len_ins2 = 0;
                        len_del2 = 0;
                        last_equality = None;
                        changes = true;
                        continue;
                    }
                }
            }
        }
        pointer += 1;
    }

    if changes {
        cleanup_merge(diffs);
    }
    cleanup_semantic_lossless(diffs);

    // Second pass: find overlaps between adjacent deletions and insertions.
    let mut i = 1usize;
    while i < diffs.len() {
        if diffs[i - 1].operation == Operation::Delete && diffs[i].operation == Operation::Insert {
            let del_chars: Vec<char> = diffs[i - 1].text.chars().collect();
            let ins_chars: Vec<char> = diffs[i].text.chars().collect();
            let ov1 = common_overlap_units(&del_chars, &ins_chars);
            let ov2 = common_overlap_units(&ins_chars, &del_chars);
            if ov1 >= ov2 {
                if ov1 * 2 >= del_chars.len() || ov1 * 2 >= ins_chars.len() {
                    let del_left: String = del_chars[..del_chars.len() - ov1].iter().collect();
                    let eq_mid: String = ins_chars[..ov1].iter().collect();
                    let ins_right: String = ins_chars[ov1..].iter().collect();
                    diffs[i - 1] = Diff::new(Operation::Delete, del_left);
                    diffs.insert(i, Diff::new(Operation::Equal, eq_mid));
                    diffs[i + 1] = Diff::new(Operation::Insert, ins_right);
                    i += 1;
                }
            } else if ov2 * 2 >= del_chars.len() || ov2 * 2 >= ins_chars.len() {
                let ins_left: String = ins_chars[..ins_chars.len() - ov2].iter().collect();
                let eq_mid: String = del_chars[..ov2].iter().collect();
                let del_right: String = del_chars[ov2..].iter().collect();
                diffs[i - 1] = Diff::new(Operation::Insert, ins_left);
                diffs.insert(i, Diff::new(Operation::Equal, eq_mid));
                diffs[i + 1] = Diff::new(Operation::Delete, del_right);
                i += 1;
            }
            i += 1;
        }
        i += 1;
    }

    diffs.retain(|d| !d.text.is_empty());
}

/// Semantic cleanup with explicit `edit_cost` threshold (kept for API compatibility).
pub fn semantic_cleanup_with(diffs: &mut Vec<Diff>, _edit_cost: u32) {
    cleanup_semantic(diffs);
}

/// Exact Google DMP `diff_cleanupEfficiency`: reduces the number of edits by
/// eliminating operationally trivial equalities below `edit_cost`.
pub fn cleanup_efficiency(diffs: &mut Vec<Diff>, edit_cost: u32) {
    let cost = edit_cost as usize;
    let mut changes = false;
    let mut equalities: Vec<usize> = Vec::new();
    let mut last_equality: Option<String> = None;
    let mut pointer = 0usize;
    let mut pre_ins = false;
    let mut pre_del = false;
    let mut post_ins = false;
    let mut post_del = false;

    while pointer < diffs.len() {
        if diffs[pointer].operation == Operation::Equal {
            let eq_len = diffs[pointer].text.chars().count();
            if eq_len < cost && (post_ins || post_del) {
                equalities.push(pointer);
                pre_ins = post_ins;
                pre_del = post_del;
                last_equality = Some(diffs[pointer].text.clone());
            } else {
                equalities.clear();
                last_equality = None;
            }
            post_ins = false;
            post_del = false;
        } else {
            if diffs[pointer].operation == Operation::Delete {
                post_del = true;
            } else {
                post_ins = true;
            }
            if let Some(ref eq_text) = last_equality {
                let eq_len = eq_text.chars().count();
                let flags = usize::from(pre_ins)
                    + usize::from(pre_del)
                    + usize::from(post_ins)
                    + usize::from(post_del);
                let split_big = pre_ins && pre_del && post_ins && post_del;
                let split_small = eq_len < cost / 2 && flags == 3;
                if split_big || split_small {
                    if let Some(eq_idx) = equalities.pop() {
                        let text = diffs[eq_idx].text.clone();
                        diffs[eq_idx] = Diff::new(Operation::Delete, text.clone());
                        diffs.insert(eq_idx + 1, Diff::new(Operation::Insert, text));
                        last_equality = None;
                        if pre_ins && pre_del {
                            post_ins = true;
                            post_del = true;
                            equalities.clear();
                        } else {
                            equalities.pop();
                            pointer = equalities.last().copied().map_or(0, |p| p + 1);
                            post_ins = false;
                            post_del = false;
                        }
                        changes = true;
                        continue;
                    }
                }
            }
        }
        pointer += 1;
    }

    if changes {
        cleanup_merge(diffs);
    }
}

pub(crate) fn apply_cleanup(diffs: &mut Vec<Diff>, options: DiffOptions) {
    let mode = if !options.semantic_cleanup && options.cleanup == CleanupMode::Semantic {
        CleanupMode::Merge
    } else {
        options.cleanup
    };
    match mode {
        CleanupMode::None => {}
        CleanupMode::Merge => cleanup_merge(diffs),
        CleanupMode::Semantic => cleanup_semantic(diffs),
        CleanupMode::SemanticLossless => cleanup_semantic_lossless(diffs),
        CleanupMode::Efficiency => cleanup_efficiency(diffs, options.edit_cost),
    }
}

fn diffs_to_char_units(diffs: &[Diff]) -> Vec<UnitDiff<char>> {
    diffs
        .iter()
        .map(|d| UnitDiff::new(d.operation, d.text.chars().collect()))
        .collect()
}

fn char_units_to_diffs(units: Vec<UnitDiff<char>>) -> Vec<Diff> {
    units
        .into_iter()
        .filter(|d| !d.units.is_empty())
        .map(|d| Diff::new(d.operation, d.units.into_iter().collect::<String>()))
        .collect()
}
