use crate::budget::Budget;
use crate::sequence::{scalar_index_to_utf16, utf16_index_to_scalar, Unit};
use crate::types::{CancelToken, MatchOptions, MatchRequest, SequenceModel};
use std::collections::HashMap;

/// Approximate substring search using Google DMP's Bitap algorithm (for patterns
/// up to `options.max_bits`, capped at 64) with a bounded Levenshtein window
/// fallback for longer patterns.
///
/// Honors `options.profile` (`DmpJavaScript`/`DmpJava` return UTF-16 code-unit
/// indices; other profiles return Unicode scalar indices), `options.policy`,
/// `options.max_bits`, `options.threshold`, `options.distance`, and `max_work`.
pub fn match_main(
    text: &str,
    pattern: &str,
    location: usize,
    options: MatchOptions,
) -> Option<usize> {
    match_main_with_cancel(text, pattern, location, options, None)
}

pub fn match_main_with_cancel(
    text: &str,
    pattern: &str,
    location: usize,
    options: MatchOptions,
    cancel: Option<CancelToken>,
) -> Option<usize> {
    if options.profile.sequence_model() == SequenceModel::Utf16 {
        let t: Vec<u16> = text.encode_utf16().collect();
        let p: Vec<u16> = pattern.encode_utf16().collect();
        return match_units(&t, &p, location, options, cancel);
    }
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    match_units(&t, &p, location, options, cancel)
}

/// Raw UTF-16 code-unit approximate substring match for JS/Java DMP compatibility.
pub fn match_utf16(
    text: &[u16],
    pattern: &[u16],
    location: usize,
    options: MatchOptions,
    cancel: Option<CancelToken>,
) -> Option<usize> {
    match_units(text, pattern, location, options, cancel)
}

impl MatchRequest<'_> {
    pub fn execute(&self) -> Option<usize> {
        match_main_with_cancel(
            self.text,
            self.pattern,
            self.location,
            self.options,
            self.cancel.clone(),
        )
    }
}

/// Google DMP Bitap approximate substring search with DMP-exact scoring
/// (`accuracy + proximity / distance`). Supports patterns up to
/// `options.max_bits.clamp(1, 64)` units.
pub fn bitap_match(
    text: &str,
    pattern: &str,
    location: usize,
    options: MatchOptions,
) -> Option<usize> {
    bitap_match_with_cancel(text, pattern, location, options, None)
}

pub fn bitap_match_with_cancel(
    text: &str,
    pattern: &str,
    location: usize,
    options: MatchOptions,
    cancel: Option<CancelToken>,
) -> Option<usize> {
    if options.profile.sequence_model() == SequenceModel::Utf16 {
        let t: Vec<u16> = text.encode_utf16().collect();
        let p: Vec<u16> = pattern.encode_utf16().collect();
        let (max_work, max_input) = options.effective_limits();
        let mut budget = Budget::new(max_work, 0, cancel);
        return bitap_units(&t, &p, location, options, max_input, &mut budget);
    }
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (max_work, max_input) = options.effective_limits();
    let mut budget = Budget::new(max_work, 0, cancel);
    bitap_units(&t, &p, location, options, max_input, &mut budget)
}

/// Helper: convert a profile-space match index into a scalar index in `text`.
#[allow(dead_code)]
pub(crate) fn match_index_to_scalar(text: &str, index: usize, model: SequenceModel) -> usize {
    match model {
        SequenceModel::Utf16 => utf16_index_to_scalar(text, index),
        SequenceModel::Scalar | SequenceModel::Bytes => index,
    }
}

/// Helper: convert a scalar index into profile space for `text`.
#[allow(dead_code)]
pub(crate) fn scalar_to_match_index(text: &str, index: usize, model: SequenceModel) -> usize {
    match model {
        SequenceModel::Utf16 => scalar_index_to_utf16(text, index),
        SequenceModel::Scalar | SequenceModel::Bytes => index,
    }
}

