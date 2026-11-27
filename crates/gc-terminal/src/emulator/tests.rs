use std::sync::Arc;

use super::{Color, Cursor, Emulator, MouseMode, Screen};

fn fed(columns: u16, rows: u16, bytes: &[u8]) -> Emulator {
    let mut emulator = Emulator::new(columns, rows, 100);
    emulator.feed(bytes);
    emulator
}

/// The screen without the revision, which counts feeds.
fn picture(emulator: &Emulator) -> Screen {
    Screen {
        revision: 0,
        ..(*emulator.screen()).clone()
    }
}

const SESSION: &[u8] = "\x1b]0;web-000016: /app\x07\x1b[1;32muser@web\x1b[0m:\x1b[34m~\x1b[0m$ ls\r\n\
    \x1b[1;34mbin\x1b[0m  data  日本語.txt  e\u{301}\r\n\x1b[7mREVERSE\x1b[27m\x1b[38;5;208m208\x1b[38;2;1;2;3mrgb\x1b[0m\r\n$ "
    .as_bytes();

#[test]
fn the_emulator_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<Emulator>();
    assert_send::<Arc<Screen>>();
}

#[test]
fn any_split_of_the_same_bytes_gives_the_same_screen() {
    let whole = picture(&fed(40, 6, SESSION));
    for split in 1..SESSION.len() {
        let mut emulator = Emulator::new(40, 6, 100);
        emulator.feed(&SESSION[..split]);
        emulator.feed(&SESSION[split..]);
        assert_eq!(picture(&emulator), whole, "split at byte {split}");
    }
    let mut bytewise = Emulator::new(40, 6, 100);
    for byte in SESSION {
        bytewise.feed(std::slice::from_ref(byte));
    }
    assert_eq!(picture(&bytewise), whole);
}

#[test]
fn runs_carry_styles_and_trailing_blanks_are_trimmed() {
    let screen = fed(40, 6, SESSION).screen();
    let first = &screen.lines[0];
    assert_eq!(first.runs[0].text, "user@web");
    assert!(first.runs[0].style.bold);
    assert_eq!(first.runs[0].style.foreground, Color::Indexed(2));
    assert_eq!(first.runs[1].text, ":");
    assert_eq!(first.runs[1].style.foreground, Color::Default);
    assert_eq!(first.runs[2].style.foreground, Color::Indexed(4));
    assert_eq!(first.runs.last().unwrap().text, "$ ls");
    let third = &screen.lines[2];
    assert!(third.runs[0].style.inverse);
    assert_eq!(third.runs[1].style.foreground, Color::Indexed(208));
    assert_eq!(third.runs[2].style.foreground, Color::Rgb(1, 2, 3));
    assert_eq!(screen.lines[4].runs, vec![]);
    assert_eq!(screen.title.as_ref(), "web-000016: /app");
}

#[test]
fn a_wide_character_is_a_run_of_two_cells() {
    let screen = fed(40, 6, SESSION).screen();
    let cells: Vec<(u16, &str, u16)> = screen.lines[1]
        .cells()
        .map(|cell| (cell.column, cell.text, cell.width))
        .collect();
    assert!(cells.contains(&(11, "日", 2)), "{cells:?}");
    assert!(cells.contains(&(13, "本", 2)));
    assert!(cells.contains(&(15, "語", 2)));
    assert!(cells.contains(&(17, ".", 1)));
    assert!(
        cells.contains(&(23, "e\u{301}", 1)),
        "a cluster keeps its marks"
    );
    let wide = screen.lines[1]
        .runs
        .iter()
        .find(|run| run.text == "日")
        .unwrap();
    assert!(wide.cluster);
    assert_eq!(wide.cells, 2);
}

#[test]
fn the_cursor_follows_the_output_and_hides_when_asked() {
    let mut emulator = fed(40, 6, SESSION);
    assert_eq!(emulator.screen().cursor, Some(Cursor { row: 3, column: 2 }));
    emulator.feed(b"\x1b[?25l");
    assert_eq!(emulator.screen().cursor, None);
    assert!(emulator.screen().modes.hide_cursor);
    emulator.feed(b"\x1b[?25h\x1b[2;5H");
    assert_eq!(emulator.screen().cursor, Some(Cursor { row: 1, column: 4 }));
}

