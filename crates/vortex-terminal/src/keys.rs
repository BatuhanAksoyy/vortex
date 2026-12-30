//! The bytes a key sends, as xterm sends them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

/// A key as the window reports it: its name (`a`, `enter`, `up`) and the
/// text it types, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key<'a> {
    pub name: &'a str,
    pub text: Option<&'a str>,
    pub modifiers: Modifiers,
}

impl<'a> Key<'a> {
    #[must_use]
    pub fn named(name: &'a str) -> Self {
        Self {
            name,
            text: None,
            modifiers: Modifiers::default(),
        }
    }
}

const ESCAPE: u8 = 0x1b;

/// Keys that end in a letter, after `CSI 1;<modifiers>` when held with a
/// modifier.
const LETTERS: &[(&str, char)] = &[
    ("up", 'A'),
    ("down", 'B'),
    ("right", 'C'),
    ("left", 'D'),
    ("home", 'H'),
    ("end", 'F'),
];

const FUNCTIONS: &[(&str, char)] = &[("f1", 'P'), ("f2", 'Q'), ("f3", 'R'), ("f4", 'S')];

/// Keys sent as `CSI <number> ~`.
const TILDES: &[(&str, u8)] = &[
    ("insert", 2),
    ("delete", 3),
    ("pageup", 5),
    ("pagedown", 6),
    ("f5", 15),
    ("f6", 17),
    ("f7", 18),
    ("f8", 19),
    ("f9", 20),
    ("f10", 21),
    ("f11", 23),
    ("f12", 24),
];

/// Control with a key that is not a letter.
const CONTROLS: &[(&str, u8)] = &[
    ("space", 0),
    ("@", 0),
    ("2", 0),
    ("[", 0x1b),
    ("3", 0x1b),
    ("\\", 0x1c),
    ("4", 0x1c),
    ("]", 0x1d),
    ("5", 0x1d),
    ("^", 0x1e),
    ("6", 0x1e),
    ("_", 0x1f),
    ("-", 0x1f),
    ("/", 0x1f),
    ("7", 0x1f),
    ("8", 0x7f),
];

/// The bytes `key` sends; `None` for keys the terminal does not take.
/// `app_cursor` is the mode full-screen programs ask for, which changes
/// what the arrows send.
#[must_use]
pub fn encode(key: &Key<'_>, app_cursor: bool) -> Option<Vec<u8>> {
    let held = key.modifiers;
    if let Some(bytes) = editing(key.name, held) {
        return Some(bytes);
    }
    if let Some(bytes) = navigation(key.name, held, app_cursor) {
        return Some(bytes);
    }
    if held.control {
        return control(key.name).map(|byte| alt(held, vec![byte]));
    }
    let text = key.text?;
    // Option on macOS types characters of its own (`å`); those are sent as
    // typed rather than as Meta.
    if held.alt && is_letter_of(key.name, text) {
        return Some(alt(held, text.as_bytes().to_vec()));
    }
    Some(text.as_bytes().to_vec())
}

/// Whether `text` is what the key `name` types by itself or with Shift. The
/// two cases of a letter are told both ways round, for `ı` and `İ`.
fn is_letter_of(name: &str, text: &str) -> bool {
    text.to_lowercase().starts_with(name) || text == name.to_uppercase()
}

fn editing(name: &str, held: Modifiers) -> Option<Vec<u8>> {
    let bytes: &[u8] = match name {
        "enter" => b"\r",
        "tab" if held.shift => return Some(b"\x1b[Z".to_vec()),
        "tab" => b"\t",
        "backspace" if held.control => b"\x08",
        "backspace" => b"\x7f",
        "escape" => b"\x1b",
        _ => return None,
    };
    Some(alt(held, bytes.to_vec()))
}

fn navigation(name: &str, held: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let code = modifier_code(held);
    let modified = code > 1;
    if let Some((_, letter)) = LETTERS.iter().find(|(key, _)| *key == name) {
        let sequence = if modified {
            format!("\x1b[1;{code}{letter}")
        } else if app_cursor {
            format!("\x1bO{letter}")
        } else {
            format!("\x1b[{letter}")
        };
        return Some(sequence.into_bytes());
    }
    if let Some((_, letter)) = FUNCTIONS.iter().find(|(key, _)| *key == name) {
        let sequence = if modified {
            format!("\x1b[1;{code}{letter}")
        } else {
            format!("\x1bO{letter}")
        };
        return Some(sequence.into_bytes());
    }
    let (_, number) = TILDES.iter().find(|(key, _)| *key == name)?;
    let sequence = if modified {
        format!("\x1b[{number};{code}~")
    } else {
        format!("\x1b[{number}~")
    };
    Some(sequence.into_bytes())
}

/// xterm's modifier parameter: 1, plus 1 for Shift, 2 for Alt and 4 for
/// Control.
fn modifier_code(held: Modifiers) -> u8 {
    1 + u8::from(held.shift) + 2 * u8::from(held.alt) + 4 * u8::from(held.control)
}

