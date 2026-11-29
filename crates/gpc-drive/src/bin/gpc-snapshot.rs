//! `gpc snapshot`: what a showcase or a running application offers, read from its
//! accessibility tree.

use std::process::ExitCode;

fn main() -> ExitCode {
    gc_drive_headless::snapshot_main_with(gc_gallery::all, gc_themes::THEMES)
}