#[test]
fn modes_follow_the_far_end() {
    let mut emulator = Emulator::new(20, 4, 0);
    let modes = emulator.screen().modes;
    assert!(!modes.application_cursor && !modes.bracketed_paste && !modes.alternate_screen);
    emulator.feed(b"\x1b[?1h\x1b=\x1b[?2004h\x1b[?1049h\x1b[?1002h");
    let modes = emulator.screen().modes;
    assert!(modes.application_cursor);
    assert!(modes.application_keypad);
    assert!(modes.bracketed_paste);
    assert!(modes.alternate_screen);
    assert_eq!(modes.mouse, MouseMode::ButtonMotion);
    emulator.feed(b"\x1b[?1049l\x1b[?2004l");
    let modes = emulator.screen().modes;
    assert!(!modes.alternate_screen && !modes.bracketed_paste);
}

#[test]
fn the_alternate_screen_keeps_the_main_screen_underneath() {
    let mut emulator = fed(20, 4, b"$ top");
    emulator.feed(b"\x1b[?1049h\x1b[H\x1b[2JTOP");
    assert_eq!(emulator.screen().text(), "TOP\n\n\n");
    emulator.feed(b"\x1b[?1049l");
    assert_eq!(emulator.screen().text(), "$ top\n\n\n");
}

fn numbered(lines: usize) -> Vec<u8> {
    (0..lines)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\r\n")
        .into_bytes()
}

#[test]
fn scrolling_moves_through_the_scrollback_and_stops_at_its_ends() {
    let mut emulator = fed(20, 3, &numbered(10));
    assert_eq!(emulator.screen().text(), "line 7\nline 8\nline 9");
    emulator.scroll(2);
    let screen = emulator.screen();
    assert_eq!(screen.scrolled, 2);
    assert_eq!(screen.text(), "line 5\nline 6\nline 7");
    assert_eq!(screen.cursor, None, "the cursor is below the lines shown");
    emulator.scroll(100);
    assert_eq!(emulator.screen().scrolled, 7);
    assert_eq!(emulator.screen().lines[0].runs[0].text, "line 0");
    emulator.scroll(-100);
    assert_eq!(emulator.screen().scrolled, 0);
    assert_eq!(emulator.screen().text(), "line 7\nline 8\nline 9");
}

#[test]
fn output_keeps_a_scrolled_back_view_on_its_lines() {
    let mut emulator = fed(20, 3, &numbered(10));
    emulator.scroll(3);
    assert_eq!(emulator.screen().text(), "line 4\nline 5\nline 6");
    emulator.feed(b"\r\nline 10\r\nline 11");
    assert_eq!(emulator.screen().scrolled, 5);
    assert_eq!(emulator.screen().text(), "line 4\nline 5\nline 6");
    emulator.scroll(-5);
    assert_eq!(emulator.screen().text(), "line 9\nline 10\nline 11");
}

#[test]
fn the_scrollback_is_bounded() {
    let mut emulator = Emulator::new(20, 3, 4);
    emulator.feed(&numbered(20));
    emulator.scroll(100);
    assert_eq!(emulator.screen().scrolled, 4);
    assert_eq!(emulator.screen().lines[0].runs[0].text, "line 13");
}

#[test]
fn resizing_changes_the_grid_and_keeps_the_text() {
    let mut emulator = fed(20, 3, &numbered(5));
    emulator.resize(30, 5);
    let screen = emulator.screen();
    assert_eq!((screen.columns, screen.rows), (30, 5));
    assert_eq!(screen.lines.len(), 5);
    assert_eq!(screen.text(), "line 0\nline 1\nline 2\nline 3\nline 4");
    emulator.resize(4, 2);
    let screen = emulator.screen();
    assert_eq!((screen.columns, screen.rows), (4, 2));
    assert_eq!(screen.text(), "line\nline");
    emulator.resize(0, 0);
    assert_eq!((emulator.screen().columns, emulator.screen().rows), (1, 1));
}

#[test]
fn long_output_wraps_and_marks_the_wrapped_row() {
    let screen = fed(5, 3, b"abcdefgh").screen();
    assert_eq!(screen.text(), "abcde\nfgh\n");
    assert!(screen.lines[0].wrapped);
    assert!(!screen.lines[1].wrapped);
}

#[test]
fn a_blank_cell_with_a_background_is_kept() {
    let screen = fed(10, 2, b"a\x1b[44m  \x1b[0m  ").screen();
    let runs = &screen.lines[0].runs;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1].text, "  ");
    assert_eq!(runs[1].style.background, Color::Indexed(4));
}

#[test]
fn the_picture_is_shared_until_something_changes() {
    let mut emulator = fed(20, 3, b"hello");
    let first = emulator.screen();
    assert!(Arc::ptr_eq(&first, &emulator.screen()));
    emulator.feed(b"");
    emulator.resize(20, 3);
    emulator.scroll(1);
    assert!(Arc::ptr_eq(&first, &emulator.screen()), "nothing changed");
    emulator.feed(b"!");
    let second = emulator.screen();
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(second.revision > first.revision);
}
