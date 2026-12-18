//! Worker boundary. Jobs own only values, never editor or window state.
use std::sync::Arc;

use super::catalog::{DraftValue, Operation};

pub(super) const PARALLELISM: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Text(Arc<String>),
    Number(f64),
}

#[derive(Clone)]
pub(super) struct Job {
    pub operation: Operation,
    pub draft: Option<DraftValue>,
    pub input: Option<Value>,
    pub branch: Arc<String>,
    pub signalled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Permanent(&'static str),
    Transient(&'static str),
}

/// Successful value plus the selected output key (zero for single outputs and sinks).
pub(super) type Outcome = Result<(Value, u32), Failure>;

/// A run-local dispatch queue. The scheduler assigns one unique slot per in-flight job.
pub(super) trait Dispatch {
    fn submit(&mut self, slot: usize, job: Job);
    fn try_recv(&mut self) -> Option<(usize, Outcome)>;
    fn cancel(&mut self);
}
