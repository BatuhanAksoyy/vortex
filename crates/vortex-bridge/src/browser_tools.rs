//! The tools that use the browser beside the chat.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::{
    browse::{Answer, Browse, Go, Question, Shot, View, WIDTHS},
    tab_tools,
    tools::tool,
};

pub(crate) const SITES: &str = "Pages on this machine (localhost) open freely; for any other \
    site Vortex asks the user first, and the call waits for the answer.";

pub(crate) fn list() -> Vec<Value> {
    let mut tools = page_tools();
    tools.extend(looking_tools());
    tools.extend(question_tools());
    tools.push(tab_tools::tool());
    tools
}

fn target() -> Value {
    json!({"type": "integer", "description": "The element's `ref` from the latest browser_snapshot"})
}

/// For going places and using what the page has.
fn page_tools() -> Vec<Value> {
    vec![
        tool(
            "browser_navigate",
            &format!(
                "Opens a URL in the browser panel beside the session, which the user sees, or goes `back`, `forward` or `reload`s; waits until the page has loaded. Give `url` or `go`. {SITES}"
            ),
            &json!({
                "url": {"type": "string", "description": "e.g. http://localhost:3000/login"},
                "go": {"type": "string", "enum": ["back", "forward", "reload"]},
            }),
            &[],
        ),
        tool(
            "browser_snapshot",
            "The open page as an outline of its accessibility tree: headings, text, and the controls, each with a `ref` to click or type into. Use it to read the page and before acting on it.",
            &json!({}),
            &[],
        ),
        tool(
            "browser_click",
            "Clicks an element of the page, as the user would with the mouse.",
            &json!({"ref": target()}),
            &["ref"],
        ),
        tool(
            "browser_type",
            "Replaces the text in a field of the page with `text`, as if typed, and presses Enter after it when `submit` is true.",
            &json!({"ref": target(), "text": {"type": "string"}, "submit": {"type": "boolean"}}),
            &["ref", "text"],
        ),
        tool(
            "browser_press_key",
            "Presses a key on the page: a character, or enter, tab, escape, backspace, delete, up, down, left, right, home, end, pageup, pagedown, space.",
            &json!({"key": {"type": "string"}}),
            &["key"],
        ),
        tool(
            "browser_choose",
            "For a field that is not typed into: picks `option` of a drop-down list (a `<select>`) by its label or value, or gives a file field `files`, paths inside the project folder. For a site off this machine the user is asked before a file goes to it.",
            &json!({
                "ref": target(),
                "option": {"type": "string"},
                "files": {"type": "array", "items": {"type": "string"}},
            }),
            &["ref"],
        ),
    ]
}

/// For seeing what the page looks like and does.
fn looking_tools() -> Vec<Value> {
    vec![
        tool(
            "browser_view",
            "Sets the size the page is laid out in, which the user sees too: `phone` (390 x 844, as a phone), `tablet` (820 x 1180), `laptop` (1280 x 800), `panel` (as large as the panel, the usual), or a `width` in pixels. For checking a page at more than one size.",
            &json!({
                "size": {"type": "string", "enum": ["phone", "tablet", "laptop", "panel"]},
                "width": {"type": "integer"},
            }),
            &[],
        ),
        tool(
            "browser_screenshot",
            "A picture of the part of the page in view; of one element with `ref`, or of the whole page, scrolled parts too, with `full`.",
            &json!({"ref": target(), "full": {"type": "boolean"}}),
            &[],
        ),
        tool(
            "browser_console",
            "What the page's scripts and failed requests wrote to the console since it loaded, newest last.",
            &json!({}),
            &[],
        ),
        tool(
            "browser_network",
            "The page's requests since it loaded, newest last: number, method, status, time and address. With `request`, a number from that list, its headers and the start of what came back.",
            &json!({"request": {"type": "integer"}}),
            &[],
        ),
        tool(
            "browser_evaluate",
            "Runs a JavaScript expression in the page and returns its value as JSON; a promise is awaited. For measuring and checking what the outline does not show, such as computed styles or sizes.",
            &json!({"expression": {"type": "string"}}),
            &["expression"],
        ),
    ]
}

