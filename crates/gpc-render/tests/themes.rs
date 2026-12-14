//! The platform text system must be created on the process main thread on macOS.
//! A serial libtest worker is still a secondary thread.
use gc_render::conformance;

fn main() {
    let themes = gc_themes::THEMES;
    conformance::check_theme_loads(themes).expect("load all theme variants");
    for failure in conformance::builtin_contrast_failures().unwrap() {
        eprintln!("{failure}");
    }
    conformance::check_theme_contrast(themes).expect("theme contrast and font contracts");
    conformance::check_font_families().expect("bundled fonts never fall back");
    conformance::check_theme_switching(themes).expect("theme switching is total");
    println!(
        "{} packs passed: loading, contrast, fonts and pairwise switching",
        themes.len()
    );
}
