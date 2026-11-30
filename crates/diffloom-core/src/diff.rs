use crate::budget::Budget;
use crate::cleanup::{
    apply_cleanup, cleanup_merge, cleanup_merge_units, common_prefix_len, common_suffix_len,
    find_subslice,
};
use crate::sequence::{utf16_diffs_to_utf8, Unit, UnitDiff};
use crate::types::{
    CancelToken, Diff, DiffOptions, DiffRequest, DiffRun, Operation, SequenceModel, Utf16Diff,
    WorkLimitReason,
};
use std::collections::HashMap;

const MAX_RECURSION_DEPTH: usize = 64;
const LINE_MODE_MIN_LEN: usize = 100;

#[derive(Clone, Debug)]
pub struct DiffEngine {
    options: DiffOptions,
}

impl Default for DiffEngine {
    fn default() -> Self {
        Self::new(DiffOptions::default())
    }
}

impl DiffEngine {
    pub fn new(options: DiffOptions) -> Self {
        Self { options }
    }

    pub fn options(&self) -> DiffOptions {
        self.options
    }

    pub fn diff(&self, old: &str, new: &str) -> Vec<Diff> {
        self.diff_with_cancel(old, new, None).diffs
    }

    pub fn diff_with_status(&self, old: &str, new: &str) -> DiffRun {
        self.diff_with_cancel(old, new, None)
    }

    pub fn diff_with_cancel(&self, old: &str, new: &str, cancel: Option<CancelToken>) -> DiffRun {
        let (max_work, max_diffs, max_input_units) = self.options.effective_limits();
        let (use_half_match, use_line_mode) = self.options.effective_heuristics();

        if self.options.profile.sequence_model() == SequenceModel::Utf16 {
            let old_u16: Vec<u16> = old.encode_utf16().collect();
            let new_u16: Vec<u16> = new.encode_utf16().collect();
            if old_u16.len() > max_input_units || new_u16.len() > max_input_units {
                return coarse_limit(old, new, WorkLimitReason::InputLimit);
            }
            if old_u16 == new_u16 {
                return DiffRun {
                    diffs: vec_or_empty_equal(old),
                    limited: None,
                };
            }
            let mut budget = Budget::new(max_work, self.options.deadline_ms, cancel);
            let mut raw = diff_units(
                &old_u16,
                &new_u16,
                use_half_match,
                use_line_mode,
                &mut budget,
                0,
            );
            cleanup_merge_units(&mut raw);
            let utf16_diffs: Vec<Utf16Diff> = raw
                .into_iter()
                .map(|d| Utf16Diff::new(d.operation, d.units))
                .collect();
            let mut body = utf16_diffs_to_utf8(utf16_diffs);
            cleanup_merge(&mut body);
            apply_cleanup(&mut body, self.options);
            return finalize_run(old, new, body, max_diffs, budget.reason());
        }

        let old_units: Vec<char> = old.chars().collect();
        let new_units: Vec<char> = new.chars().collect();

        if old_units.len() > max_input_units || new_units.len() > max_input_units {
            return coarse_limit(old, new, WorkLimitReason::InputLimit);
        }

        if old_units == new_units {
            return DiffRun {
                diffs: vec_or_empty_equal(old),
                limited: None,
            };
        }

        let mut budget = Budget::new(max_work, self.options.deadline_ms, cancel);
        let mut raw = diff_units(
            &old_units,
            &new_units,
            use_half_match,
            use_line_mode,
            &mut budget,
            0,
        );
        cleanup_merge_units(&mut raw);
        let mut body: Vec<Diff> = raw
            .into_iter()
            .filter(|d| !d.units.is_empty())
            .map(|d| Diff::new(d.operation, d.units.into_iter().collect::<String>()))
            .collect();

        apply_cleanup(&mut body, self.options);
        finalize_run(old, new, body, max_diffs, budget.reason())
    }
}

impl DiffRequest<'_> {
    pub fn execute(&self) -> DiffRun {
        DiffEngine::new(self.options).diff_with_cancel(self.old, self.new, self.cancel.clone())
    }
}

