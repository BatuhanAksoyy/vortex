//! What an agent asks of the browser beside its chat.

use std::{ops::RangeInclusive, path::PathBuf};

use crate::tab_tools::Tabs;

/// The widths a page can be laid out in.
pub const WIDTHS: RangeInclusive<u32> = 200..=4000;

/// What an agent asks of the browser beside its chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Browse {
    Navigate {
        url: String,
    },
    Go(Go),
    /// The size the page is laid out in.
    View(View),
    Snapshot,
    /// `target` is a `ref` the last snapshot gave.
    Click {
        target: i64,
    },
    Type {
        target: i64,
        text: String,
        submit: bool,
    },
    PressKey {
        key: String,
    },
    /// Picks the option of a list by its label or its value.
    Choose {
        target: i64,
        option: String,
    },
    /// Hands files to a field that takes them, once the user agrees.
    Upload {
        target: i64,
        files: Vec<PathBuf>,
    },
    Screenshot(Shot),
    Console,
    /// The page's requests, or the one of this number with what came back.
    Network {
        request: Option<usize>,
    },
    Evaluate {
        expression: String,
    },
    /// What the page waits on the user for.
    Questions,
    Answer(Answer),
    Tabs(Tabs),
}

/// The agent's answer to a question the page asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub question: Question,
    pub accept: bool,
    /// A prompt's text.
    pub text: Option<String>,
    /// The device to pair or connect to, by id or name.
    pub device: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    Dialog,
    Device,
    Permission,
}

/// Where to go without an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Back,
    Forward,
    Reload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// As large as the panel.
    Panel,
    Phone,
    Tablet,
    Laptop,
    Width(u32),
}

/// What a picture is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    InView,
    Whole,
    /// A `ref` the last snapshot gave.
    Element(i64),
}
