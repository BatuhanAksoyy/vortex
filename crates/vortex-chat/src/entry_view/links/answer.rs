//! What the agent wrote, with the files it names made to open. Agents write
//! most paths as code, which is no link; one that is a file of the project
//! becomes one. A picture of the project's shows under the text, as a tool's
//! does, and any picture leaves its name in the text: drawn there, one that
//! is on the web or missing would be an empty space.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui_kit::SharedString;
use vortex_agent::Picture;

use super::target::{FileLink, LinkTarget, link_target};
use crate::{
    attachment::{self, Attachment},
    transcript::EntryId,
};

/// A text as the chat shows it.
#[derive(Default)]
pub(crate) struct Answer {
    pub(crate) text: SharedString,
    pub(crate) pictures: Vec<Picture>,
    /// The files it names that are there, as it names them.
    pub(crate) files: Vec<String>,
}

/// The texts read so far. The files they name are looked for once, until a
/// turn ends and may have made or removed some.
#[derive(Default)]
pub(crate) struct Answers {
    /// Each with the length of what it was read from, as a text only grows.
    read: RefCell<HashMap<EntryId, (usize, Rc<Answer>)>>,
    /// Where the file a link names is, if it is there.
    files: RefCell<HashMap<FileLink, Option<PathBuf>>>,
    pictures: RefCell<HashMap<PathBuf, Option<Picture>>>,
}

impl Answers {
    pub(crate) fn of(&self, id: EntryId, text: &str, root: &Path) -> Rc<Answer> {
        if let Some((len, answer)) = self.read.borrow().get(&id)
            && *len == text.len()
        {
            return answer.clone();
        }
        let mut pictures = Vec::new();
        let linked = with_links(text, &|link| self.file(link, root), &mut |path| {
            pictures.extend(self.picture(path));
        });
        let files = files_in(&linked, &|link| {
            self.file(link, root).filter(|file| file.starts_with(root))
        });
        let answer = Rc::new(Answer {
            text: linked.into(),
            pictures,
            files,
        });
        let kept = (text.len(), answer.clone());
        self.read.borrow_mut().insert(id, kept);
        answer
    }

    fn file(&self, link: &FileLink, root: &Path) -> Option<PathBuf> {
        let mut files = self.files.borrow_mut();
        let find = || Some(link.under(root).0).filter(|path| path.is_file());
        files.entry(link.clone()).or_insert_with(find).clone()
    }

    pub(crate) fn forget(&self) {
        self.read.borrow_mut().clear();
        self.files.borrow_mut().clear();
        self.pictures.borrow_mut().clear();
    }

    fn picture(&self, path: &Path) -> Option<Picture> {
        let mut pictures = self.pictures.borrow_mut();
        let picture =
            pictures
                .entry(path.to_owned())
                .or_insert_with(|| match attachment::load(path) {
                    Attachment::Picture { picture, .. } => Some(picture),
                    _ => None,
                });
        picture.clone()
    }
}