/// Computes raw UTF-16 code-unit diffs without snapping unpaired surrogates,
/// matching JavaScript/Java Diff Match Patch code-unit indexing exactly.
pub fn diff_utf16(
    old: &[u16],
    new: &[u16],
    options: DiffOptions,
    cancel: Option<CancelToken>,
) -> (Vec<Utf16Diff>, Option<WorkLimitReason>) {
    let (max_work, max_diffs, max_input_units) = options.effective_limits();
    let (use_half_match, use_line_mode) = options.effective_heuristics();

    if old.len() > max_input_units || new.len() > max_input_units {
        return (
            vec![
                Utf16Diff::new(Operation::Delete, old.to_vec()),
                Utf16Diff::new(Operation::Insert, new.to_vec()),
            ],
            Some(WorkLimitReason::InputLimit),
        );
    }
    if old == new {
        let diffs = if old.is_empty() {
            Vec::new()
        } else {
            vec![Utf16Diff::new(Operation::Equal, old.to_vec())]
        };
        return (diffs, None);
    }
    let mut budget = Budget::new(max_work, options.deadline_ms, cancel);
    let mut raw = diff_units(old, new, use_half_match, use_line_mode, &mut budget, 0);
    cleanup_merge_units(&mut raw);
    if raw.len() > max_diffs {
        return (
            vec![
                Utf16Diff::new(Operation::Delete, old.to_vec()),
                Utf16Diff::new(Operation::Insert, new.to_vec()),
            ],
            Some(WorkLimitReason::DiffLimit),
        );
    }
    let diffs = raw
        .into_iter()
        .filter(|d| !d.units.is_empty())
        .map(|d| Utf16Diff::new(d.operation, d.units))
        .collect();
    (diffs, budget.reason())
}

fn coarse_limit(old: &str, new: &str, reason: WorkLimitReason) -> DiffRun {
    let mut diffs = Vec::new();
    if !old.is_empty() {
        diffs.push(Diff::new(Operation::Delete, old));
    }
    if !new.is_empty() {
        diffs.push(Diff::new(Operation::Insert, new));
    }
    DiffRun {
        diffs,
        limited: Some(reason),
    }
}

fn finalize_run(
    old: &str,
    new: &str,
    body: Vec<Diff>,
    max_diffs: usize,
    limited: Option<WorkLimitReason>,
) -> DiffRun {
    if body.len() > max_diffs {
        return coarse_limit(old, new, WorkLimitReason::DiffLimit);
    }
    DiffRun {
        diffs: body,
        limited,
    }
}

fn vec_or_empty_equal(s: &str) -> Vec<Diff> {
    if s.is_empty() {
        Vec::new()
    } else {
        vec![Diff::new(Operation::Equal, s)]
    }
}

fn coarse_units<T: Unit>(a: &[T], b: &[T]) -> Vec<UnitDiff<T>> {
    let mut out = Vec::new();
    if !a.is_empty() {
        out.push(UnitDiff::new(Operation::Delete, a.to_vec()));
    }
    if !b.is_empty() {
        out.push(UnitDiff::new(Operation::Insert, b.to_vec()));
    }
    out
}

pub(crate) fn diff_units<T: Unit>(
    a: &[T],
    b: &[T],
    use_half_match: bool,
    use_line_mode: bool,
    budget: &mut Budget,
    depth: usize,
) -> Vec<UnitDiff<T>> {
    if a == b {
        return if a.is_empty() {
            Vec::new()
        } else {
            vec![UnitDiff::new(Operation::Equal, a.to_vec())]
        };
    }

    let prefix = common_prefix_len(a, b);
    let a_rest = &a[prefix..];
    let b_rest = &b[prefix..];
    let suffix = common_suffix_len(a_rest, b_rest);
    let a_mid = &a_rest[..a_rest.len() - suffix];
    let b_mid = &b_rest[..b_rest.len() - suffix];

    let mut body = diff_compute(a_mid, b_mid, use_half_match, use_line_mode, budget, depth);

    if prefix > 0 {
        body.insert(0, UnitDiff::new(Operation::Equal, a[..prefix].to_vec()));
    }
    if suffix > 0 {
        body.push(UnitDiff::new(
            Operation::Equal,
            a[a.len() - suffix..].to_vec(),
        ));
    }
    body
}

