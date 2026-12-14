//! `gpc-render`: the off-screen host (`gc-render`) given the gallery's registry. The only place
//! that knows both.

use std::process::ExitCode;

fn main() -> ExitCode {
    gc_render::main_with(gc_gallery::all, gc_themes::THEMES)
}
