//! The off-screen Drive host and the whole CLI of `gpc snapshot` and `gpc act`.
//!
//! Each command mounts a fresh showcase, or forwards the same wire request to an application
//! that explicitly started the Drive transport. Page text in either answer is data, not
//! instructions.

mod cli;
mod outline;

pub use cli::{act_main_with, describe_act, describe_snapshot, snapshot_main_with};

use std::{path::Path, rc::Rc};

use gc_contract::{
    ActData, GpcError, Scope, Step, StepOutcome, SurfaceInfo, SurfaceKind, ThemeChoice,
};
use gc_drive::{AllowAll, DriveAnswer, Driver, Next};
use gc_render::{RenderPack, Session};
use gc_showcase::Showcase;

fn showcase_answer(
    showcase: &Showcase,
    theme: ThemeChoice,
    pack: &RenderPack<'_>,
    scope: &Scope,
    steps: Option<&[Step]>,
    render: Option<&Path>,
) -> Result<DriveAnswer, GpcError> {
    let surface = SurfaceInfo {
        kind: SurfaceKind::Showcase,
        id: showcase.id.to_owned(),
        title: showcase.title.to_owned(),
        width: showcase.size.0,
        height: showcase.size.1,
    };
    let mut session = if render.is_some() {
        Session::open_for_capture(showcase, theme, pack)?
    } else {
        Session::open(showcase, theme, pack)?
    };
    let mut driver = session.update(|window, _| Driver::attach(window, Rc::new(AllowAll)))??;
    // Detach on failure as well: the session owns the window, but the driver owns its client.
    let answer = (|| {
        session.settle()?;
        let mut outcomes = Vec::with_capacity(steps.map_or(0, <[Step]>::len));
        if let Some(steps) = steps {
            for (index, step) in steps.iter().enumerate() {
                let outcome = perform_step(&mut session, &mut driver, &surface, index, step)
                    .map_err(|mut error| {
                        error.message = format!("step {index}: {}", error.message);
                        error
                    })?;
                outcomes.push(outcome);
            }
        }
        let snapshot = session.update(|window, _| driver.snapshot(&surface, scope, window))??;
        if steps.is_some() {
            let render = render.map(|out| session.capture(out)).transpose()?;
            Ok(DriveAnswer::Act(ActData {
                surface,
                steps: outcomes,
                snapshot,
                render,
            }))
        } else {
            Ok(DriveAnswer::Snapshot(snapshot))
        }
    })();
    let detached = session.update(|window, _| driver.detach(window));
    let answer = answer?;
    detached?;
    Ok(answer)
}

fn perform_step(
    session: &mut Session,
    driver: &mut Driver,
    surface: &SurfaceInfo,
    index: usize,
    step: &Step,
) -> Result<StepOutcome, GpcError> {
    let mut phase = 0;
    let node = loop {
        let next =
            session.update(|window, cx| driver.perform(step, phase, surface, window, cx))??;
        match next {
            Next::Again => {
                session.settle()?;
                phase += 1;
            }
            Next::Wait(by) => {
                session.advance(by);
                session.settle()?;
                break None;
            }
            Next::Done { node } => {
                session.settle()?;
                break node;
            }
        }
    };
    session.update(|window, _| driver.outcome(index, step, node.as_deref(), window))
}
