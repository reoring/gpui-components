use super::*;
use gc_showcase::Subject;
use kit::{Context, IntoElement, ParentElement as _, Render, div};

struct Sample;

impl Render for Sample {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("A headless showcase")
    }
}

fn showcase() -> Showcase {
    Showcase {
        id: "sample",
        title: "Sample",
        subject: Subject::Component("test"),
        size: (480, 320),
        source: "",
        build: |_, cx| cx.new(|_| Sample).into(),
    }
}

#[test]
fn a_session_opens_and_settles_without_a_renderer() {
    let mut session = Session::open(&showcase(), ThemeChoice::Dark, &RenderPack::BuiltIn).unwrap();
    session.settle().unwrap();
    let (size, mode, reduced) = session
        .update(|window, cx| {
            (
                window.viewport_size(),
                Theme::global(cx).mode,
                cx.reduce_motion(),
            )
        })
        .unwrap();
    assert_eq!(size, kit::size(px(480.), px(320.)));
    assert_eq!(mode, ThemeMode::Dark);
    assert!(reduced);
    let error = session.capture(Path::new("unused.png")).unwrap_err();
    assert_eq!(error.code, ErrorCode::RenderUnavailable);
    assert!(error.message.contains("opened without a renderer"));
}

fn keep_drawing(window: &mut Window, _: &mut App) {
    window.on_next_frame(keep_drawing);
}

#[test]
fn perpetual_next_frame_work_has_a_bounded_drive_error() {
    let mut session = Session::open(&showcase(), ThemeChoice::Light, &RenderPack::BuiltIn).unwrap();
    session.update(keep_drawing).unwrap();
    let error = session.settle().unwrap_err();
    assert_eq!(error.code, ErrorCode::NotSettled);
    assert_eq!(
        error.message,
        "Showcase did not settle after 64 frames with motion disabled"
    );
}

#[test]
fn advancing_the_clock_does_not_wait_for_wall_clock_time() {
    let mut session = Session::open(&showcase(), ThemeChoice::Light, &RenderPack::BuiltIn).unwrap();
    let before = session.app.background_executor.now();
    session.advance(Duration::from_secs(60));
    assert_eq!(
        session.app.background_executor.now() - before,
        Duration::from_secs(60)
    );
    session.settle().unwrap();
}
