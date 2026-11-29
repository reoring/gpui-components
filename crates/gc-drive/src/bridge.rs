//! The driver of a running application's windows. Contract of slice D3 (`docs/DESIGN.md`
//! §19.5–§19.7); the bodies are that slice's.

use std::rc::Rc;

use gc_contract::{DriveRequest, GpcError};
use gpui_kit::AsyncApp;

use crate::{DriveAnswer, Policy};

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
        let _ = (request, cx, &self.policy);
        unimplemented!("slice D3")
    }
}