/// `text` with its code that names a file turned into a link to it, and its
/// pictures into links by their names. `find` says where a link's file is,
/// if it is there, and `pictured` is told of each picture that is.
fn with_links(
    text: &str,
    find: &impl Fn(&FileLink) -> Option<PathBuf>,
    pictured: &mut impl FnMut(&Path),
) -> String {
    let mut linked = String::with_capacity(text.len());
    let mut fence = None;
    for line in text.split_inclusive('\n') {
        let opens = fence_of(line);
        if fence.is_some() || opens.is_some() {
            linked.push_str(line);
            fence = match (fence, opens) {
                (Some(open), Some(mark)) if closes(line, open, mark) => None,
                (None, opened) => opened,
                (open, _) => open,
            };
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find(['`', '[', '!']) {
            linked.push_str(&rest[..at]);
            rest = &rest[at..];
            let (written, taken) = span(rest, find, pictured);
            linked.push_str(&written);
            rest = &rest[taken..];
        }
        linked.push_str(rest);
    }
    linked
}

/// The characters that open or close a block of code, and how many.
fn fence_of(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = line.chars().take_while(|c| *c == mark).count();
    (count >= 3).then_some((mark, count))
}

fn closes(line: &str, open: (char, usize), mark: (char, usize)) -> bool {
    open.0 == mark.0 && mark.1 >= open.1 && line.trim().chars().all(|c| c == mark.0)
}

/// What the code, link or picture that `rest` starts with is written as, and
/// how much of `rest` that is; its first character when it is none of them.
fn span(
    rest: &str,
    find: &impl Fn(&FileLink) -> Option<PathBuf>,
    pictured: &mut impl FnMut(&Path),
) -> (String, usize) {
    let as_is = |len: usize| (rest[..len].to_owned(), len);
    if rest.starts_with('`') {
        let ticks = rest.chars().take_while(|c| *c == '`').count();
        let Some(end) = rest[ticks..].find(&rest[..ticks]) else {
            return as_is(ticks);
        };
        let (code, len) = (&rest[ticks..ticks + end], ticks * 2 + end);
        let file = named_file(code)
            .filter(|_| ticks == 1)
            .and_then(|link| find(&link));
        return match file {
            Some(_) => {
                let target = escaped(code).replace('\\', r"\\");
                (format!("[`{code}`](<{target}>)"), len)
            }
            None => as_is(len),
        };
    }
    let picture = rest.starts_with('!');
    let Some((words, target, len)) = link(&rest[usize::from(picture)..]) else {
        return as_is(1);
    };
    if !picture {
        // Links do not nest, so a picture in one leaves only its name.
        return (format!("[{}]({target})", without_pictures(words)), len);
    }
    if let LinkTarget::File(link) = link_target(target)
        && let Some(path) = find(&link)
    {
        pictured(&path);
    }
    let name = if words.trim().is_empty() {
        target
    } else {
        words
    };
    (format!("[{name}]({target})"), len + 1)
}

/// The files the links of `linked`, as [`with_links`] leaves it, lead to: by
/// the code that names one, else by the link's target.
fn files_in(linked: &str, find: &impl Fn(&FileLink) -> Option<PathBuf>) -> Vec<String> {
    let mut files = Vec::new();
    let mut rest = linked;
    while let Some(at) = rest.find('[') {
        rest = &rest[at..];
        let Some((words, target, len)) = link(rest) else {
            rest = &rest[1..];
            continue;
        };
        let code = words.strip_prefix('`').and_then(|it| it.strip_suffix('`'));
        let code = code.filter(|_| target.starts_with('<'));
        let named = code.unwrap_or(target);
        if !files.iter().any(|file| file == named) && file_called(named, find).is_some() {
            files.push(named.to_owned());
        }
        rest = &rest[len..];
    }
    files
}

/// The file that code or a link's target calls `name`, where `find` says
/// that one is.
fn file_called(name: &str, find: &impl Fn(&FileLink) -> Option<PathBuf>) -> Option<PathBuf> {
    let file = |target: &str| match link_target(target) {
        LinkTarget::File(link) => find(&link),
        LinkTarget::Web | LinkTarget::Nothing => None,
    };
    file(name).or_else(|| file(&escaped(name)))
}

/// The file under `root` that a text calls `name`, if it is there.
pub(crate) fn find_file(name: &str, root: &Path) -> Option<PathBuf> {
    file_called(name, &|link| {
        Some(link.under(root).0).filter(|path| path.is_file())
    })
}

/// `words` with the names of the pictures in them in their place.
fn without_pictures(words: &str) -> String {
    let mut left = String::with_capacity(words.len());
    let mut rest = words;
    while let Some((before, after)) = rest.split_once('!') {
        left.push_str(before);
        rest = after;
        if let Some((name, _, len)) = link(after) {
            left.push_str(name);
            rest = &after[len..];
        } else {
            left.push('!');
        }
    }
    left.push_str(rest);
    left
}

/// The words and target of the link `rest` starts with, and its length.
fn link(rest: &str) -> Option<(&str, &str, usize)> {
    let mut depth = 0_usize;
    let end = rest.char_indices().find_map(|(at, c)| {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        (depth == 0).then_some(at)
    })?;
    let target = rest[end + 1..].strip_prefix('(')?;
    let close = target.find(')')?;
    Some((&rest[1..end], &target[..close], end + close + 3))
}

/// The file `code` names, when it could be the name of one.
fn named_file(code: &str) -> Option<FileLink> {
    let odd = |c: char| c.is_whitespace() || "*?{}<>|\"'()[]=;,$&`".contains(c);
    let named = code.contains(['/', '\\', '.']) && !code.starts_with('-') && !code.contains(odd);
    if !named || code.len() > 300 {
        return None;
    }
    match link_target(&escaped(code)) {
        LinkTarget::File(link) => Some(link),
        LinkTarget::Web | LinkTarget::Nothing => None,
    }
}

/// `path` as a link's target, in which `%` starts a code.
fn escaped(path: &str) -> String {
    path.replace('%', "%25")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as shown where `src/a.js` and `logo.png` are files, and the
    /// pictures under it.
    fn shown(text: &str) -> (String, Vec<String>) {
        let mut found = Vec::new();
        let find = |link: &FileLink| {
            let (path, _) = link.under(Path::new(""));
            let files = ["src/a.js", "logo.png", r"old\.env"];
            let there = files.iter().any(|file| path == Path::new(file));
            there.then_some(path)
        };
        let mut pictured = |path: &Path| found.push(path.display().to_string());
        let text = with_links(text, &find, &mut pictured);
        (text, found)
    }

    fn unchanged(text: &str) {
        assert_eq!(shown(text), (text.to_owned(), Vec::new()));
    }

    #[test]
    fn code_that_names_a_file_opens_it() {
        assert_eq!(shown("See `src/a.js`.").0, "See [`src/a.js`](<src/a.js>).");
        let (text, _) = shown("`src/a.js:3` and `src/a.js:3:12`\n");
        assert_eq!(
            text,
            "[`src/a.js:3`](<src/a.js:3>) and [`src/a.js:3:12`](<src/a.js:3:12>)\n"
        );
        assert_eq!(shown(r"`old\.env`").0, r"[`old\.env`](<old\\.env>)");
    }

    #[test]
    fn other_code_stays_as_it_is() {
        unchanged("`src/gone.js` and `npm test` and `` `src/a.js` ``");
        unchanged("[`src/a.js`](src/a.js) is a link already");
        unchanged("```sh\ncat `src/a.js`\n~~~\n`src/a.js`\n```\n");
        unchanged("an open ` tick, [ and !");
        assert!(shown("```\nx\n```\n`src/a.js`").0.ends_with("(<src/a.js>)"));
    }

    #[test]
    fn a_picture_leaves_its_name_and_shows_if_it_is_here() {
        let (text, pictures) = shown("New: ![new logo](logo.png) Bye.");
        assert_eq!(text, "New: [new logo](logo.png) Bye.");
        assert_eq!(pictures, ["logo.png"]);
        let (text, pictures) = shown("![](https://example.com/a.png)");
        assert_eq!(
            text,
            "[https://example.com/a.png](https://example.com/a.png)"
        );
        assert_eq!(pictures, [""; 0]);
        let (text, _) = shown("[![build](https://example.com/b.svg)](https://example.com)");
        assert_eq!(text, "[build](https://example.com)");
        unchanged("[so be it! really](https://example.com)");
    }
}
