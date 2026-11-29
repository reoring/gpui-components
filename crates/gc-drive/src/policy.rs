//! Who may read a surface and what may be done to it: the host's decision, asked every time.

use gc_contract::{Node, Step, StepClass, SurfaceInfo};

/// A policy's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Refused; the reason reaches the caller as the message of `ERR_ACTION_DENIED`.
    Deny(String),
}

/// Says whether a surface may be read and whether a step may run on it. The driver asks before
/// every snapshot and before every step, with the node the step's target resolved to.
///
/// Reading, semantic steps and input steps are separate grants ([`Step::class`]): an
/// application may let an agent look without letting it act, and act by meaning without
/// letting it send keys and pointer events.
pub trait Policy {
    fn read(&self, surface: &SurfaceInfo) -> Decision;

    /// `node` is `None` for a step without a target (`key`, `type`, `wait`).
    fn step(&self, surface: &SurfaceInfo, step: &Step, node: Option<&Node>) -> Decision;
}

/// Everything is allowed: showcases, and test instances of an application.
#[derive(Debug, Clone, Copy, Default)]
pub struct AllowAll;

impl Policy for AllowAll {
    fn read(&self, _: &SurfaceInfo) -> Decision {
        Decision::Allow
    }

    fn step(&self, _: &SurfaceInfo, _: &Step, _: Option<&Node>) -> Decision {
        Decision::Allow
    }
}

/// The surface may be read and nothing reaches the application: `wait` and `expect` run, every
/// other step is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadOnly;

impl Policy for ReadOnly {
    fn read(&self, _: &SurfaceInfo) -> Decision {
        Decision::Allow
    }

    fn step(&self, _: &SurfaceInfo, step: &Step, _: Option<&Node>) -> Decision {
        match step.class() {
            StepClass::Control => Decision::Allow,
            StepClass::Semantic | StepClass::Input => Decision::Deny(format!(
                "this surface is read-only; `{}` was not delivered",
                step.name()
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use gc_contract::{Expected, Step, SurfaceInfo, SurfaceKind, Target};

    use super::{AllowAll, Decision, Policy, ReadOnly};

    fn surface() -> SurfaceInfo {
        SurfaceInfo {
            kind: SurfaceKind::Application,
            id: "w1".into(),
            title: "Notes".into(),
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn read_only_lets_an_agent_look_wait_and_check_but_delivers_nothing() {
        let surface = surface();
        let press = Step::Press {
            target: Target::id("save"),
        };
        let key = Step::Key {
            keys: "enter".into(),
        };
        let expect = Step::Expect {
            target: Target::id("save"),
            expected: Expected::default(),
        };
        assert_eq!(ReadOnly.read(&surface), Decision::Allow);
        assert_eq!(ReadOnly.step(&surface, &expect, None), Decision::Allow);
        assert_eq!(
            ReadOnly.step(&surface, &Step::Wait { ms: 5 }, None),
            Decision::Allow
        );
        for step in [&press, &key] {
            assert!(matches!(
                ReadOnly.step(&surface, step, None),
                Decision::Deny(reason) if reason.contains(step.name())
            ));
            assert_eq!(AllowAll.step(&surface, step, None), Decision::Allow);
        }
    }
}
