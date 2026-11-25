//! `gpc-render`: the off-screen host (`gc-render`) given the gallery's registry. The only place
//! that knows both.

use std::process::ExitCode;

fn main() -> ExitCode {
    gc_render::main_with(gc_gallery::all, gc_themes::THEMES)
}

#[cfg(test)]
mod tests {
    use gc_render::conformance;

    #[test]
    fn themes_load_in_both_modes() {
        conformance::check_theme_loads(gc_themes::THEMES).unwrap();
    }

    #[test]
    fn themes_meet_contrast_and_font_contracts() {
        for failure in conformance::builtin_contrast_failures().unwrap() {
            eprintln!("{failure}");
        }
        conformance::check_theme_contrast(gc_themes::THEMES).unwrap();
    }

    #[test]
    fn bundled_fonts_never_fall_back() {
        conformance::check_font_families().unwrap();
    }

    #[test]
    fn theme_switching_is_total() {
        conformance::check_theme_switching(gc_themes::THEMES).unwrap();
    }
}