fn control(name: &str) -> Option<u8> {
    let mut chars = name.chars();
    if let (Some(letter @ 'a'..='z'), None) = (chars.next(), chars.next()) {
        return u8::try_from(letter).ok().map(|byte| byte - b'a' + 1);
    }
    CONTROLS
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, byte)| *byte)
}

/// A key as people write it, `enter`, `ctrl+c` or `shift+tab`: its name in
/// lower case and what is held with it. `None` for an unknown modifier.
#[must_use]
pub fn parse_key(spec: &str) -> Option<(String, Modifiers)> {
    let spec = spec.trim().to_lowercase();
    let (held, name) = match spec.strip_suffix("++") {
        Some(held) => (held, "+"),
        None => spec.rsplit_once('+').unwrap_or(("", spec.as_str())),
    };
    let mut modifiers = Modifiers::default();
    for part in held.split('+').filter(|part| !part.is_empty()) {
        match part {
            "ctrl" | "control" => modifiers.control = true,
            "alt" | "option" | "meta" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            _ => return None,
        }
    }
    (!name.is_empty()).then(|| (name.to_owned(), modifiers))
}

/// Alt sends Escape first, as Meta.
fn alt(held: Modifiers, mut bytes: Vec<u8>) -> Vec<u8> {
    if held.alt {
        bytes.insert(0, ESCAPE);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, text: Option<&str>, modifiers: Modifiers) -> Vec<u8> {
        let key = Key {
            name,
            text,
            modifiers,
        };
        encode(&key, false).unwrap_or_default()
    }

    const CONTROL: Modifiers = Modifiers {
        shift: false,
        alt: false,
        control: true,
    };
    const ALT: Modifiers = Modifiers {
        shift: false,
        alt: true,
        control: false,
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        alt: false,
        control: false,
    };

    #[test]
    fn text_is_typed_as_is() {
        let none = Modifiers::default();
        assert_eq!(key("a", Some("a"), none), b"a");
        assert_eq!(key("ş", Some("ş"), none), "ş".as_bytes());
        assert_eq!(key("a", Some("A"), SHIFT), b"A");
        assert_eq!(key("enter", None, none), b"\r");
        assert_eq!(key("backspace", None, none), b"\x7f");
    }

    #[test]
    fn control_makes_control_characters() {
        assert_eq!(key("c", Some("c"), CONTROL), [3]);
        assert_eq!(key("a", None, CONTROL), [1]);
        assert_eq!(key("[", None, CONTROL), [0x1b]);
        assert_eq!(key("space", None, CONTROL), [0]);
        assert!(
            encode(
                &Key {
                    modifiers: CONTROL,
                    ..Key::named("f13")
                },
                false
            )
            .is_none()
        );
    }

    #[test]
    fn alt_is_meta_unless_it_typed_a_character() {
        assert_eq!(key("b", Some("b"), ALT), b"\x1bb");
        assert_eq!(key("a", Some("å"), ALT), "å".as_bytes());
        let shifted = Modifiers { shift: true, ..ALT };
        assert_eq!(key("f", Some("F"), shifted), b"\x1bF");
        assert_eq!(key(">", Some(">"), shifted), b"\x1b>");
        assert_eq!(key("i", Some("İ"), shifted), "\x1bİ".as_bytes());
        assert_eq!(key("ı", Some("I"), shifted), b"\x1bI");
        assert_eq!(key("a", Some("Å"), shifted), "Å".as_bytes());
        assert_eq!(key("backspace", None, ALT), b"\x1b\x7f");
    }

    #[test]
    fn arrows_follow_the_cursor_mode_and_modifiers() {
        let up = Key::named("up");
        assert_eq!(encode(&up, false).unwrap(), b"\x1b[A");
        assert_eq!(encode(&up, true).unwrap(), b"\x1bOA");
        assert_eq!(key("left", None, CONTROL), b"\x1b[1;5D");
        assert_eq!(key("tab", None, SHIFT), b"\x1b[Z");
    }

    #[test]
    fn keys_are_read_as_people_write_them() {
        let control = |name: &str| Some((name.to_owned(), CONTROL));
        assert_eq!(parse_key("ctrl+c"), control("c"));
        assert_eq!(parse_key(" Ctrl+C "), control("c"));
        assert_eq!(
            parse_key("enter"),
            Some(("enter".to_owned(), Modifiers::default()))
        );
        assert_eq!(parse_key("shift+tab"), Some(("tab".to_owned(), SHIFT)));
        assert_eq!(parse_key("ctrl++"), control("+"));
        assert_eq!(parse_key("hyper+x"), None);
    }

    #[test]
    fn other_keys_send_their_sequences() {
        let none = Modifiers::default();
        assert_eq!(key("pageup", None, none), b"\x1b[5~");
        assert_eq!(key("delete", None, SHIFT), b"\x1b[3;2~");
        assert_eq!(key("f1", None, none), b"\x1bOP");
        assert_eq!(key("f12", None, none), b"\x1b[24~");
    }
}
