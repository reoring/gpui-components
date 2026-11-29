//! The off-screen Drive host and the whole CLI of `gpc snapshot` and `gpc act`.
//!
//! Contract of slice D2 (`docs/DESIGN.md` §19.4–§19.7); the bodies are that slice's. Like
//! `gc-render`, the library never names a showcase: the executable hands it a registry.

use std::process::ExitCode;

use gc_contract::CommandManifest;
use gc_showcase::Registry;

/// The manifest `gpc-snapshot describe` prints.
pub fn describe_snapshot() -> CommandManifest {
    unimplemented!("slice D2")
}

/// The manifest `gpc-act describe` prints.
pub fn describe_act() -> CommandManifest {
    unimplemented!("slice D2")
}

/// The whole CLI of `gpc-snapshot`.
pub fn snapshot_main_with(registry: Registry, themes: &[gc_themes::Theme]) -> ExitCode {
    let _ = (registry, themes);
    unimplemented!("slice D2")
}

/// The whole CLI of `gpc-act`.
pub fn act_main_with(registry: Registry, themes: &[gc_themes::Theme]) -> ExitCode {
    let _ = (registry, themes);
    unimplemented!("slice D2")
}
