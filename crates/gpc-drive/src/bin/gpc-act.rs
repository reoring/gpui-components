//! `gpc act`: steps delivered to a showcase or a running application, and what they left.

use std::process::ExitCode;

fn main() -> ExitCode {
    gc_drive_headless::act_main_with(gc_gallery::all, gc_themes::THEMES)
}
