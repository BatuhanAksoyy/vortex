use std::time::{Duration, Instant};

use alacritty_terminal::vte::ansi::Processor;

use super::*;
#[cfg(unix)]
use crate::job::runs_a_job;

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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

mod mouse {
    use super::*;
    use crate::{Button, Mouse, MouseAction, mouse::report};

    fn at(action: MouseAction, line: usize, column: usize) -> Mouse {
        Mouse {
            action,
            spot: Spot {
                line,
                column,
                right: false,
            },
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn a_program_that_asks_for_nothing_gets_no_clicks() {
        let term = emulator(b"");
        assert_eq!(
            report(&term, at(MouseAction::Press(Button::Left), 0, 0)),
            None
        );
    }

    #[test]
    fn sgr_says_which_button_and_where_from_one() {
        let term = emulator(b"\x1b[?1000h\x1b[?1006h");
        let press = report(&term, at(MouseAction::Press(Button::Left), 1, 4));
        assert_eq!(press.as_deref(), Some(&b"\x1b[<0;5;2M"[..]));
        let release = report(&term, at(MouseAction::Release(Button::Right), 1, 4));
        assert_eq!(release.as_deref(), Some(&b"\x1b[<2;5;2m"[..]));
        let wheel = report(&term, at(MouseAction::Press(Button::WheelDown), 0, 0));
        assert_eq!(wheel.as_deref(), Some(&b"\x1b[<65;1;1M"[..]));
        let moved = report(&term, at(MouseAction::Move(Some(Button::Left)), 0, 0));
        assert_eq!(moved, None, "clicks only, no drags");
    }

    #[test]
    fn the_old_encoding_sends_bytes_and_drags_when_asked() {
        let term = emulator(b"\x1b[?1002h");
        let mut control = at(MouseAction::Move(Some(Button::Left)), 2, 30);
        control.modifiers.control = true;
        // Past the last column, the click lands on it.
        let dragged = report(&term, control);
        assert_eq!(
            dragged.as_deref(),
            Some(&[0x1b, b'[', b'M', 32 + 48, 32 + 20, 32 + 3][..])
        );
        let bare = report(&term, at(MouseAction::Move(None), 0, 0));
        assert_eq!(bare, None, "motion without a button is not asked for");
        let release = report(&term, at(MouseAction::Release(Button::Left), 0, 0));
        assert_eq!(release.as_deref(), Some(&b"\x1b[M#!!"[..]));
    }

    #[cfg(unix)]
    #[test]
    fn a_click_reaches_a_program_that_asked_for_the_mouse() {
        let folder = tempfile::tempdir().unwrap();
        let script =
            r"stty -icanon -echo; printf '\033[?1000h\033[?1006h'; head -c 9 | tr '\033' E";
        let shell = tty::Shell::new("/bin/sh".to_owned(), vec!["-c".into(), script.into()]);
        let (terminal, events) = Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !terminal.wants_mouse(false) && Instant::now() < deadline {
            let _ = futures::executor::block_on(events.recv());
        }
        assert!(!terminal.wants_mouse(true), "Shift leaves it to selecting");
        terminal.mouse(at(MouseAction::Press(Button::Left), 1, 2));
        // The program ends with the click, and no event follows its end.
        let mut exited = false;
        while !exited && Instant::now() < deadline {
            let event = futures::executor::block_on(events.recv()).unwrap();
            exited = event == TerminalEvent::Exited;
        }
        assert_eq!(terminal.text(4), "E[<0;3;2M");
    }
}

#[cfg(unix)]
#[test]
fn another_process_group_in_front_means_a_job_runs() {
    // Direct shell 10; login 20 with the shell 21 as its child.
    let idle = "10 1 10 10\n20 1 20 21\n21 20 21 21\n";
    assert!(!runs_a_job(idle, 10, false));
    assert!(
        !runs_a_job(idle, 20, true),
        "login's own group is not in front"
    );
    let working = "10 1 10 30\n20 1 20 30\n21 20 21 21\n30 21 30 30\n";
    assert!(runs_a_job(working, 10, false));
    assert!(runs_a_job(
        "20 1 20 30\n21 20 21 30\n30 21 30 30\n",
        20,
        true
    ));
    assert!(!runs_a_job("10 1 10 0\n", 10, false), "no terminal to ask");
    assert!(!runs_a_job("", 10, false));
    assert!(!runs_a_job("gone", 10, false));
}

#[cfg(unix)]
#[test]
fn a_shell_is_busy_while_a_command_runs_in_front() {
    // The second case mirrors macOS's `login`: a parent that stays and
    // runs the interactive shell as its child.
    for (program, wrapped) in [("/bin/sh", false), ("/bin/sh", true)] {
        let args = if wrapped {
            vec!["-c".to_owned(), "/bin/sh -i; exit".to_owned()]
        } else {
            Vec::new()
        };
        let folder = tempfile::tempdir().unwrap();
        let shell = tty::Shell::new(program.to_owned(), args);
        let (mut terminal, _events) =
            Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
        terminal.wrapped = wrapped;
        let becomes = |busy: bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while terminal.is_busy() != busy && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            terminal.is_busy() == busy
        };
        assert!(becomes(false), "a prompt is not a job (wrapped: {wrapped})");
        terminal.write(b"sleep 30\r".to_vec());
        assert!(
            becomes(true),
            "sleep holds the terminal (wrapped: {wrapped})"
        );
        terminal.write(vec![0x03]);
        assert!(
            becomes(false),
            "the prompt is back after ctrl+c (wrapped: {wrapped})"
        );
    }
}

#[cfg(windows)]
mod windows {
    use super::*;

    fn cmd(args: &str) -> tty::Shell {
        let args = ["/d"].into_iter().chain(args.split(' '));
        tty::Shell::new("cmd.exe".to_owned(), args.map(str::to_owned).collect())
    }

    #[test]
    fn a_shell_runs_in_its_folder_and_ends() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("marker"), "").unwrap();
        let shell = cmd("/c dir /b");
        let (terminal, events) = Terminal::spawn_shell(Some(shell), folder.path(), SIZE).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exited = false;
        while !exited && Instant::now() < deadline {
            let event = futures::executor::block_on(events.recv()).unwrap();
            exited = event == TerminalEvent::Exited;
        }
        assert!(exited, "the shell did not end");
        let text = terminal.text(SIZE.lines.into());
        assert!(text.contains("marker"), "{text:?}");
    }

    #[test]
    fn a_shell_is_busy_while_a_command_runs() {
        let folder = tempfile::tempdir().unwrap();
        let (terminal, _events) =
            Terminal::spawn_shell(Some(cmd("/q")), folder.path(), SIZE).unwrap();
        let becomes = |busy: bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while terminal.is_busy() != busy && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            terminal.is_busy() == busy
        };
        assert!(becomes(false), "a prompt is not a job");
        terminal.write(b"ping -n 4 127.0.0.1\r".to_vec());
        assert!(becomes(true), "ping holds the terminal");
        assert!(becomes(false), "the prompt is back once ping ends");
    }
}
