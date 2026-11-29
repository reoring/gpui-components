//! The foreground host for a running application's windows.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::rc::Rc;
use std::task::Poll;
use std::time::Duration;

use gc_contract::{
    ActData, DriveRequest, ErrorCode, GpcError, Suggestion, SurfaceInfo, SurfaceKind,
    SurfaceListData,
};
use gpui_kit::{AnyWindowHandle, AppContext as _, AsyncApp, Window};

use crate::{DriveAnswer, Driver, Next, Policy};

/// Answers requests against the windows of the application it lives in, on the foreground
/// thread. A transport hands it each [`DriveRequest`] and sends back
/// [`crate::answer_line`] of the result; the bridge itself knows no transport.
///
/// For `act` it attaches a [`crate::Driver`] to the window, and after each step waits for the
/// window's next frame before it goes on; it detaches when the request is answered, so the
/// application builds its accessibility tree only while it is being driven.
#[derive(Clone)]
pub struct Bridge {
    app_id: String,
    policy: Rc<dyn Policy>,
}

impl Bridge {
    /// `app_id` is the name agents address the application by (`gpc snapshot --app <app-id>`):
    /// lowercase letters, digits and `-`.
    pub fn new(app_id: impl Into<String>, policy: impl Policy + 'static) -> Self {
        Self {
            app_id: app_id.into(),
            policy: Rc::new(policy),
        }
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// Answers one request. `ERR_UNKNOWN_SURFACE` when the request names a window the
    /// application does not have, or it has none. A failed step is the driver's error with
    /// `step <index>: ` in front of its message; steps before it stay done.
    pub async fn handle(
        &self,
        request: DriveRequest,
        cx: &mut AsyncApp,
    ) -> Result<DriveAnswer, GpcError> {
        let (mut windows, active) = cx.update(|cx| (cx.windows(), cx.active_window()));
        windows.sort_by_key(|handle| (Some(*handle) != active, handle.window_id().as_u64()));
        if matches!(request, DriveRequest::Surfaces) {
            let surfaces = windows
                .iter()
                .map(|handle| {
                    cx.update_window(*handle, |_, window, _| surface_info(window))
                        .map_err(|err| unknown_surface(err.to_string(), &windows))
                })
                .collect::<Result<_, _>>()?;
            return Ok(DriveAnswer::Surfaces(SurfaceListData {
                app: self.app_id.clone(),
                surfaces,
            }));
        }

        let requested = match &request {
            DriveRequest::Snapshot { surface, .. } | DriveRequest::Act { surface, .. } => {
                surface.as_deref()
            }
            DriveRequest::Surfaces => unreachable!(),
        };
        let handle = match requested {
            Some(id) => id.parse::<u64>().ok().and_then(|id| {
                windows
                    .iter()
                    .find(|handle| handle.window_id().as_u64() == id)
                    .copied()
            }),
            None => active
                .filter(|handle| windows.contains(handle))
                .or_else(|| (windows.len() == 1).then(|| windows[0])),
        }
        .ok_or_else(|| {
            unknown_surface(
                match requested {
                    Some(id) => format!("no window `{id}`"),
                    None => "no active or sole window; name a window".to_owned(),
                },
                &windows,
            )
        })?;

        let driver = cx
            .update_window(handle, |_, window, _| {
                Driver::attach(window, self.policy.clone())
            })
            .map_err(|err| unknown_surface(err.to_string(), &windows))??;
        // Also detach if the caller cancels the future during a frame or timer wait.
        let mut attached = Attached {
            driver: Some(driver),
            handle,
            cx: cx.clone(),
        };
        drawn_frame(handle, cx).await?;
        let result = match request {
            DriveRequest::Snapshot { scope, .. } => cx
                .update_window(handle, |_, window, _| {
                    attached
                        .driver()
                        .snapshot(&surface_info(window), &scope, window)
                })
                .map_err(|err| unknown_surface(err.to_string(), &windows))?
                .map(DriveAnswer::Snapshot),
            DriveRequest::Act { steps, scope, .. } => {
                let mut outcomes = Vec::with_capacity(steps.len());
                for (index, step) in steps.iter().enumerate() {
                    let outcome = async {
                        let mut phase = 0;
                        loop {
                            let next = cx
                                .update_window(handle, |_, window, cx| {
                                    attached.driver().perform(
                                        step,
                                        phase,
                                        &surface_info(window),
                                        window,
                                        cx,
                                    )
                                })
                                .map_err(|err| unknown_surface(err.to_string(), &windows))??;
                            if let Next::Wait(duration) = &next {
                                cx.background_executor().timer(*duration).await;
                            }
                            drawn_frame(handle, cx).await?;
                            match next {
                                Next::Again => phase += 1,
                                Next::Wait(_) | Next::Done { .. } => {
                                    let node = match &next {
                                        Next::Done { node } => node.as_deref(),
                                        _ => None,
                                    };
                                    return cx
                                        .update_window(handle, |_, window, _| {
                                            attached.driver().outcome(index, step, node, window)
                                        })
                                        .map_err(|err| unknown_surface(err.to_string(), &windows));
                                }
                            }
                        }
                    }
                    .await
                    .map_err(|mut err| {
                        err.message = format!("step {index}: {}", err.message);
                        err
                    })?;
                    outcomes.push(outcome);
                }
                cx.update_window(handle, |_, window, _| {
                    let surface = surface_info(window);
                    let snapshot = attached.driver().snapshot(&surface, &scope, window)?;
                    Ok(DriveAnswer::Act(ActData {
                        surface,
                        steps: outcomes,
                        snapshot,
                        render: None,
                    }))
                })
                .map_err(|err| unknown_surface(err.to_string(), &windows))?
            }
            DriveRequest::Surfaces => unreachable!(),
        };
        drop(attached);
        result
    }
}

fn surface_info(window: &Window) -> SurfaceInfo {
    let size = window.viewport_size();
    SurfaceInfo {
        kind: SurfaceKind::Application,
        id: window.window_handle().window_id().as_u64().to_string(),
        title: window.window_title(),
        width: f32::from(size.width) as u32,
        height: f32::from(size.height) as u32,
    }
}

fn unknown_surface(message: impl Into<String>, windows: &[AnyWindowHandle]) -> GpcError {
    GpcError::new(ErrorCode::UnknownSurface, message).with_suggestions(
        windows
            .iter()
            .map(|handle| Suggestion {
                name: handle.window_id().as_u64().to_string(),
                reason: "open window".to_owned(),
            })
            .collect(),
    )
}

struct Attached {
    driver: Option<Driver>,
    handle: AnyWindowHandle,
    cx: AsyncApp,
}

impl Attached {
    fn driver(&mut self) -> &mut Driver {
        self.driver.as_mut().expect("attached until drop")
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        if let Some(driver) = self.driver.take() {
            // A closed window has already dropped its accessibility state.
            let _ = self
                .cx
                .update_window(self.handle, |_, window, _| driver.detach(window));
        }
    }
}

async fn drawn_frame(handle: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(), GpcError> {
    let (sent, received) = async_channel::bounded(1);
    cx.update_window(handle, |_, window, _| {
        window.refresh();
        // GPUI drains callbacks BEFORE drawing, despite on_next_frame's doc comment.
        // The nested callback runs on the following tick, after this forced draw.
        // update_window flushes notify effects before either tick, so one completed
        // draw includes a synchronous action handler's cx.notify().
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |_, _| {
                let _ = sent.try_send(());
            });
        });
    })
    .map_err(|err| GpcError::new(ErrorCode::UnknownSurface, err.to_string()))?;

    let mut received = pin!(received.recv());
    let mut timeout = pin!(cx.background_executor().timer(Duration::from_secs(5)));
    poll_fn(|cx| {
        if let Poll::Ready(result) = received.as_mut().poll(cx) {
            return Poll::Ready(result.map_err(|_| {
                GpcError::new(ErrorCode::UnknownSurface, "window closed before drawing")
            }));
        }
        if timeout.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(GpcError::new(
                ErrorCode::NotSettled,
                "window did not draw a frame within 5 seconds",
            )));
        }
        Poll::Pending
    })
    .await
}