/// For answering what the page asks the user.
fn question_tools() -> [Value; 2] {
    [
        tool(
            "browser_questions",
            "What the page waits on the user for: a dialog (alert, confirm, prompt, or leaving the page), the chooser for a Bluetooth, USB, HID or serial device with the devices found, or a request to use the camera, microphone, location, notifications or MIDI. A call that sets one off returns as soon as it is asked.",
            &json!({}),
            &[],
        ),
        tool(
            "browser_answer",
            "Answers a question from browser_questions for the user. `accept` false dismisses a dialog, cancels the chooser, or blocks the request. A prompt takes `text`; a chooser takes `device`, an id or a name from the list. A permission answered here holds for that request only.",
            &json!({
                "question": {"type": "string", "enum": ["dialog", "device", "permission"]},
                "accept": {"type": "boolean"},
                "text": {"type": "string"},
                "device": {"type": "string"},
            }),
            &["question", "accept"],
        ),
    ]
}

/// The browser call `name` makes with `arguments`, or what is wrong with it.
pub(crate) fn parse(name: &str, arguments: &Value) -> Result<Browse, String> {
    let given = Given(arguments);
    Ok(match name {
        "browser_navigate" => return navigate(given),
        "browser_snapshot" => Browse::Snapshot,
        "browser_click" => Browse::Click {
            target: given.target()?,
        },
        "browser_type" => Browse::Type {
            target: given.target()?,
            text: given.text("text")?,
            submit: arguments["submit"].as_bool().unwrap_or(false),
        },
        "browser_press_key" => Browse::PressKey {
            key: given.text("key")?,
        },
        "browser_choose" => return choose(given),
        "browser_questions" => Browse::Questions,
        "browser_answer" => Browse::Answer(answer(arguments)?),
        "browser_tabs" => Browse::Tabs(tab_tools::parse(arguments)?),
        _ => return looking(name, given),
    })
}

fn looking(name: &str, given: Given) -> Result<Browse, String> {
    Ok(match name {
        "browser_view" => Browse::View(view(given)?),
        "browser_screenshot" => Browse::Screenshot(match &given.0["ref"] {
            Value::Null if given.0["full"] == true => Shot::Whole,
            Value::Null => Shot::InView,
            _ => Shot::Element(given.target()?),
        }),
        "browser_console" => Browse::Console,
        "browser_network" => Browse::Network {
            request: match &given.0["request"] {
                Value::Null => None,
                _ => Some(given.count("request")?),
            },
        },
        "browser_evaluate" => Browse::Evaluate {
            expression: given.text("expression")?,
        },
        _ => return Err(format!("There is no tool named {name}")),
    })
}

/// A call's arguments.
#[derive(Clone, Copy)]
struct Given<'a>(&'a Value);

impl Given<'_> {
    fn text(self, key: &str) -> Result<String, String> {
        let value = self.0[key].as_str().map(str::to_owned);
        value.ok_or_else(|| format!("`{key}` must be a string"))
    }

    fn target(self) -> Result<i64, String> {
        let value = self.0["ref"].as_i64();
        value.ok_or_else(|| "`ref` must be a number from browser_snapshot".to_owned())
    }

    fn count(self, key: &str) -> Result<usize, String> {
        let value = self.0[key].as_u64().and_then(|it| usize::try_from(it).ok());
        value.ok_or_else(|| format!("`{key}` must be a number"))
    }
}

fn navigate(given: Given) -> Result<Browse, String> {
    let go = match given.0["go"].as_str() {
        None => {
            let url = given.text("url");
            let url = url.map_err(|_| "Give a `url`, or `go`: back, forward or reload".to_owned());
            return Ok(Browse::Navigate { url: url? });
        }
        Some("back") => Go::Back,
        Some("forward") => Go::Forward,
        Some("reload") => Go::Reload,
        Some(_) => return Err("`go` must be back, forward or reload".to_owned()),
    };
    Ok(Browse::Go(go))
}

fn view(given: Given) -> Result<View, String> {
    Ok(match given.0["size"].as_str() {
        Some("phone") => View::Phone,
        Some("tablet") => View::Tablet,
        Some("laptop") => View::Laptop,
        Some("panel") => View::Panel,
        Some(_) => return Err("`size` must be phone, tablet, laptop or panel".to_owned()),
        None => {
            let width = given.count("width")?;
            let width = u32::try_from(width).ok();
            let width = width.filter(|width| WIDTHS.contains(width));
            View::Width(
                width.ok_or_else(|| {
                    format!("`width` must be {} to {}", WIDTHS.start(), WIDTHS.end())
                })?,
            )
        }
    })
}

