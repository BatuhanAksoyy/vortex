use std::time::{Duration, Instant};

use alacritty_terminal::vte::ansi::Processor;

use super::*;

const SIZE: Size = Size {
    columns: 20,
    lines: 4,
    cell_width: 8,
    cell_height: 16,
};

fn emulator(bytes: &[u8]) -> Term<Listener> {
    let (events, _) = async_channel::unbounded();
    let listener = Listener {
        events,
        pty: Arc::new(OnceLock::new()),
        output: Arc::default(),
    };
    let mut term = Term::new(Config::default(), &SIZE, listener);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, bytes);
    term
}

fn texts(screen: &Screen, line: usize) -> Vec<(usize, String)> {
    let spans = &screen.lines[line];
    spans
        .iter()
        .map(|span| (span.column, span.text.clone()))
        .collect()
}

#[test]
fn the_screen_is_read_in_runs_of_one_style() {
    let term = emulator(b"ab\x1b[31mred\x1b[0m   x\r\n\x1b[7mz");
    let screen = screen::read(&term);
    assert_eq!(screen.columns, 20);
    assert_eq!(
        texts(&screen, 0),
        [
            (0, "ab".to_owned()),
            (2, "red".to_owned()),
            (5, "   x".to_owned())
        ]
    );
    assert_eq!(screen.lines[0][1].style.foreground, Ink::Ansi(1));
    let inverse = &screen.lines[1][0];
    assert_eq!(
        (inverse.style.foreground, inverse.style.background),
        (Ink::Background, Ink::Foreground)
    );
    assert_eq!(screen.lines[2], []);
    let cursor = screen.cursor.unwrap();
    assert_eq!(
        (cursor.line, cursor.column, cursor.shape),
        (1, 1, CursorShape::Block)
    );
}

#[test]
fn a_wide_character_keeps_its_two_cells() {
    let screen = screen::read(&emulator("a界b".as_bytes()));
    let spans = &screen.lines[0];
    let placed: Vec<_> = spans
        .iter()
        .map(|span| (span.column, span.cells, span.text.as_str()))
        .collect();
    assert_eq!(placed, [(0, 1, "a"), (1, 2, "界"), (3, 1, "b")]);
}

#[test]
fn true_colors_and_the_hidden_cursor_come_through() {
    let screen = screen::read(&emulator(b"\x1b[38;2;1;2;3mx\x1b[?25l"));
    assert_eq!(screen.lines[0][0].style.foreground, Ink::Rgb(1, 2, 3));
    assert!(screen.cursor.is_none());
}

#[test]
fn pastes_are_bracketed_when_the_shell_asks() {
    assert_eq!(pasted("a\nb", false), b"a\rb");
    assert_eq!(pasted("a\r\nb", false), b"a\rb");
    assert_eq!(pasted("a\x1bb", true), b"\x1b[200~ab\x1b[201~");
}

#[test]
fn a_shell_runs_in_its_folder_and_ends() {
    let folder = tempfile::tempdir().unwrap();
    let marker = folder.path().join("marker");
    std::fs::write(&marker, "").unwrap();
    let shell = tty::Shell::new(
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), "ls; printf done".to_owned()],
    );
    let (terminal, events) = Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut exited = false;
    while !exited && Instant::now() < deadline {
        let event = futures::executor::block_on(events.recv()).unwrap();
        exited = event == TerminalEvent::Exited;
    }
    assert!(exited, "the shell did not end");
    let screen = terminal.screen();
    let shown: Vec<String> = screen
        .lines
        .iter()
        .flatten()
        .map(|span| span.text.trim().to_owned())
        .collect();
    assert!(shown.contains(&"marker".to_owned()), "{shown:?}");
    assert!(shown.contains(&"done".to_owned()), "{shown:?}");
}

#[test]
fn text_is_read_with_its_scrollback() {
    let mut term = emulator(b"");
    let mut parser: Processor = Processor::new();
    for line in 1..=10 {
        parser.advance(&mut term, format!("line {line}\r\n").as_bytes());
    }
    assert_eq!(screen::text(&term, 3), "line 8\nline 9\nline 10");
    assert!(screen::text(&term, 100).starts_with("line 1\n"));
}

#[test]
fn selected_text_is_read_back() {
    let folder = tempfile::tempdir().unwrap();
    let shell = tty::Shell::new(
        "/bin/sh".to_owned(),
        vec!["-c".to_owned(), "printf 'hello world'; sleep 5".to_owned()],
    );
    let (terminal, events) = Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while terminal.screen().lines[0].is_empty() && Instant::now() < deadline {
        let _ = futures::executor::block_on(events.recv());
    }
    let spot = |column, right| Spot {
        line: 0,
        column,
        right,
    };
    terminal.select_from(spot(0, false), false);
    terminal.select_to(spot(4, true));
    assert_eq!(terminal.selection().as_deref(), Some("hello"));
    terminal.select_from(spot(7, false), true);
    assert_eq!(terminal.selection().as_deref(), Some("world"));
    let screen = terminal.screen();
    assert_eq!(
        screen.lines[0]
            .iter()
            .find(|span| span.text == "world")
            .map(|span| span.style.background),
        Some(Ink::Selection)
    );
}

#[test]
fn named_keys_reach_the_program_and_its_output_is_counted() {
    let folder = tempfile::tempdir().unwrap();
    let shell = tty::Shell::new("/bin/cat".to_owned(), Vec::new());
    let (terminal, events) = Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
    assert_eq!(terminal.key_named("hyper+x"), None);
    assert_eq!(terminal.key_named("ctrl+c"), Some(vec![3]));
    let before = terminal.output();
    terminal.write(b"hello".to_vec());
    terminal.write(terminal.key_named("enter").unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    while terminal.text(5).matches("hello").count() < 2 && Instant::now() < deadline {
        let _ = futures::executor::block_on(events.recv());
    }
    assert_eq!(terminal.text(5), "hello\nhello", "typed, then printed back");
    assert!(terminal.output() > before);
}
