//! What a page copies by itself, as a "Copy" button does. A browser without
//! a window keeps it to itself, so the page's script tells Vortex.

use serde_json::Value;

use crate::event::PageEvent;

pub(crate) const SOURCE: &str = include_str!("clipboard.js");
pub(crate) const BINDING: &str = "vortexCopied";

/// The text in a call of the binding, if it is this one's.
pub(crate) fn parse(params: &Value) -> Option<PageEvent> {
    (params["name"] == BINDING)
        .then(|| params["payload"].as_str())
        .flatten()
        .map(|text| PageEvent::Copied(text.to_owned()))
}

#[cfg(test)]
mod installed;
