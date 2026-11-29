//! The driver of one window. The host owns frames and time; this driver owns only delivery.

use std::rc::Rc;
use std::time::Duration;

#[cfg(not(target_family = "wasm"))]
use gc_contract::StepValue;
use gc_contract::{
    ErrorCode, GpcError, Node, Scope, SnapshotData, Step, StepClass, StepOutcome, Suggestion,
    SurfaceInfo,
};
#[cfg(not(target_family = "wasm"))]
use gpui_kit::accesskit::{ActionData, ActionRequest, TreeId};
use gpui_kit::{App, Window};

use crate::{
    Decision, Policy,
    input::Input,
    tree::{self, Frame},
};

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
    input: Option<Input>,
}

impl Driver {
    /// Marks an in-process accessibility client on the window, so its next frame builds the
    /// tree. The host draws a frame before the first [`Self::snapshot`] or [`Self::perform`].
    ///
    /// `ERR_DRIVE_UNAVAILABLE` when accessibility is disabled for the application or the
    /// target has no tree (wasm).
    pub fn attach(window: &mut Window, policy: Rc<dyn Policy>) -> Result<Self, GpcError> {
        if cfg!(target_family = "wasm") || !window.is_a11y_enabled() {
            return Err(unavailable());
        }
        window.set_a11y_in_process_client(true);
        Ok(Self {
            policy,
            input: None,
        })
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
        allowed(self.policy.read(surface))?;
        frame(window)?.snapshot(surface, scope)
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
        if window.a11y_tree_update().is_none() {
            return Err(unavailable());
        }
        if phase != 0 {
            return self.advance_input(phase, window, cx);
        }
        self.input = None;
        let frame = frame(window)?;
        let target = match step {
            Step::Press { target }
            | Step::Focus { target }
            | Step::SetValue { target, .. }
            | Step::Increment { target }
            | Step::Decrement { target }
            | Step::Expand { target }
            | Step::Collapse { target }
            | Step::ScrollIntoView { target }
            | Step::Click { target, .. }
            | Step::Hover { target }
            | Step::Scroll { target, .. }
            | Step::Expect { target, .. } => Some(target),
            Step::Drag { from, .. } => Some(from),
            Step::Key { .. } | Step::Type { .. } | Step::Wait { .. } => None,
        };
        let id = match target.map(|target| frame.resolve(target)).transpose() {
            Err(error)
                if error.code == ErrorCode::TargetNotFound
                    && matches!(step, Step::Expect { expected, .. } if expected.absent.is_some()) =>
            {
                None
            }
            result => result?,
        };
        let node = id.map(|id| frame.node(id));
        // Resolve both ends before permission or delivery; an ambiguous destination cannot
        // leave the pointer pressed at the source.
        let destination = match step {
            Step::Drag { to, .. } => Some(frame.node(frame.resolve(to)?)),
            _ => None,
        };
        allowed(self.policy.step(surface, step, node.as_ref()))?;
        if let Some(action) = step.action() {
            let node = node.as_ref().expect("semantic steps have a target");
            if node.disabled || !node.actions.contains(&action) {
                return Err(unsupported(step, node));
            }
            #[cfg(not(target_family = "wasm"))]
            {
                let data = match step {
                    Step::SetValue {
                        value: StepValue::Text(value),
                        ..
                    } => Some(ActionData::Value(value.clone().into())),
                    Step::SetValue {
                        value: StepValue::Number(value),
                        ..
                    } => Some(ActionData::NumericValue(*value)),
                    _ => None,
                };
                window.dispatch_a11y_action(
                    ActionRequest {
                        action: tree::action(action),
                        target_tree: TreeId::ROOT,
                        target_node: id.expect("semantic steps have a target"),
                        data,
                    },
                    cx,
                );
                return Ok(Next::Done {
                    node: Some(node.node_ref.clone()),
                });
            }
            #[cfg(target_family = "wasm")]
            return Err(unavailable());
        }
        match step {
            Step::Wait { ms } => Ok(Next::Wait(Duration::from_millis(*ms))),
            Step::Expect { expected, .. } => {
                tree::check_expected(expected, node.as_ref())?;
                Ok(Next::Done {
                    node: node.map(|node| node.node_ref),
                })
            }
            _ if step.class() == StepClass::Input => {
                self.input = Some(Input::new(
                    step,
                    node.as_ref(),
                    destination.as_ref(),
                    window,
                    cx,
                )?);
                self.advance_input(0, window, cx)
            }
            _ => unreachable!("semantic and control steps were handled above"),
        }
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
        let node = node.and_then(|reference| {
            let frame = frame(window).ok()?;
            let id = frame
                .resolve(&gc_contract::Target::node_ref(reference))
                .ok()?;
            Some(frame.node(id))
        });
        StepOutcome {
            index,
            kind: step.name().into(),
            node,
        }
    }

    /// Removes the in-process client: the window stops building the tree unless assistive
    /// technology is attached.
    pub fn detach(self, window: &mut Window) {
        window.set_a11y_in_process_client(false);
    }

    fn advance_input(
        &mut self,
        phase: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Next, GpcError> {
        let input = self.input.as_mut().ok_or_else(|| {
            GpcError::new(
                ErrorCode::InvalidArgument,
                "No input step is awaiting another phase",
            )
        })?;
        let next = input.advance(phase, window, cx)?;
        if !matches!(next, Next::Again) {
            self.input = None;
        }
        Ok(next)
    }
}

fn unavailable() -> GpcError {
    GpcError::new(
        ErrorCode::DriveUnavailable,
        "The window has no accessibility tree; enable accessibility and draw a frame after attaching",
    )
}

fn frame(window: &Window) -> Result<Frame<'_>, GpcError> {
    Frame::new(
        window.a11y_tree_update().ok_or_else(unavailable)?,
        window.scale_factor(),
    )
}

fn allowed(decision: Decision) -> Result<(), GpcError> {
    match decision {
        Decision::Allow => Ok(()),
        Decision::Deny(reason) => Err(GpcError::new(ErrorCode::ActionDenied, reason)),
    }
}

fn unsupported(step: &Step, node: &Node) -> GpcError {
    let reason = if node.disabled {
        "is disabled"
    } else {
        "does not offer this action"
    };
    GpcError::new(
        ErrorCode::ActionUnsupported,
        format!("{}: {} {reason}", step.name(), node.node_ref),
    )
    .with_suggestions(
        node.actions
            .iter()
            .map(|action| Suggestion {
                name: action.as_str().into(),
                reason: format!("{} offers {}", node.node_ref, action.as_str()),
            })
            .collect(),
    )
}