fn diff_compute<T: Unit>(
    a: &[T],
    b: &[T],
    use_half_match: bool,
    use_line_mode: bool,
    budget: &mut Budget,
    depth: usize,
) -> Vec<UnitDiff<T>> {
    if a.is_empty() {
        return if b.is_empty() {
            Vec::new()
        } else {
            vec![UnitDiff::new(Operation::Insert, b.to_vec())]
        };
    }
    if b.is_empty() {
        return vec![UnitDiff::new(Operation::Delete, a.to_vec())];
    }
    if !budget.step(1) || depth >= MAX_RECURSION_DEPTH {
        return coarse_units(a, b);
    }

    // Containment shortcut (DMP): check if shorter text is inside longer text.
    let (long, short, a_is_long) = if a.len() >= b.len() {
        (a, b, true)
    } else {
        (b, a, false)
    };
    if let Some(pos) = find_subslice(long, short) {
        let op = if a_is_long {
            Operation::Delete
        } else {
            Operation::Insert
        };
        let mut out = Vec::with_capacity(3);
        if pos > 0 {
            out.push(UnitDiff::new(op, long[..pos].to_vec()));
        }
        out.push(UnitDiff::new(Operation::Equal, short.to_vec()));
        if pos + short.len() < long.len() {
            out.push(UnitDiff::new(op, long[pos + short.len()..].to_vec()));
        }
        return out;
    }

    // Single-unit shortcut: since containment failed, the single unit does not appear.
    if short.len() == 1 {
        return coarse_units(a, b);
    }

    // Half-match optimization (DMP).
    if use_half_match {
        if let Some(hm) = half_match(a, b, budget) {
            let mut out = diff_units(
                &a[..hm.a_prefix_len],
                &b[..hm.b_prefix_len],
                use_half_match,
                use_line_mode,
                budget,
                depth + 1,
            );
            out.push(UnitDiff::new(Operation::Equal, hm.common));
            out.extend(diff_units(
                &a[hm.a_suffix_start..],
                &b[hm.b_suffix_start..],
                use_half_match,
                use_line_mode,
                budget,
                depth + 1,
            ));
            return out;
        }
    }

    // Line-mode optimization (linear-space Myers on u32 line IDs).
    if use_line_mode && a.len() > LINE_MODE_MIN_LEN && b.len() > LINE_MODE_MIN_LEN {
        if let Some(diffs) = line_mode_diff(a, b, use_half_match, budget, depth + 1) {
            return diffs;
        }
    }

    diff_bisect(a, b, use_half_match, use_line_mode, budget, depth + 1)
        .unwrap_or_else(|| coarse_units(a, b))
}

struct HalfMatch<T> {
    a_prefix_len: usize,
    a_suffix_start: usize,
    b_prefix_len: usize,
    b_suffix_start: usize,
    common: Vec<T>,
}

fn half_match<T: Unit>(a: &[T], b: &[T], budget: &mut Budget) -> Option<HalfMatch<T>> {
    let (long, short, swapped) = if a.len() >= b.len() {
        (a, b, false)
    } else {
        (b, a, true)
    };
    if long.len() < 4 || short.len() * 2 < long.len() {
        return None;
    }

    let hm1 = half_match_i(long, short, long.len().div_ceil(4), budget);
    let hm2 = half_match_i(long, short, long.len().div_ceil(2), budget);
    let best = match (hm1, hm2) {
        (None, None) => return None,
        (Some(h), None) | (None, Some(h)) => h,
        (Some(h1), Some(h2)) => {
            if h1.common.len() >= h2.common.len() {
                h1
            } else {
                h2
            }
        }
    };

    if swapped {
        Some(HalfMatch {
            a_prefix_len: best.b_prefix_len,
            a_suffix_start: best.b_suffix_start,
            b_prefix_len: best.a_prefix_len,
            b_suffix_start: best.a_suffix_start,
            common: best.common,
        })
    } else {
        Some(best)
    }
}

fn half_match_i<T: Unit>(
    long: &[T],
    short: &[T],
    i: usize,
    budget: &mut Budget,
) -> Option<HalfMatch<T>> {
    let seed_len = long.len() / 4;
    if seed_len == 0 || i + seed_len > long.len() {
        return None;
    }
    let seed = &long[i..i + seed_len];
    let mut best_common: Vec<T> = Vec::new();
    let mut best_long_pre = 0usize;
    let mut best_long_suf = 0usize;
    let mut best_short_pre = 0usize;
    let mut best_short_suf = 0usize;

    let mut search_from = 0usize;
    while search_from + seed_len <= short.len() {
        let Some(rel) = find_subslice(&short[search_from..], seed) else {
            let _ = budget.step((short.len().saturating_sub(search_from)) as u64 + 1);
            break;
        };
        let j = search_from + rel;
        let prefix_len = common_prefix_len(&long[i..], &short[j..]);
        let suffix_len = common_suffix_len(&long[..i], &short[..j]);
        if !budget.step((rel + seed_len + prefix_len + suffix_len) as u64 + 1) {
            return None;
        }
        if best_common.len() < suffix_len + prefix_len {
            let mut common = short[j - suffix_len..j].to_vec();
            common.extend_from_slice(&short[j..j + prefix_len]);
            best_common = common;
            best_long_pre = i - suffix_len;
            best_long_suf = i + prefix_len;
            best_short_pre = j - suffix_len;
            best_short_suf = j + prefix_len;
            if best_common.len() >= short.len().saturating_sub(1) {
                break;
            }
        }
        search_from = j + 1;
    }

    if best_common.len() * 2 >= long.len() {
        Some(HalfMatch {
            a_prefix_len: best_long_pre,
            a_suffix_start: best_long_suf,
            b_prefix_len: best_short_pre,
            b_suffix_start: best_short_suf,
            common: best_common,
        })
    } else {
        None
    }
}

