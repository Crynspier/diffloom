// Reference behavioral oracle for Google Diff Match Patch (JS / UTF-16 semantics).
// Used by compat/reference/generate_fixtures.mjs to produce reproducible golden vectors.

export const DIFF_DELETE = -1;
export const DIFF_INSERT = 1;
export const DIFF_EQUAL = 0;

export class ReferenceDmp {
  constructor() {
    this.Diff_EditCost = 4;
    this.Match_Threshold = 0.5;
    this.Match_Distance = 1000;
    this.Match_MaxBits = 32;
    this.Patch_DeleteThreshold = 0.5;
    this.Patch_Margin = 4;
  }

  diff_commonPrefix(a, b) {
    const n = Math.min(a.length, b.length);
    let i = 0;
    while (i < n && a.charCodeAt(i) === b.charCodeAt(i)) i++;
    return i;
  }

  diff_commonSuffix(a, b) {
    const n = Math.min(a.length, b.length);
    let i = 0;
    while (i < n && a.charCodeAt(a.length - 1 - i) === b.charCodeAt(b.length - 1 - i)) i++;
    return i;
  }

  match_bitapScore(e, x, loc, patternLen) {
    const accuracy = e / patternLen;
    const proximity = Math.abs(loc - x);
    if (!this.Match_Distance) return proximity ? 1.0 : accuracy;
    return accuracy + proximity / this.Match_Distance;
  }

  match_alphabet(pattern) {
    const s = {};
    for (let i = 0; i < pattern.length; i++) s[pattern.charAt(i)] = 0;
    for (let i = 0; i < pattern.length; i++) {
      s[pattern.charAt(i)] |= 1 << (pattern.length - i - 1);
    }
    return s;
  }

  match_main(text, pattern, loc) {
    loc = Math.max(0, Math.min(loc, text.length));
    if (text === pattern) return 0;
    if (!text.length) return -1;
    if (text.substring(loc, loc + pattern.length) === pattern) return loc;
    if (pattern.length === 0) return loc;
    if (pattern.length > this.Match_MaxBits) return -1;

    const s = this.match_alphabet(pattern);
    let score_threshold = this.Match_Threshold;
    let best_loc = text.indexOf(pattern, loc);
    if (best_loc !== -1) {
      score_threshold = Math.min(this.match_bitapScore(0, best_loc, loc, pattern.length), score_threshold);
      const back = text.lastIndexOf(pattern, loc + pattern.length);
      if (back !== -1) {
        score_threshold = Math.min(this.match_bitapScore(0, back, loc, pattern.length), score_threshold);
      }
    }

    const matchmask = 1 << (pattern.length - 1);
    best_loc = -1;
    let bin_max = pattern.length + text.length;
    let last_rd = [];
    for (let d = 0; d < pattern.length; d++) {
      let bin_min = 0;
      let bin_mid = bin_max;
      while (bin_min < bin_mid) {
        if (this.match_bitapScore(d, loc + bin_mid, loc, pattern.length) <= score_threshold) {
          bin_min = bin_mid;
        } else {
          bin_max = bin_mid;
        }
        bin_mid = Math.floor((bin_max - bin_min) / 2 + bin_min);
      }
      bin_max = bin_mid;
      let start = Math.max(1, loc - bin_mid + 1);
      const finish = Math.min(loc + bin_mid, text.length) + pattern.length;
      const rd = new Array(finish + 2).fill(0);
      rd[finish + 1] = (1 << d) - 1;
      for (let j = finish; j >= start; j--) {
        const charMatch = j <= text.length ? (s[text.charAt(j - 1)] || 0) : 0;
        if (d === 0) {
          rd[j] = ((rd[j + 1] << 1) | 1) & charMatch;
        } else {
          rd[j] =
            (((rd[j + 1] << 1) | 1) & charMatch) |
            (((last_rd[j + 1] | last_rd[j]) << 1) | 1) |
            last_rd[j + 1];
        }
        if (rd[j] & matchmask) {
          const score = this.match_bitapScore(d, j - 1, loc, pattern.length);
          if (score <= score_threshold) {
            score_threshold = score;
            best_loc = j - 1;
            if (best_loc > loc) {
              start = Math.max(1, 2 * loc - best_loc);
            } else {
              break;
            }
          }
        }
      }
      if (this.match_bitapScore(d + 1, loc, loc, pattern.length) > score_threshold) break;
      last_rd = rd;
    }
    return best_loc;
  }

  encodePatchText(text) {
    return encodeURI(text).replace(/%20/g, " ");
  }
}
