use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(crate) const DEFAULT_MAX_WORK: u64 = 4_000_000;
pub(crate) const DEFAULT_MAX_DIFFS: usize = 100_000;
pub(crate) const DEFAULT_MAX_INPUT_UNITS: usize = 1_000_000;
pub(crate) const STRICT_MAX_WORK: u64 = 250_000;
pub(crate) const STRICT_MAX_DIFFS: usize = 10_000;
pub(crate) const STRICT_MAX_INPUT_UNITS: usize = 65_536;
pub(crate) const DEFAULT_MATCH_DISTANCE: usize = 1_000;
pub(crate) const DEFAULT_MATCH_THRESHOLD: f64 = 0.5;
pub(crate) const DEFAULT_MAX_BITS: usize = 32;
pub(crate) const PATCH_CONTEXT: usize = 4;
pub(crate) const PATCH_MERGE_DISTANCE: usize = 8;

/// Explicit resource-exhaustion policy for consumers.
///
/// - [`ResourcePolicy::Strict`] clamps budgets to tight caps suitable for
///   attacker-controlled inputs.
/// - [`ResourcePolicy::Bounded`] (default) enforces the configured limits.
/// - [`ResourcePolicy::Unlimited`] disables work/diff/input caps (deadlines and
///   cancellation tokens are still honored).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ResourcePolicy {
    Unlimited,
    #[default]
    Bounded,
    Strict,
}

/// Cooperative cancellation token for long-running operations.
/// Cancellation is synchronous and lightweight; no async runtime is used.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cancellable {
    pub cancel: Option<CancelToken>,
}