fn encode_lines<'a, T: Unit>(
    lines: &[&'a [T]],
    line_to_id: &mut HashMap<&'a [T], u32>,
    id_to_line: &mut Vec<&'a [T]>,
    budget: &mut Budget,
) -> Option<Vec<u32>> {
    let mut ids = Vec::with_capacity(lines.len());
    for &line in lines {
        if !budget.step(1) {
            return None;
        }
        if let Some(&id) = line_to_id.get(line) {
            ids.push(id);
        } else {
            let id = u32::try_from(id_to_line.len()).ok()?;
            line_to_id.insert(line, id);
            id_to_line.push(line);
            ids.push(id);
        }
    }
    Some(ids)
}

fn split_lines<T: Unit>(slice: &[T]) -> Vec<&[T]> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (idx, &u) in slice.iter().enumerate() {
        if u.is_newline() {
            lines.push(&slice[start..=idx]);
            start = idx + 1;
        }
    }
    if start < slice.len() {
        lines.push(&slice[start..]);
    }
    lines
}

fn line_mode_diff<T: Unit>(
    a: &[T],
    b: &[T],
    use_half_match: bool,
    budget: &mut Budget,
    depth: usize,
) -> Option<Vec<UnitDiff<T>>> {
    let a_lines = split_lines(a);
    let b_lines = split_lines(b);
    if a_lines.len() < 2 || b_lines.len() < 2 {
        return None;
    }

    let mut line_to_id: HashMap<&[T], u32> = HashMap::new();
    let mut id_to_line: Vec<&[T]> = Vec::new();

    let a_ids = encode_lines(&a_lines, &mut line_to_id, &mut id_to_line, budget)?;
    let b_ids = encode_lines(&b_lines, &mut line_to_id, &mut id_to_line, budget)?;

    // Run linear-space Myers bisect on the compact u32 line ID sequences.
    let mut line_diffs = diff_units(&a_ids, &b_ids, false, false, budget, depth + 1);
    cleanup_merge_units(&mut line_diffs);

    // Hydrate back to unit slices and refine non-equal spans at unit granularity.
    let mut hydrated: Vec<UnitDiff<T>> = Vec::with_capacity(line_diffs.len());
    for d in line_diffs {
        let mut units = Vec::new();
        for id in d.units {
            units.extend_from_slice(id_to_line[id as usize]);
        }
        hydrated.push(UnitDiff::new(d.operation, units));
    }

    let mut refined: Vec<UnitDiff<T>> = Vec::with_capacity(hydrated.len());
    let mut i = 0usize;
    while i < hydrated.len() {
        if hydrated[i].operation == Operation::Equal {
            refined.push(std::mem::replace(
                &mut hydrated[i],
                UnitDiff::new(Operation::Equal, Vec::new()),
            ));
            i += 1;
            continue;
        }
        let mut del = Vec::new();
        let mut ins = Vec::new();
        while i < hydrated.len() && hydrated[i].operation != Operation::Equal {
            match hydrated[i].operation {
                Operation::Delete => del.extend_from_slice(&hydrated[i].units),
                Operation::Insert => ins.extend_from_slice(&hydrated[i].units),
                Operation::Equal => {}
            }
            i += 1;
        }
        if del == ins {
            if !del.is_empty() {
                refined.push(UnitDiff::new(Operation::Equal, del));
            }
        } else if budget.exhausted() {
            refined.extend(coarse_units(&del, &ins));
        } else {
            refined.extend(diff_units(
                &del,
                &ins,
                use_half_match,
                false,
                budget,
                depth + 1,
            ));
        }
    }

    Some(refined)
}

