//! Worker boundary. Jobs own only values, never editor or window state.
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use super::catalog::{DraftValue, Operation};
use super::condition::decide;
use super::plugins;
use gc_flow::PluginValue;
use gpui_kit::{App, BackgroundExecutor, FallibleTask};

pub(super) const PARALLELISM: usize = 4;

#[derive(Clone)]
pub(super) struct Job {
    pub operation: Operation,
    pub draft: Option<DraftValue>,
    pub input: Option<PluginValue>,
    pub branch: Arc<String>,
    pub signalled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Permanent(&'static str),
    Transient(&'static str),
}

/// Successful value plus the selected output key (zero for single outputs and sinks).
pub(super) type Outcome = Result<(PluginValue, u32), Failure>;

pub(super) fn evaluate(job: Job) -> Outcome {
    use Failure::{Permanent, Transient};
    use PluginValue::{Number, Text};

    let value = match (job.operation, job.draft, job.input) {
        (Operation::Branch, Some(DraftValue::Text(predicate)), _) => {
            let yes = decide(&predicate, &job.branch).map_err(Permanent)?;
            return Ok((Text(job.branch), u32::from(!yes)));
        }
        (Operation::Signal, _, _) if job.signalled => Text(job.branch),
        (Operation::Signal, _, _) => return Err(Transient("waiting for signal")),
        (Operation::Text, Some(DraftValue::Choice { choice }), _) => Text(Arc::new(choice)),
        (Operation::Number, Some(DraftValue::Number { number, enabled }), _) => {
            Number(if enabled { number.into() } else { 0. })
        }
        (Operation::Branch | Operation::Text | Operation::Number, _, _) => {
            return Err(Permanent("missing value"));
        }
        (_, _, None) => return Err(Permanent("missing input")),
        (Operation::Plugin(kind), draft, Some(input)) => {
            let Some(DraftValue::Plugin {
                plugin,
                version,
                config,
            }) = draft
            else {
                return Err(Permanent("missing plug-in configuration"));
            };
            let (definition, _) = plugins::registry()
                .get(kind)
                .ok_or(Permanent("unknown plug-in"))?;
            if plugin != kind || version != definition.version {
                return Err(Permanent("incompatible plug-in configuration"));
            }
            definition.run(&config, input).map_err(Permanent)?
        }
        (Operation::Length, _, Some(Text(text))) => Number(text.chars().count() as f64),
        (Operation::Log, _, Some(value @ Text(_)))
        | (Operation::Meter, _, Some(value @ Number(_)))
        | (Operation::Relay, _, Some(value)) => value,
        _ => return Err(Permanent("wrong input type")),
    };
    Ok((value, 0))
}

/// A run-local dispatch queue. The scheduler assigns one unique slot per in-flight job.
pub(super) trait Dispatch {
    fn submit(&mut self, slot: usize, job: Job);
    fn try_recv(&mut self) -> Option<(usize, Outcome)>;
    fn cancel(&mut self);
}

/// Each task owns its own completion slot. Dropping the queue cancels outstanding
/// work and discards unread results without sharing a channel with the next run.
pub(super) struct Workers {
    executor: BackgroundExecutor,
    tasks: [Option<(usize, FallibleTask<Outcome>)>; PARALLELISM],
}

impl Workers {
    pub(super) fn new(cx: &App) -> Self {
        Self::with_executor(cx.background_executor().clone())
    }

    fn with_executor(executor: BackgroundExecutor) -> Self {
        Self {
            executor,
            tasks: [const { None }; PARALLELISM],
        }
    }
}

impl Dispatch for Workers {
    fn submit(&mut self, slot: usize, job: Job) {
        let entry = self
            .tasks
            .iter_mut()
            .find(|entry| entry.is_none())
            .expect("scheduler exceeded worker parallelism");
        let task = self.executor.spawn(async move { evaluate(job) });
        *entry = Some((slot, task.fallible()));
    }

    fn try_recv(&mut self) -> Option<(usize, Outcome)> {
        // The host polls each compute frame. Never wait for an earlier slot to finish.
        let mut cx = Context::from_waker(Waker::noop());
        self.tasks.iter_mut().find_map(|entry| {
            let (slot, task) = entry.as_mut()?;
            let Poll::Ready(result) = Pin::new(task).poll(&mut cx) else {
                return None;
            };
            // A runnable discarded by the executor must still settle its batch.
            let outcome = result.unwrap_or(Err(Failure::Permanent("worker cancelled")));
            let slot = *slot;
            *entry = None;
            Some((slot, outcome))
        })
    }

    fn cancel(&mut self) {
        self.tasks = [const { None }; PARALLELISM];
    }
}

#[cfg(test)]
mod tests {
    use super::{Dispatch, DraftValue, Failure, Job, Operation, PARALLELISM, Workers, evaluate};
    use gc_flow::PluginValue;
    use gpui_kit::{BackgroundExecutor, PlatformDispatcher, Priority, RunnableVariant};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    fn job(operation: Operation) -> Job {
        Job {
            operation,
            draft: None,
            input: None,
            branch: Arc::new("release/日本語".into()),
            signalled: false,
        }
    }

    #[test]
    fn only_an_unsignalled_source_is_retryable() {
        use Failure::{Permanent, Transient};

        let mut signal = job(Operation::Signal);
        assert_eq!(
            evaluate(signal.clone()),
            Err(Transient("waiting for signal"))
        );
        signal.signalled = true;
        let expected = PluginValue::Text(Arc::clone(&signal.branch));
        assert_eq!(evaluate(signal), Ok((expected, 0)));

        let mut branch = job(Operation::Branch);
        assert_eq!(evaluate(branch.clone()), Err(Permanent("missing value")));
        branch.draft = Some(DraftValue::Text("branch = main".into()));
        assert_eq!(evaluate(branch), Err(Permanent("Invalid condition")));

        let mut log = job(Operation::Log);
        assert_eq!(evaluate(log.clone()), Err(Permanent("missing input")));
        log.input = Some(PluginValue::Number(7.));
        assert_eq!(evaluate(log), Err(Permanent("wrong input type")));
    }

    // Use GPUI's real spawn and task cancellation, controlling only when each
    // scheduled background runnable is allowed to execute.
    struct Controlled(mpsc::Sender<RunnableVariant>);

    impl PlatformDispatcher for Controlled {
        fn is_main_thread(&self) -> bool {
            true
        }

        fn dispatch(&self, runnable: RunnableVariant, _: Priority) {
            self.0.send(runnable).unwrap();
        }

        fn dispatch_on_main_thread(&self, _: RunnableVariant, _: Priority) {
            panic!("workers must not dispatch on the UI thread");
        }

        fn dispatch_after(&self, _: Duration, _: RunnableVariant) {
            panic!("evaluation must not schedule timers");
        }

        fn spawn_realtime(&self, _: Box<dyn FnOnce() + Send>) {
            panic!("evaluation must use the background pool");
        }
    }

    fn controlled() -> (Workers, mpsc::Receiver<RunnableVariant>) {
        let (tx, rx) = mpsc::channel();
        let executor = BackgroundExecutor::new(Arc::new(Controlled(tx)));
        (Workers::with_executor(executor), rx)
    }

    #[test]
    fn a_full_batch_is_in_flight_before_any_result_and_can_finish_in_reverse() {
        let (mut workers, ready) = controlled();
        for slot in 0..PARALLELISM {
            let mut length = job(Operation::Length);
            length.input = Some(PluginValue::Text(Arc::new("界".repeat(slot + 1))));
            workers.submit(slot, length);
        }
        let tasks: [_; PARALLELISM] = std::array::from_fn(|_| ready.try_recv().unwrap());
        assert_eq!(workers.try_recv(), None);
        for (slot, task) in tasks.into_iter().enumerate().rev() {
            task.run();
            let value = PluginValue::Number((slot + 1) as f64);
            assert_eq!(workers.try_recv(), Some((slot, Ok((value, 0)))));
            assert_eq!(workers.try_recv(), None);
        }
    }

    #[test]
    fn dropping_a_runnable_settles_its_slot_once_without_retry() {
        let (mut workers, ready) = controlled();
        workers.submit(7, job(Operation::Signal));
        assert_eq!(workers.try_recv(), None);
        drop(ready.try_recv().unwrap());
        assert_eq!(
            workers.try_recv(),
            Some((7, Err(Failure::Permanent("worker cancelled"))))
        );
        assert_eq!(workers.try_recv(), None);
    }

    #[test]
    fn cancellation_discards_unread_and_late_results_even_when_slots_are_reused() {
        let (mut workers, ready) = controlled();
        workers.submit(0, job(Operation::Signal));
        workers.submit(1, job(Operation::Log));
        let late = ready.try_recv().unwrap();
        ready.try_recv().unwrap().run();
        workers.cancel();

        let mut next = Workers::with_executor(workers.executor.clone());
        let mut signal = job(Operation::Signal);
        signal.signalled = true;
        let expected = PluginValue::Text(Arc::clone(&signal.branch));
        next.submit(0, signal);
        late.run();
        assert_eq!(workers.try_recv(), None);
        assert_eq!(next.try_recv(), None);
        ready.try_recv().unwrap().run();
        assert_eq!(next.try_recv(), Some((0, Ok((expected, 0)))));
        assert_eq!(next.try_recv(), None);
    }
}
