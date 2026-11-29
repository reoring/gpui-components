//! The driver of one window. Contract of slice D1 (`docs/DESIGN.md` §19.5, §19.7); the bodies
//! are that slice's.

use std::rc::Rc;
use std::time::Duration;

use gc_contract::{GpcError, Scope, SnapshotData, Step, StepOutcome, SurfaceInfo};
use gpui_kit::{App, Window};

use crate::Policy;

/// What the host does after [`Driver::perform`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Draw until the window is quiet, then call `perform` again with the same step and the
    /// next phase: a step a hand makes in several moves (`click`, `drag`) needs a frame between
    /// them.
    Again,
    /// Let this much time pass, draw until the window is quiet, then go on to the next step.
    Wait(Duration),
    /// Draw until the window is quiet; the step is done. `node` is the `ref` of the node the
    /// step addressed, for [`Driver::outcome`].
    Done { node: Option<String> },
}

/// Reads one window and delivers steps to it. It draws nothing and waits for nothing.
pub struct Driver {
    policy: Rc<dyn Policy>,
}

impl Driver {
    /// Marks an in-process accessibility client on the window, so its next frame builds the
    /// tree. The host draws a frame before the first [`Self::snapshot`] or [`Self::perform`].
    ///
    /// `ERR_DRIVE_UNAVAILABLE` when accessibility is disabled for the application or the
    /// target has no tree (wasm).
    pub fn attach(window: &mut Window, policy: Rc<dyn Policy>) -> Result<Self, GpcError> {
        let _ = (window, &policy);
        unimplemented!("slice D1")
    }

    /// The window's last drawn frame, as `scope` asks for it. `ERR_ACTION_DENIED` when the
    /// policy refuses the read; `ERR_DRIVE_UNAVAILABLE` when no frame was drawn since
    /// [`Self::attach`]; the errors of target resolution for `scope.within`.
    pub fn snapshot(
        &self,
        surface: &SurfaceInfo,
        scope: &Scope,
        window: &Window,
    ) -> Result<SnapshotData, GpcError> {
        let _ = (surface, scope, window, &self.policy);
        unimplemented!("slice D1")
    }

    /// Resolves the step's target in the last drawn frame, asks the policy (at phase 0), and
    /// delivers the step's `phase`-th move. An `expect` step is checked here and delivers
    /// nothing. Errors do not name the step's index; the host prefixes it.
    pub fn perform(
        &mut self,
        step: &Step,
        phase: u32,
        surface: &SurfaceInfo,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Next, GpcError> {
        let _ = (step, phase, surface, window, cx);
        unimplemented!("slice D1")
    }

    /// What the step at `index` did: `node` (from [`Next::Done`]) read from the last drawn
    /// frame, without its children; absent when the step had no target or the node is gone.
    pub fn outcome(
        &self,
        index: usize,
        step: &Step,
        node: Option<&str>,
        window: &Window,
    ) -> StepOutcome {
        let _ = (index, step, node, window);
        unimplemented!("slice D1")
    }

    /// Removes the in-process client: the window stops building the tree unless assistive
    /// technology is attached.
    pub fn detach(self, window: &mut Window) {
        let _ = window;
        unimplemented!("slice D1")
    }
}