pub(crate) fn match_units<T: Unit>(
    text: &[T],
    pattern: &[T],
    location: usize,
    options: MatchOptions,
    cancel: Option<CancelToken>,
) -> Option<usize> {
    let (max_work, max_input) = options.effective_limits();
    if text.len() > max_input || pattern.len() > max_input {
        return None;
    }
    let loc = location.min(text.len());
    if text == pattern {
        return Some(0);
    }
    if text.is_empty() {
        return None;
    }
    if pattern.is_empty() {
        return Some(loc);
    }
    if loc + pattern.len() <= text.len() && &text[loc..loc + pattern.len()] == pattern {
        return Some(loc);
    }

    let mut budget = Budget::new(max_work, 0, cancel);
    let max_bits = options.max_bits.clamp(1, 64);
    if pattern.len() <= max_bits {
        bitap_units(text, pattern, loc, options, max_input, &mut budget)
    } else {
        levenshtein_units(text, pattern, loc, options, &mut budget)
    }
}

fn bitap_score(e: usize, x: usize, loc: usize, pattern_len: usize, distance: usize) -> f64 {
    let accuracy = e as f64 / pattern_len as f64;
    let proximity = loc.abs_diff(x) as f64;
    if distance == 0 {
        if proximity == 0.0 {
            accuracy
        } else {
            1.0
        }
    } else {
        accuracy + (proximity / distance as f64)
    }
}

