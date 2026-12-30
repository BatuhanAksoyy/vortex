//! What the shell tells of its commands, and what is found on the screen.

use super::*;
use crate::{find::link_at, integration};

/// What a shell at `path` told while `lines` were typed in it, or `None`
/// without that shell here.
#[cfg(unix)]
fn told(path: &str, lines: &[&str]) -> Option<Vec<TerminalEvent>> {
    if !Path::new(path).exists() {
        return None;
    }
    let folder = tempfile::tempdir().unwrap();
    let told = integration::of(path, Some(folder.path()));
    let shell = Integration {
        shell: told
            .shell
            .or_else(|| Some(tty::Shell::new(path.to_owned(), Vec::new()))),
        ..told
    };
    let (terminal, events) = Terminal::spawn_shell(shell, folder.path(), SIZE, None).unwrap();
    let marks = events.clone();
    let mut heard = Vec::new();
    let mut next = |wanted: fn(&TerminalEvent) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let Ok(event) = marks.try_recv() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let ended = wanted(&event);
            if matches!(event, TerminalEvent::Ran(_) | TerminalEvent::Ended { .. }) {
                heard.push(event);
            }
            if ended {
                return;
            }
        }
        panic!("the shell told nothing");
    };
    if path.ends_with("fish") {
        // It tells nothing before its first command.
        std::thread::sleep(Duration::from_millis(500));
    } else {
        next(|event| matches!(event, TerminalEvent::Ended { .. }));
    }
    for line in lines {
        terminal.write(format!("{line}\r").into_bytes());
        next(|event| matches!(event, TerminalEvent::Ended { .. }));
    }
    if path.ends_with("fish") {
        let first = TerminalEvent::Ended {
            code: 0,
            folder: folder.path().into(),
        };
        heard.insert(0, first);
    }
    Some(heard)
}

#[cfg(unix)]
#[test]
fn shells_tell_what_they_run_and_how_it_ends() {
    for path in ["/bin/bash", "/usr/bin/zsh", "/usr/bin/fish"] {
        let Some(told) = told(path, &["true", "sh -c 'exit 42'", "cd /"]) else {
            continue;
        };
        let codes: Vec<i32> = (told.iter())
            .filter_map(|event| match event {
                TerminalEvent::Ended { code, .. } => Some(*code),
                _ => None,
            })
            .collect();
        assert_eq!(codes, [0, 0, 42, 0], "{path}");
        let ran = |line: &str| told.contains(&TerminalEvent::Ran(line.to_owned()));
        assert!(ran("true") && ran("sh -c 'exit 42'"), "{path}: {told:?}");
        let last = TerminalEvent::Ended {
            code: 0,
            folder: "/".into(),
        };
        assert_eq!(told.last(), Some(&last), "{path}");
    }
}

/// Ubuntu's own `.bashrc` keeps such lines out of the history.
#[cfg(unix)]
#[test]
fn a_line_kept_out_of_the_history_is_not_called_by_the_one_before() {
    let lines = [
        "HISTCONTROL=ignoreboth",
        "echo one; false",
        " true",
        "HISTCONTROL=ignoredups",
        "echo two",
        "echo two",
    ];
    let Some(told) = told("/bin/bash", &lines) else {
        return;
    };
    let ran = told.iter().filter_map(|event| match event {
        TerminalEvent::Ran(line) => Some(line.as_str()),
        _ => None,
    });
    let ran: Vec<&str> = ran.collect();
    assert_eq!(
        ran,
        [lines[0], lines[1], "", lines[3], "echo two", "echo two"]
    );
}

#[test]
fn a_title_that_is_no_mark_stays_a_title() {
    assert_eq!(integration::told("vim README.md"), None);
    let ended = TerminalEvent::Ended {
        code: 1,
        folder: "/a;b".into(),
    };
    assert_eq!(integration::told("vortex:ended;1;/a;b"), Some(ended));
}

fn link(text: &str, line: usize, column: usize) -> Option<(String, Vec<Stretch>)> {
    let term = emulator(text.as_bytes());
    let spot = Spot {
        line,
        column,
        right: false,
    };
    link_at(&term, spot).map(|link| (link.target, link.at))
}

#[test]
fn a_name_is_read_without_what_stands_around_it() {
    let at = |column, cells| {
        vec![Stretch {
            line: 0,
            column,
            cells,
        }]
    };
    let found = link("at (src/a.ts:13:5).", 0, 6);
    assert_eq!(found, Some(("src/a.ts:13:5".to_owned(), at(4, 13))));
    assert_eq!(link("at (src/a.ts:13:5).", 0, 2), None);
    let found = link("see http://a.b/c, ok", 0, 5);
    assert_eq!(found, Some(("http://a.b/c".to_owned(), at(4, 12))));
}

#[test]
fn a_name_that_goes_on_in_the_next_line_is_one() {
    let (target, at) = link("go to /a/long/path/of/file.rs:3 now", 1, 2).unwrap();
    assert_eq!(target, "/a/long/path/of/file.rs:3");
    let cells: Vec<_> = at.iter().map(|it| (it.line, it.column, it.cells)).collect();
    assert_eq!(cells, [(0, 6, 14), (1, 0, 11)]);
}

#[test]
fn a_link_a_program_names_leads_where_it_says() {
    let text = "\x1b]8;;https://a.b/x\x1b\\here\x1b]8;;\x1b\\ now";
    let (target, at) = link(text, 0, 1).unwrap();
    assert_eq!(target, "https://a.b/x");
    assert_eq!((at[0].column, at[0].cells), (0, 4));
}

#[cfg(unix)]
#[test]
fn what_was_shown_before_stays_above_and_is_found() {
    let folder = tempfile::tempdir().unwrap();
    let shell = tty::Shell::new("/bin/cat".to_owned(), Vec::new());
    let shell = Integration {
        shell: Some(shell),
        ..Integration::default()
    };
    let above = "one\r\ntwo a.b\r\nthree\r\nfour\r\nfive a.b\r\nsix axb\r\n";
    let (terminal, _events) =
        Terminal::spawn_shell(shell, folder.path(), SIZE, Some(above)).unwrap();
    let found = terminal.find("a.b");
    assert_eq!(found.len(), 2, "the dot stands for itself");
    let scroller = terminal.scroller();
    assert_eq!(
        (scroller.position().history, scroller.position().up),
        (3, 0)
    );
    terminal.show(&found[0]);
    assert_eq!(terminal.selection().as_deref(), Some("a.b"));
    assert!(scroller.position().up > 0);
    let seen = terminal.in_sight(&found);
    assert_eq!((seen[0].column, seen[0].cells), (4, 3));
    scroller.scroll_to(0);
    assert_eq!(scroller.position().up, 0);
    terminal.select_all();
    assert!(terminal.selection().unwrap().starts_with("one\ntwo a.b"));
}
