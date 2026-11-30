use crate::types::{CancelToken, WorkLimitReason};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub(crate) struct Budget {
    remaining: u64,
    unlimited: bool,
    deadline: Option<Instant>,
    cancel: Option<CancelToken>,
    reason: Option<WorkLimitReason>,
    checks: u64,
}

impl Budget {
    pub(crate) fn new(limit: u64, deadline_ms: u64, cancel: Option<CancelToken>) -> Self {
        let deadline = if deadline_ms == 0 {
            None
        } else {
            Instant::now().checked_add(Duration::from_millis(deadline_ms))
        };
        Self {
            remaining: limit,
            unlimited: limit == u64::MAX,
            deadline,
            cancel,
            reason: None,
            checks: 0,
        }
    }

    pub(crate) fn step(&mut self, amount: u64) -> bool {
        if self.reason.is_some() {
            return false;
        }
        self.checks = self.checks.wrapping_add(1);
        if let Some(token) = &self.cancel {
            if token.cancelled() {
                self.reason = Some(WorkLimitReason::Cancelled);
                return false;
            }
        }
        // Check clock every 64 steps (or on larger chunks) to avoid syscall overhead.
        if let Some(deadline) = self.deadline {
            if (amount >= 64 || (self.checks & 63) == 0) && Instant::now() >= deadline {
                self.reason = Some(WorkLimitReason::Deadline);
                return false;
            }
        }
        if !self.unlimited {
            if self.remaining < amount {
                self.reason = Some(WorkLimitReason::WorkBudget);
                return false;
            }
            self.remaining -= amount;
        }
        true
    }

    pub(crate) fn exhausted(&self) -> bool {
        self.reason.is_some()
    }

    pub(crate) fn reason(&self) -> Option<WorkLimitReason> {
        self.reason
    }
}
