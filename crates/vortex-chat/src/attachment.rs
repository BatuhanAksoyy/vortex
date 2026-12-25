//! What can go with a message, what its card says, and the message it all
//! makes.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::*;
use gpui_kit::{
    assets::IconName as Lucide,
    component::{Icon, IconName, attachment::AttachmentMedia},
};
use vortex_agent::{Message, Picture};

use crate::pictures;

/// The largest picture sent as one; a larger one goes as a file, which the
/// agent reads itself.
const MAX_PICTURE_BYTES: u64 = 5 * 1024 * 1024;

/// How much of a text its tooltip shows.
const MAX_TIP: usize = 300;
/// How much of a paste's first line its card shows.
const MAX_FIRST_LINE: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attachment {
    Picture {
        name: String,
        picture: Picture,
    },
    File(PathBuf),
    /// Text that goes after the message's own.
    Note {
        title: String,
        text: String,
    },
    /// Lines of a file, a terminal or a search, which go after it with where
    /// they are from.
    Lines {
        title: String,
        text: String,
    },
    /// A long text pasted into the box, which also goes after it.
    Pasted(String),
}

/// Text of somewhere in Vortex to put with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    /// What its card says.
    pub title: String,
    /// What the agent reads before the text.
    pub from: String,
    pub text: String,
}

impl Attachment {
    /// The lines `from` to `to` of `file`, counted from 1, which say `text`.
    pub(crate) fn lines(file: &str, [from, to]: [usize; 2], text: &str) -> Self {
        let name = file.rsplit('/').next().unwrap_or(file);
        let (short, long) = if from == to {
            (format!("{from}"), format!("line {from}"))
        } else {
            (format!("{from}-{to}"), format!("lines {from}-{to}"))
        };
        let (title, from) = (format!("{name}:{short}"), format!("From {file}, {long}"));
        Self::quote(&Quote {
            title,
            from,
            text: text.to_owned(),
        })
    }

    pub(crate) fn quote(quote: &Quote) -> Self {
        // Longer than any fence in the text, so none ends it early.
        let mut fence = "```".to_owned();
        while quote.text.contains(&fence) {
            fence.push('`');
        }
        let text = quote.text.trim_end_matches(['\r', '\n']);
        Self::Lines {
            title: quote.title.clone(),
            text: format!("{}:\n{fence}\n{text}\n{fence}", quote.from),
        }
    }

    pub(crate) fn title(&self) -> String {
        match self {
            Self::Picture { name, .. } => name.clone(),
            Self::File(path) => file_name(path),
            Self::Note { title, .. } | Self::Lines { title, .. } => title.clone(),
            Self::Pasted(text) => format!("Pasted text, {}", extent(text)),
        }
    }

    /// The line under the title.
    pub(crate) fn description(&self) -> Option<String> {
        let Self::Pasted(text) = self else {
            return None;
        };
        let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
        Some(line.chars().take(MAX_FIRST_LINE).collect())
    }

    pub(crate) fn tip(&self) -> String {
        match self {
            Self::Picture { name, .. } => name.clone(),
            Self::File(path) => path.display().to_string(),
            Self::Note { text, .. } | Self::Lines { text, .. } => {
                text.chars().take(MAX_TIP).collect()
            }
            Self::Pasted(_) => "Open to read or edit".into(),
        }
    }

    pub(crate) fn media(&self) -> AttachmentMedia {
        let icon = match self {
            Self::Picture { picture, .. } => match pictures::source(picture) {
                Some(source) => return AttachmentMedia::new().src(source),
                None => Icon::new(Lucide::Image),
            },
            Self::File(_) => Icon::new(IconName::File),
            Self::Note { .. } => Icon::new(Lucide::Globe),
            Self::Lines { .. } | Self::Pasted(_) => Icon::new(Lucide::FileText),
        };
        AttachmentMedia::new().child(icon)
    }
}

/// How long `text` is, by its lines, or its characters when it is one.
#[must_use]
pub fn extent(text: &str) -> String {
    match text.lines().count() {
        0 | 1 => format!("{} characters", grouped(text.chars().count())),
        lines => format!("{} lines", grouped(lines)),
    }
}

/// `count` with its thousands set apart.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The message `text` and `attachments` make.
pub(crate) fn message(text: String, attachments: &[Attachment]) -> Message {
    let mut message = Message::from(text);
    for attachment in attachments {
        match attachment {
            Attachment::Picture { picture, .. } => message.pictures.push(picture.clone()),
            Attachment::File(path) => message.files.push(path.clone()),
            Attachment::Note { text, .. }
            | Attachment::Lines { text, .. }
            | Attachment::Pasted(text) => {
                if !message.text.is_empty() {
                    message.text.push_str("\n\n");
                }
                message.text.push_str(text);
            }
        }
    }
    message
}

/// A picture the model can see, by its extension, unless it is too large
/// to send; anything else is named for the agent to read.
pub(crate) fn load(path: &Path) -> Attachment {
    let media_type = path
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(|extension| match extension.to_ascii_lowercase().as_str() {
            "png" => Some("image/png"),
            "jpg" | "jpeg" => Some("image/jpeg"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            _ => None,
        });
    let small = std::fs::metadata(path).is_ok_and(|meta| meta.len() <= MAX_PICTURE_BYTES);
    let data = media_type
        .filter(|_| small)
        .and_then(|_| std::fs::read(path).ok());
    match (media_type, data) {
        (Some(media_type), Some(data)) => Attachment::Picture {
            name: file_name(path),
            picture: Picture {
                media_type: media_type.to_owned(),
                data: data.into(),
            },
        },
        _ => Attachment::File(path.to_owned()),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_is_told_by_its_length_and_first_line() {
        let log = format!("\n  Building vortex\n{}", "warning\n".repeat(2998));
        let pasted = Attachment::Pasted(log);
        assert_eq!(pasted.title(), "Pasted text, 3,000 lines");
        assert_eq!(pasted.description().as_deref(), Some("Building vortex"));
        let line = Attachment::Pasted("x".repeat(12_000));
        assert_eq!(line.title(), "Pasted text, 12,000 characters");
    }

    #[test]
    fn notes_follow_the_text() {
        let note = |text: &str| Attachment::Note {
            title: "note".into(),
            text: text.into(),
        };
        let message = message("Fix this".into(), &[note("a"), note("b")]);
        assert_eq!(message.text, "Fix this\n\na\n\nb");
    }

    #[test]
    fn lines_of_a_file_say_where_they_are_from() {
        let lines = Attachment::lines("src/a.md", [3, 4], "```\nx\n");
        assert_eq!(lines.title(), "a.md:3-4");
        let message = message("Why?".into(), &[lines]);
        assert_eq!(
            message.text,
            "Why?\n\nFrom src/a.md, lines 3-4:\n````\n```\nx\n````"
        );
        assert_eq!(Attachment::lines("a", [3, 3], "x").title(), "a:3");
    }

    #[test]
    fn small_pictures_go_by_contents_and_other_files_by_name() {
        let dir = std::env::temp_dir().join(format!("vortex-attach-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let picture = dir.join("shot.PNG");
        let note = dir.join("note.txt");
        let _ = std::fs::write(&picture, b"\x89PNG");
        let _ = std::fs::write(&note, b"hi");
        assert!(matches!(
            load(&picture),
            Attachment::Picture { name, picture } if name == "shot.PNG" && picture.media_type == "image/png"
        ));
        assert_eq!(load(&note), Attachment::File(note.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
