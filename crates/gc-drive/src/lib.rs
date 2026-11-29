//! The driver: an agent reads what a GPUI window offers and operates it by meaning.
//!
//! The window's accessibility tree (AccessKit, built by GPUI from every element with an id and a
//! role) is read as a [`gc_contract::SnapshotData`], and a [`gc_contract::Step`] is delivered to
//! the node its target names. The design is `docs/DESIGN.md` §19; the wire shapes are
//! `gc-contract`'s.
//!
//! The driver knows no showcase, no transport and no frame loop. Whoever owns the window (the
//! *host*) runs the same loop everywhere:
//!
//! 1. [`Driver::attach`], then draw a frame;
//! 2. for each step: [`Driver::perform`] with phase 0, draw until the window is quiet, and while
//!    the answer is [`Next::Again`] call it again with the next phase; for [`Next::Wait`] let
//!    that time pass and draw; on [`Next::Done`] keep [`Driver::outcome`];
//! 3. [`Driver::snapshot`], then [`Driver::detach`].
//!
//! Off screen "draw until quiet" is the headless session's settle; in a running application it
//! is the window's next frame, which [`Bridge`] waits for.
//!
//! It needs GPUI's in-process accessibility client (`Window::set_a11y_in_process_client`,
//! `Window::a11y_tree_update`, `Window::dispatch_a11y_action`), which this repository adds to
//! `gpui-pre` (`vendor/gpui-pre.patch`). An application that links this crate patches
//! `gpui-pre` with the same revision of this repository.

mod answer;
mod bridge;
mod driver;
mod input;
mod policy;
mod tree;

pub use answer::{DriveAnswer, answer_line};
pub use bridge::Bridge;
pub use driver::{Driver, Next};
pub use policy::{AllowAll, Decision, Policy, ReadOnly};

/// The wire types a [`Policy`] is written against, and the toolkit this crate drives:
/// re-exported so an application and a transport name one crate.
pub use gc_contract;
pub use gpui_kit;