fn find_exact_near<T: Eq>(text: &[T], pattern: &[T], loc: usize) -> Option<usize> {
    if pattern.is_empty() {
        return Some(loc.min(text.len()));
    }
    if pattern.len() > text.len() {
        return None;
    }
    let loc = loc.min(text.len());
    let forward = if loc + pattern.len() <= text.len() {
        text[loc..]
            .windows(pattern.len())
            .position(|w| w == pattern)
            .map(|p| p + loc)
    } else {
        None
    };
    let backward_end = (loc + pattern.len()).min(text.len());
    let backward = if backward_end >= pattern.len() {
        text[..backward_end]
            .windows(pattern.len())
            .rposition(|w| w == pattern)
    } else {
        None
    };
    match (forward, backward) {
        (Some(f), Some(b)) => {
            if f.abs_diff(loc) <= b.abs_diff(loc) {
                Some(f)
            } else {
                Some(b)
            }
        }
        (Some(f), None) => Some(f),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn bitap_units<T: Unit>(
    text: &[T],
    pattern: &[T],
    location: usize,
    options: MatchOptions,
    max_input: usize,
    budget: &mut Budget,
) -> Option<usize> {
    if text.len() > max_input || pattern.len() > max_input {
        return None;
    }
    let loc = location.min(text.len());
    if pattern.is_empty() {
        return Some(loc);
    }
    if text.is_empty() {
        return None;
    }
    let max_bits = options.max_bits.clamp(1, 64);
    if pattern.len() > max_bits {
        return None;
    }
    if !budget.step(1) {
        return None;
    }

    // Build DMP character alphabet bitmask: MSB = pattern[0], LSB = pattern[m-1].
    let m = pattern.len();
    let mut s: HashMap<T, u64> = HashMap::with_capacity(m);
    for (i, &ch) in pattern.iter().enumerate() {
        *s.entry(ch).or_insert(0) |= 1u64 << (m - i - 1);
    }

    let mut score_threshold = options.threshold.clamp(0.0, 1.0);
    let mut best_loc: Option<usize> = None;

    // Tighten score threshold with any exact occurrence near `loc`.
    if let Some(exact) = find_exact_near(text, pattern, loc) {
        let exact_score = bitap_score(0, exact, loc, m, options.distance);
        if exact_score <= score_threshold {
            score_threshold = exact_score;
            best_loc = Some(exact);
            if exact == loc {
                return Some(loc);
            }
        }
    }

    let matchmask: u64 = 1u64 << (m - 1);
    let mut bin_max = m + text.len();
    let mut last_rd: Vec<u64> = Vec::new();

    for d in 0..m {
        if !budget.step(1) {
            return None;
        }
        // Binary search to determine max distance from `loc` worth scanning at error level `d`.
        let mut bin_min = 0usize;
        let mut bin_mid = bin_max;
        while bin_min < bin_mid {
            if bitap_score(d, loc.saturating_add(bin_mid), loc, m, options.distance)
                <= score_threshold
            {
                bin_min = bin_mid;
            } else {
                bin_max = bin_mid;
            }
            bin_mid = (bin_max - bin_min) / 2 + bin_min;
        }
        bin_max = bin_mid;

        let mut start = (loc + 1).saturating_sub(bin_mid).max(1);
        let finish = loc.saturating_add(bin_mid).min(text.len()) + m;
        let rd_len = finish + 2;
        if !budget.step((finish.saturating_sub(start) + 1) as u64) {
            return None;
        }

        let mut rd = vec![0u64; rd_len];
        rd[finish + 1] = 1u64.checked_shl(d as u32).map_or(u64::MAX, |v| v - 1);

        let mut j = finish;
        while j >= start {
            let char_match = if j >= 1 && j <= text.len() {
                s.get(&text[j - 1]).copied().unwrap_or(0)
            } else {
                0
            };

            if d == 0 {
                rd[j] = ((rd[j + 1] << 1) | 1) & char_match;
            } else {
                let prev_j1 = last_rd.get(j + 1).copied().unwrap_or(0);
                let prev_j = last_rd.get(j).copied().unwrap_or(0);
                rd[j] = (((rd[j + 1] << 1) | 1) & char_match)
                    | (((prev_j1 | prev_j) << 1) | 1)
                    | prev_j1;
            }

            if (rd[j] & matchmask) != 0 {
                let candidate = j - 1;
                let score = bitap_score(d, candidate, loc, m, options.distance);
                if score <= score_threshold {
                    score_threshold = score;
                    best_loc = Some(candidate);
                    if candidate > loc {
                        // Past `loc` on the right; narrow left bound symmetrically.
                        start = (2 * loc + 1).saturating_sub(candidate).max(1);
                    } else {
                        // Passed `loc` moving left; further left only increases distance.
                        break;
                    }
                }
            }
            if j == start {
                break;
            }
            j -= 1;
        }

        // No point searching higher error counts if even a zero-distance match exceeds threshold.
        if bitap_score(d + 1, loc, loc, m, options.distance) > score_threshold {
            break;
        }
        last_rd = rd;
    }

    best_loc
}

fn levenshtein_units<T: Unit>(
    text: &[T],
    pattern: &[T],
    loc: usize,
    options: MatchOptions,
    budget: &mut Budget,
) -> Option<usize> {
    if pattern.len() > text.len() {
        return None;
    }
    if let Some(exact) = find_exact_near(text, pattern, loc) {
        let score = bitap_score(0, exact, loc, pattern.len(), options.distance);
        if score <= options.threshold {
            return Some(exact);
        }
    }

    let start = loc.saturating_sub(options.distance);
    let max_start = text.len().saturating_sub(pattern.len());
    let end = loc.saturating_add(options.distance).min(max_start);
    let mut best: Option<(usize, f64)> = None;

    for candidate in start..=end {
        let dist = levenshtein(&text[candidate..candidate + pattern.len()], pattern, budget)?;
        let score = bitap_score(dist, candidate, loc, pattern.len(), options.distance);
        if score <= options.threshold {
            let better = match best {
                None => true,
                Some((bp, bs)) => {
                    score < bs || (score == bs && candidate.abs_diff(loc) < bp.abs_diff(loc))
                }
            };
            if better {
                best = Some((candidate, score));
            }
        }
    }
    best.map(|(pos, _)| pos)
}

fn levenshtein<T: Eq>(a: &[T], b: &[T], budget: &mut Budget) -> Option<usize> {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];

    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        if !budget.step(b.len() as u64 + 1) {
            return None;
        }
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    Some(prev[b.len()])
}