/// Linear-space Myers divide-and-conquer middle-snake search (`O(N + M)` memory).
fn diff_bisect<T: Unit>(
    a: &[T],
    b: &[T],
    use_half_match: bool,
    use_line_mode: bool,
    budget: &mut Budget,
    depth: usize,
) -> Option<Vec<UnitDiff<T>>> {
    let n = a.len() as isize;
    let m = b.len() as isize;
    let max_d = (n + m + 1) / 2;
    let v_offset = max_d + 1;
    let v_length = (2 * max_d + 3) as usize;

    // Charge linear memory allocation against budget to prevent DoS spikes.
    if !budget.step(v_length as u64) {
        return None;
    }

    let mut v1 = vec![-1isize; v_length];
    let mut v2 = vec![-1isize; v_length];
    v1[(v_offset + 1) as usize] = 0;
    v2[(v_offset + 1) as usize] = 0;

    let delta = n - m;
    let front = (delta % 2) != 0;
    let mut k1start = 0isize;
    let mut k1end = 0isize;
    let mut k2start = 0isize;
    let mut k2end = 0isize;

    for d in 0..max_d {
        if !budget.step(1) {
            return None;
        }

        // Forward path.
        let mut k1 = -d + k1start;
        while k1 <= d - k1end {
            if !budget.step(1) {
                return None;
            }
            let k1_offset = (v_offset + k1) as usize;
            let mut x1 = if k1 == -d || (k1 != d && v1[k1_offset - 1] < v1[k1_offset + 1]) {
                v1[k1_offset + 1]
            } else {
                v1[k1_offset - 1] + 1
            };
            let mut y1 = x1 - k1;
            while x1 < n && y1 < m && a[x1 as usize] == b[y1 as usize] {
                x1 += 1;
                y1 += 1;
            }
            v1[k1_offset] = x1;
            if x1 > n {
                k1end += 2;
            } else if y1 > m {
                k1start += 2;
            } else if front {
                let k2_offset = v_offset + delta - k1;
                if k2_offset >= 0 && (k2_offset as usize) < v_length && v2[k2_offset as usize] != -1
                {
                    let x2 = n - v2[k2_offset as usize];
                    if x1 >= x2 {
                        return diff_bisect_split(
                            a,
                            b,
                            x1 as usize,
                            y1 as usize,
                            use_half_match,
                            use_line_mode,
                            budget,
                            depth,
                        );
                    }
                }
            }
            k1 += 2;
        }

        // Reverse path.
        let mut k2 = -d + k2start;
        while k2 <= d - k2end {
            if !budget.step(1) {
                return None;
            }
            let k2_offset = (v_offset + k2) as usize;
            let mut x2 = if k2 == -d || (k2 != d && v2[k2_offset - 1] < v2[k2_offset + 1]) {
                v2[k2_offset + 1]
            } else {
                v2[k2_offset - 1] + 1
            };
            let mut y2 = x2 - k2;
            while x2 < n && y2 < m && a[(n - x2 - 1) as usize] == b[(m - y2 - 1) as usize] {
                x2 += 1;
                y2 += 1;
            }
            v2[k2_offset] = x2;
            if x2 > n {
                k2end += 2;
            } else if y2 > m {
                k2start += 2;
            } else if !front {
                let k1_offset = v_offset + delta - k2;
                if k1_offset >= 0 && (k1_offset as usize) < v_length && v1[k1_offset as usize] != -1
                {
                    let x1 = v1[k1_offset as usize];
                    let y1 = v_offset + x1 - k1_offset;
                    let x2_fwd = n - x2;
                    if x1 >= x2_fwd && (0..=n).contains(&x1) && (0..=m).contains(&y1) {
                        return diff_bisect_split(
                            a,
                            b,
                            x1 as usize,
                            y1 as usize,
                            use_half_match,
                            use_line_mode,
                            budget,
                            depth,
                        );
                    }
                }
            }
            k2 += 2;
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn diff_bisect_split<T: Unit>(
    a: &[T],
    b: &[T],
    x: usize,
    y: usize,
    use_half_match: bool,
    use_line_mode: bool,
    budget: &mut Budget,
    depth: usize,
) -> Option<Vec<UnitDiff<T>>> {
    if x > a.len() || y > b.len() || (x == 0 && y == 0) || (x == a.len() && y == b.len()) {
        return None;
    }
    let mut left = diff_units(
        &a[..x],
        &b[..y],
        use_half_match,
        use_line_mode,
        budget,
        depth + 1,
    );
    let right = diff_units(
        &a[x..],
        &b[y..],
        use_half_match,
        use_line_mode,
        budget,
        depth + 1,
    );
    left.extend(right);
    Some(left)
}
