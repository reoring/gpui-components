//! The answer to a [`gc_contract::DriveRequest`], and its one-line wire form.

use gc_contract::{ActData, Envelope, GpcError, ResponseType, SnapshotData, SurfaceListData};

/// What a request to a running application answers.
#[derive(Debug, Clone)]
pub enum DriveAnswer {
    Surfaces(SurfaceListData),
    Snapshot(SnapshotData),
    Act(ActData),
}

/// The JSON document a transport sends back: the `Envelope` or the `ErrorEnvelope` the command
/// would print, on one line.
pub fn answer_line(answer: Result<DriveAnswer, GpcError>) -> String {
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    let line = match answer {
        Ok(DriveAnswer::Surfaces(data)) => {
            serde_json::to_string(&Envelope::new(ResponseType::SurfaceList, data, VERSION))
        }
        Ok(DriveAnswer::Snapshot(data)) => {
            serde_json::to_string(&Envelope::new(ResponseType::Snapshot, data, VERSION))
        }
        Ok(DriveAnswer::Act(data)) => {
            serde_json::to_string(&Envelope::new(ResponseType::Act, data, VERSION))
        }
        Err(error) => serde_json::to_string(&error.into_envelope()),
    };
    // The wire types hold strings, numbers and lists of them: they always serialize.
    line.expect("a drive answer serializes")
}

#[cfg(test)]
mod tests {
    use gc_contract::{ErrorCode, GpcError, SurfaceListData};

    use super::{DriveAnswer, answer_line};

    #[test]
    fn an_answer_is_one_line_in_the_commands_shape() {
        let ok = answer_line(Ok(DriveAnswer::Surfaces(SurfaceListData {
            app: "notes".into(),
            surfaces: Vec::new(),
        })));
        assert!(!ok.contains('\n'));
        let ok: serde_json::Value = serde_json::from_str(&ok).unwrap();
        assert_eq!(ok["type"], "surface.list");
        assert_eq!(ok["data"]["app"], "notes");

        let failed = answer_line(Err(GpcError::new(
            ErrorCode::ActionDenied,
            "step 0: this surface is read-only",
        )));
        let failed: serde_json::Value = serde_json::from_str(&failed).unwrap();
        assert_eq!(failed["code"], "ERR_ACTION_DENIED");
        assert_eq!(failed["error"], "step 0: this surface is read-only");
    }
}
