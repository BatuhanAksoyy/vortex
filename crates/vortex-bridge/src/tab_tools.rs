//! The tool that manages the browser's tabs; every other browser tool works
//! on the tab that is open.

use serde_json::{Value, json};

use crate::{browser_tools::SITES, tools::tool as make};

/// What the agent does with the browser's tabs; every other call is for the
/// tab that is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tabs {
    pub action: TabAction,
    /// The tab's number, from `list`; `select` and `close` take it.
    pub tab: Option<u32>,
    /// Where `open` goes.
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAction {
    List,
    Open,
    Select,
    Close,
}

pub(crate) fn tool() -> Value {
    make(
        "browser_tabs",
        &format!(
            "The browser's tabs. `list` shows them with their numbers, which one the user sees (`open`) and which is yours; `open` makes a new tab, at `url` when given, and switches to it; `select` switches to tab `tab`; `close` closes `tab`, or the open one. Every other browser tool works on your tab: the one you opened or selected last, wherever the user looks meanwhile (the list marks it `yours`). {SITES}"
        ),
        &json!({
            "action": {"type": "string", "enum": ["list", "open", "select", "close"]},
            "tab": {"type": "integer", "description": "A tab's number from the list"},
            "url": {"type": "string", "description": "Where a new tab goes"},
        }),
        &["action"],
    )
}

pub(crate) fn parse(arguments: &Value) -> Result<Tabs, String> {
    let action = match arguments["action"].as_str() {
        Some("list") => TabAction::List,
        Some("open") => TabAction::Open,
        Some("select") => TabAction::Select,
        Some("close") => TabAction::Close,
        _ => return Err("`action` must be list, open, select or close".to_owned()),
    };
    let tab = match &arguments["tab"] {
        Value::Null => None,
        number => Some(
            number
                .as_u64()
                .and_then(|number| u32::try_from(number).ok())
                .ok_or_else(|| "`tab` must be a number from the list".to_owned())?,
        ),
    };
    if action == TabAction::Select && tab.is_none() {
        return Err("`select` needs the `tab` to switch to".to_owned());
    }
    let url = arguments["url"].as_str().map(str::to_owned);
    Ok(Tabs { action, tab, url })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        browse::Browse,
        tools::{Request, parse as parse_call},
    };

    #[test]
    fn the_tabs_tool_takes_an_action_and_a_tab() {
        let call = parse_call("browser_tabs", &json!({"action": "select", "tab": 2})).unwrap();
        let Request::Browse(Browse::Tabs(tabs)) = call else {
            panic!("not the tabs tool");
        };
        assert_eq!((tabs.action, tabs.tab), (TabAction::Select, Some(2)));
        assert!(parse_call("browser_tabs", &json!({"action": "select"})).is_err());
        assert!(parse_call("browser_tabs", &json!({"action": "pin"})).is_err());
        assert!(parse_call("browser_tabs", &json!({"action": "close", "tab": "one"})).is_err());
    }
}