fn choose(given: Given) -> Result<Browse, String> {
    let target = given.target()?;
    if let Some(option) = given.0["option"].as_str() {
        let option = option.to_owned();
        return Ok(Browse::Choose { target, option });
    }
    let files = given.0["files"].as_array();
    let files = files.map(|files| files.iter().map(|file| file.as_str().map(PathBuf::from)));
    let files: Option<Vec<PathBuf>> = files.and_then(Iterator::collect);
    match files.filter(|files| !files.is_empty()) {
        Some(files) => Ok(Browse::Upload { target, files }),
        None => Err("Give the `option` to pick, or `files`, a list of paths".to_owned()),
    }
}

fn answer(arguments: &Value) -> Result<Answer, String> {
    let question = match arguments["question"].as_str() {
        Some("dialog") => Question::Dialog,
        Some("device") => Question::Device,
        Some("permission") => Question::Permission,
        _ => return Err("`question` must be dialog, device or permission".to_owned()),
    };
    let accept = arguments["accept"].as_bool();
    let accept = accept.ok_or_else(|| "`accept` must be true or false".to_owned())?;
    let optional = |key: &str| arguments[key].as_str().map(str::to_owned);
    Ok(Answer {
        question,
        accept,
        text: optional("text"),
        device: optional("device"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_arguments_are_explained() {
        let typed = parse("browser_type", &json!({"ref": 3, "text": "hi"}));
        let expected = Browse::Type {
            target: 3,
            text: "hi".into(),
            submit: false,
        };
        assert_eq!(typed, Ok(expected));
        let paired = parse(
            "browser_answer",
            &json!({"question": "device", "accept": true, "device": "Vortex Heart"}),
        );
        let Ok(Browse::Answer(paired)) = paired else {
            panic!("not an answer");
        };
        assert_eq!(
            (paired.question, paired.device.as_deref()),
            (Question::Device, Some("Vortex Heart"))
        );
        let wrong = parse(
            "browser_answer",
            &json!({"question": "file", "accept": true}),
        )
        .unwrap_err();
        assert!(wrong.contains("`question`"), "{wrong}");
        let wrong = parse("browser_click", &json!({"ref": "e3"})).unwrap_err();
        assert!(wrong.contains("`ref`"), "{wrong}");
    }

    #[test]
    fn a_page_is_gone_to_by_address_or_by_its_history() {
        let to = |arguments| parse("browser_navigate", &arguments);
        let url = "http://localhost/".to_owned();
        assert_eq!(to(json!({"url": url})), Ok(Browse::Navigate { url }));
        assert_eq!(to(json!({"go": "back"})), Ok(Browse::Go(Go::Back)));
        assert!(to(json!({})).unwrap_err().contains("`url`"));
        assert!(to(json!({"go": "up"})).is_err());
    }

    #[test]
    fn a_page_is_seen_in_sizes_and_pictured_in_parts() {
        let view = |arguments| parse("browser_view", &arguments);
        assert_eq!(
            view(json!({"size": "phone"})),
            Ok(Browse::View(View::Phone))
        );
        assert_eq!(
            view(json!({"width": 600})),
            Ok(Browse::View(View::Width(600)))
        );
        assert!(view(json!({"width": 5})).unwrap_err().contains("200"));
        assert!(view(json!({})).is_err());
        let shot = |arguments| parse("browser_screenshot", &arguments);
        assert_eq!(shot(json!({})), Ok(Browse::Screenshot(Shot::InView)));
        assert_eq!(
            shot(json!({"full": true})),
            Ok(Browse::Screenshot(Shot::Whole))
        );
        assert_eq!(
            shot(json!({"ref": 4})),
            Ok(Browse::Screenshot(Shot::Element(4)))
        );
    }

    #[test]
    fn a_field_takes_an_option_or_files() {
        let choose = |arguments| parse("browser_choose", &arguments);
        let expected = Browse::Choose {
            target: 3,
            option: "Red".into(),
        };
        assert_eq!(choose(json!({"ref": 3, "option": "Red"})), Ok(expected));
        let expected = Browse::Upload {
            target: 3,
            files: vec!["a.png".into()],
        };
        assert_eq!(choose(json!({"ref": 3, "files": ["a.png"]})), Ok(expected));
        assert!(choose(json!({"ref": 3})).unwrap_err().contains("`option`"));
        assert!(choose(json!({"ref": 3, "files": []})).is_err());
    }
}
