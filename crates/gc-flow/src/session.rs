use crate::{ExecutionEngine, ExecutionRun, Flow, Revision};

/// One host-driven run, bound to a document and a host input revision.
/// Bump the input revision whenever a draft or other execution input changes.
/// Replacing or dropping the session stops any live work.
#[derive(Default)]
pub struct RunSession {
    started: Option<StartedRun>,
}

struct StartedRun {
    base: (Revision, u64),
    run: Box<dyn ExecutionRun>,
}

impl RunSession {
    /// Stop and discard the previous run before asking the engine for a new snapshot.
    pub fn start<N, E, I: ?Sized>(
        &mut self,
        engine: &dyn ExecutionEngine<N, E, I>,
        flow: &Flow<N, E>,
        input: &I,
        input_revision: u64,
    ) {
        self.discard();
        self.started = Some(StartedRun {
            base: (flow.revision(), input_revision),
            run: engine.start(flow, input),
        });
    }

    /// Project only a matching run, even before the host calls [`Self::reconcile`].
    pub fn current(&self, revision: Revision, input_revision: u64) -> Option<&dyn ExecutionRun> {
        let started = self.started.as_ref()?;
        (started.base == (revision, input_revision)).then_some(started.run.as_ref())
    }

    /// Stop and discard stale work, including any terminal log.
    pub fn reconcile(&mut self, revision: Revision, input_revision: u64) {
        if self.current(revision, input_revision).is_none() {
            self.discard();
        }
    }

    /// Reconcile first, then advance a live run by one logical step.
    pub fn advance(&mut self, revision: Revision, input_revision: u64) {
        self.reconcile(revision, input_revision);
        if let Some(started) = self.active() {
            started.run.advance();
        }
    }

    /// Cancel live work but retain the terminal projection and log.
    pub fn stop(&mut self) {
        if let Some(started) = self.active() {
            started.run.stop();
        }
    }

    fn active(&mut self) -> Option<&mut StartedRun> {
        self.started.as_mut().filter(|started| started.run.active())
    }

    fn discard(&mut self) {
        self.stop();
        self.started = None;
    }
}

impl Drop for RunSession {
    fn drop(&mut self) {
        self.stop();
    }
}
