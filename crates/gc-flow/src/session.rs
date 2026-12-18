use crate::{DebugCommand, ExecutionEngine, ExecutionRun, Flow, Revision, RunPhase};

/// One host-driven run, bound to a document and a host input revision.
/// Bump the input revision whenever a draft or other execution input changes.
/// Replacing or dropping the session stops any live work.
///
/// The host owns scheduling. Inspect [`ExecutionRun::phase`] through [`Self::current`]
/// after starting, advancing or sending a command. Poll [`Self::advance`] without
/// blocking while [`RunPhase::Computing`]. On entry to [`RunPhase::Transferring`],
/// start the host's presentation interval and advance once when it expires. This
/// is also the default pacing for engines that only implement [`ExecutionRun::active`]
/// to indicate progress. Paused and finished runs need no scheduled frames.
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

    /// Send a command to the matching live run, including a paused run.
    ///
    /// Pass the host's current revisions. A mismatch stops and discards the stale
    /// run before any command can reach it. Returns `false` if there is no live
    /// run or the engine rejects the command. Acceptance need not change the
    /// phase immediately: a pause can take effect after the current work drains.
    pub fn control(
        &mut self,
        revision: Revision,
        input_revision: u64,
        command: DebugCommand,
    ) -> bool {
        self.reconcile(revision, input_revision);
        self.active()
            .is_some_and(|started| started.run.control(command))
    }

    /// Reconcile first, then poll computation or complete a host-paced transfer.
    /// A paused run remains live for [`Self::control`] and [`Self::stop`], but
    /// neither it nor a finished run receives an advance.
    pub fn advance(&mut self, revision: Revision, input_revision: u64) {
        self.reconcile(revision, input_revision);
        if let Some(started) = &mut self.started
            && matches!(
                started.run.phase(),
                RunPhase::Computing | RunPhase::Transferring
            )
        {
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