impl Cancellable {
    pub fn cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(CancelToken::cancelled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Delete,
    Insert,
    Equal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diff {
    pub operation: Operation,
    pub text: String,
}

impl Diff {
    pub fn new(operation: Operation, text: impl Into<String>) -> Self {
        Self {
            operation,
            text: text.into(),
        }
    }

    pub fn delete(text: impl Into<String>) -> Self {
        Self::new(Operation::Delete, text)
    }

    pub fn insert(text: impl Into<String>) -> Self {
        Self::new(Operation::Insert, text)
    }

    pub fn equal(text: impl Into<String>) -> Self {
        Self::new(Operation::Equal, text)
    }
}

/// UTF-16 code-unit diff chunk used for exact JavaScript/Java DMP parity,
/// including unpaired surrogate code units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utf16Diff {
    pub operation: Operation,
    pub units: Vec<u16>,
}

impl Utf16Diff {
    pub fn new(operation: Operation, units: Vec<u16>) -> Self {
        Self { operation, units }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkLimitReason {
    WorkBudget,
    DiffLimit,
    InputLimit,
    Deadline,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffRun {
    pub diffs: Vec<Diff>,
    pub limited: Option<WorkLimitReason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMode {
    Native,
    DmpCompatible,
    Exact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupMode {
    None,
    Merge,
    Semantic,
    SemanticLossless,
    Efficiency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceModel {
    Scalar,
    Utf16,
    Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatProfile {
    CanonicalDiffloom,
    DmpPython,
    DmpJavaScript,
    DmpJava,
    DmpCpp,
}

impl CompatProfile {
    pub fn sequence_model(self) -> SequenceModel {
        match self {
            Self::CanonicalDiffloom | Self::DmpPython | Self::DmpCpp => SequenceModel::Scalar,
            Self::DmpJavaScript | Self::DmpJava => SequenceModel::Utf16,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::CanonicalDiffloom => "canonical-diffloom",
            Self::DmpPython => "dmp-python",
            Self::DmpJavaScript => "dmp-javascript",
            Self::DmpJava => "dmp-java",
            Self::DmpCpp => "dmp-cpp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivergenceKind {
    Equivalent,
    NormalizationDifference,
    DocumentedNativeImprovement,
    CompatibilityBug,
    HistoricalBug,
    UndefinedBehavior,
}

impl DivergenceKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Equivalent => "equivalent",
            Self::NormalizationDifference => "normalization-difference",
            Self::DocumentedNativeImprovement => "documented-native-improvement",
            Self::CompatibilityBug => "compatibility-bug",
            Self::HistoricalBug => "historical-bug",
            Self::UndefinedBehavior => "undefined-behavior",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffOptions {
    pub max_work: u64,
    pub max_diffs: usize,
    pub max_input_units: usize,
    pub semantic_cleanup: bool,
    pub mode: DiffMode,
    pub cleanup: CleanupMode,
    pub deadline_ms: u64,
    pub use_half_match: bool,
    pub use_line_mode: bool,
    pub profile: CompatProfile,
    pub policy: ResourcePolicy,
    pub edit_cost: u32,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            max_work: DEFAULT_MAX_WORK,
            max_diffs: DEFAULT_MAX_DIFFS,
            max_input_units: DEFAULT_MAX_INPUT_UNITS,
            semantic_cleanup: true,
            mode: DiffMode::Native,
            cleanup: CleanupMode::Semantic,
            deadline_ms: 0,
            use_half_match: true,
            use_line_mode: true,
            profile: CompatProfile::CanonicalDiffloom,
            policy: ResourcePolicy::Bounded,
            edit_cost: 4,
        }
    }
}

impl DiffOptions {
    /// Returns effective `(max_work, max_diffs, max_input_units)` honoring [`ResourcePolicy`].
    pub fn effective_limits(&self) -> (u64, usize, usize) {
        match self.policy {
            ResourcePolicy::Unlimited => (u64::MAX, usize::MAX, usize::MAX),
            ResourcePolicy::Bounded => (self.max_work, self.max_diffs, self.max_input_units),
            ResourcePolicy::Strict => (
                self.max_work.min(STRICT_MAX_WORK),
                self.max_diffs.min(STRICT_MAX_DIFFS),
                self.max_input_units.min(STRICT_MAX_INPUT_UNITS),
            ),
        }
    }

    /// Returns whether half-match and line-mode heuristics are enabled for this mode.
    pub fn effective_heuristics(&self) -> (bool, bool) {
        match self.mode {
            DiffMode::Exact => (false, false),
            DiffMode::Native | DiffMode::DmpCompatible => (self.use_half_match, self.use_line_mode),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchOptions {
    pub threshold: f64,
    pub distance: usize,
    pub max_work: u64,
    pub max_input_units: usize,
    pub max_bits: usize,
    pub policy: ResourcePolicy,
    pub profile: CompatProfile,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_MATCH_THRESHOLD,
            distance: DEFAULT_MATCH_DISTANCE,
            max_work: DEFAULT_MAX_WORK,
            max_input_units: DEFAULT_MAX_INPUT_UNITS,
            max_bits: DEFAULT_MAX_BITS,
            policy: ResourcePolicy::Bounded,
            profile: CompatProfile::CanonicalDiffloom,
        }
    }
}

impl MatchOptions {
    pub fn effective_limits(&self) -> (u64, usize) {
        match self.policy {
            ResourcePolicy::Unlimited => (u64::MAX, usize::MAX),
            ResourcePolicy::Bounded => (self.max_work, self.max_input_units),
            ResourcePolicy::Strict => (
                self.max_work.min(STRICT_MAX_WORK),
                self.max_input_units.min(STRICT_MAX_INPUT_UNITS),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchOptions {
    pub context: usize,
    pub merge_distance: usize,
    pub delete_threshold: f64,
    pub margin: usize,
    pub max_bits: usize,
}

impl Default for PatchOptions {
    fn default() -> Self {
        Self {
            context: PATCH_CONTEXT,
            merge_distance: PATCH_MERGE_DISTANCE,
            delete_threshold: 0.5,
            margin: PATCH_CONTEXT,
            max_bits: DEFAULT_MAX_BITS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchParseOptions {
    pub max_input_bytes: usize,
    pub max_patches: usize,
    pub max_line_bytes: usize,
}

impl Default for PatchParseOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: 16 * 1024 * 1024,
            max_patches: 10_000,
            max_line_bytes: 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
    pub diffs: Vec<Diff>,
}

impl Patch {
    pub fn new(
        old_start: usize,
        old_len: usize,
        new_start: usize,
        new_len: usize,
        diffs: Vec<Diff>,
    ) -> Self {
        Self {
            old_start,
            old_len,
            new_start,
            new_len,
            diffs,
        }
    }

    pub fn start_old(&self) -> usize {
        self.old_start
    }

    pub fn length_old(&self) -> usize {
        self.old_len
    }

    pub fn start_new(&self) -> usize {
        self.new_start
    }

    pub fn length_new(&self) -> usize {
        self.new_len
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyResult {
    pub text: String,
    pub applied: Vec<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct DiffRequest<'a> {
    pub old: &'a str,
    pub new: &'a str,
    pub options: DiffOptions,
    pub cancel: Option<CancelToken>,
}

#[derive(Clone, Debug, Default)]
pub struct MatchRequest<'a> {
    pub text: &'a str,
    pub pattern: &'a str,
    pub location: usize,
    pub options: MatchOptions,
    pub cancel: Option<CancelToken>,
}

#[derive(Clone, Debug, Default)]
pub struct PatchApplyRequest<'a> {
    pub patches: Vec<Patch>,
    pub text: &'a str,
    pub options: MatchOptions,
    pub patch_options: PatchOptions,
    pub cancel: Option<CancelToken>,
}
