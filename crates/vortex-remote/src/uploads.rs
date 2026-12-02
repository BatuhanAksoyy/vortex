//! Files a phone attaches to a message: they come in pieces the relay lets
//! through, are put together here, and wait for the message that sends
//! them. Nothing about them is trusted: names lose any path, sizes and
//! counts are capped, and pieces that do not fit what came before are
//! refused.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::pictures::{self, PIECE};

/// The most a file a phone attaches may be.
pub const MAX_FILE: usize = 10 * 1024 * 1024;
/// The most of all the files held at once, put together or not.
pub const MAX_HELD: usize = 25 * 1024 * 1024;
/// The most files held at once, and so sent with one message.
pub const MAX_FILES: usize = 10;
/// The longest name a file keeps, in characters.
const MAX_NAME: usize = 120;
/// The longest id a phone may give an upload.
const MAX_ID: usize = 64;

/// One piece of a file, as `FromPhone::Attach` carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub session: String,
    pub upload: String,
    pub name: String,
    pub media_type: String,
    pub part: u32,
    pub parts: u32,
    /// The piece's bytes, base64.
    pub data: String,
}

/// A file put together, ready to go with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    /// Safe as a file name: no path, no control characters.
    pub name: String,
    pub media_type: String,
    pub data: Vec<u8>,
}

impl Upload {
    /// Whether it goes to the agent as a picture rather than as a file.
    #[must_use]
    pub fn is_picture(&self) -> bool {
        pictures::allowed(&self.media_type) && self.data.len() <= pictures::MAX_PICTURE
    }

    /// Writes it under `root`, in a folder of its own named by `id` so two
    /// files of one name do not meet, and says where.
    ///
    /// # Errors
    /// When the folder or the file cannot be written.
    pub fn save(&self, root: &Path, id: &str) -> std::io::Result<PathBuf> {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(&self.name);
        std::fs::write(&path, &self.data)?;
        Ok(path)
    }
}

#[derive(Debug)]
struct Partial {
    session: String,
    name: String,
    media_type: String,
    got: Vec<Option<Vec<u8>>>,
    bytes: usize,
}

impl Partial {
    fn whole(&self) -> bool {
        self.got.iter().all(Option::is_some)
    }
}

/// The uploads a phone started, by the id it gave each.
#[derive(Debug, Default)]
pub struct Uploads {
    held: HashMap<String, Partial>,
}

impl Uploads {
    /// Takes in a piece.
    ///
    /// # Errors
    /// Why the piece is refused; the upload it belongs to is then dropped.
    pub fn receive(&mut self, piece: &Piece) -> Result<(), String> {
        let taken = self.take_in(piece);
        if taken.is_err() {
            self.held.remove(&piece.upload);
        }
        taken
    }

    fn take_in(&mut self, piece: &Piece) -> Result<(), String> {
        let data = bytes_of(piece)?;
        if !self.held.contains_key(&piece.upload) {
            self.start(piece)?;
        }
        let held: usize = self.held.values().map(|partial| partial.bytes).sum();
        let partial = self
            .held
            .get_mut(&piece.upload)
            .ok_or_else(|| "The attachment was lost.".to_owned())?;
        let fits = partial.session == piece.session
            && partial.got.len() == piece.parts as usize
            && partial.media_type == piece.media_type;
        let slot = partial
            .got
            .get_mut(piece.part as usize)
            .filter(|slot| fits && slot.is_none())
            .ok_or_else(|| "A piece of the attachment came twice or out of place.".to_owned())?;
        if partial.bytes + data.len() > MAX_FILE || held + data.len() > MAX_HELD {
            return Err(too_big(&partial.name));
        }
        partial.bytes += data.len();
        *slot = Some(data);
        Ok(())
    }

    fn start(&mut self, piece: &Piece) -> Result<(), String> {
        if self.held.len() >= MAX_FILES {
            return Err(format!(
                "At most {MAX_FILES} files can be attached at once."
            ));
        }
        self.held.insert(
            piece.upload.clone(),
            Partial {
                session: piece.session.clone(),
                name: safe_name(&piece.name),
                media_type: piece.media_type.clone(),
                got: vec![None; piece.parts as usize],
                bytes: 0,
            },
        );
        Ok(())
    }

    /// The files `ids` name for a message to `session`, in that order, which
    /// are then no longer held. Uploads the message does not name are kept.
    ///
    /// # Errors
    /// When one of them is not here whole, or is another session's; none
    /// are taken then.
    pub fn take(&mut self, session: &str, ids: &[String]) -> Result<Vec<Upload>, String> {
        if ids.len() > MAX_FILES {
            return Err(format!("At most {MAX_FILES} files go with a message."));
        }
        let ready = ids.iter().all(|id| {
            self.held
                .get(id)
                .is_some_and(|partial| partial.session == session && partial.whole())
        });
        if !ready {
            for id in ids {
                self.held.remove(id);
            }
            return Err("An attachment did not arrive whole. Attach it again.".to_owned());
        }
        Ok(ids
            .iter()
            .filter_map(|id| self.held.remove(id))
            .map(|partial| Upload {
                name: partial.name,
                media_type: partial.media_type,
                data: partial.got.into_iter().flatten().flatten().collect(),
            })
            .collect())
    }

    /// Drops every upload, as when the phone goes.
    pub fn clear(&mut self) {
        self.held.clear();
    }
}

/// The bytes of a piece that may be one: a valid id, base64, no bigger than
/// a piece, of a file no bigger than one may be.
fn bytes_of(piece: &Piece) -> Result<Vec<u8>, String> {
    if !valid_id(&piece.upload) {
        return Err("That attachment's id is not one Vortex takes.".to_owned());
    }
    let data = STANDARD
        .decode(piece.data.as_bytes())
        .map_err(|_| "A piece of the attachment was damaged.".to_owned())?;
    let most = u32::try_from(MAX_FILE.div_ceil(PIECE)).unwrap_or(u32::MAX);
    if data.len() > PIECE || piece.parts == 0 || piece.parts > most {
        return Err(too_big(&piece.name));
    }
    Ok(data)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn too_big(name: &str) -> String {
    let name = safe_name(name);
    format!(
        "{name} is too big to attach from the phone: up to {} MB a file, {} MB at once.",
        MAX_FILE / (1024 * 1024),
        MAX_HELD / (1024 * 1024)
    )
}

/// The last part of `name` with no path, nothing that is not printable and
/// no name a folder has; `file` when nothing is left.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !c.is_control() && *c != ':')
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim().trim_start_matches('.').trim();
    if clean.is_empty() {
        "file".to_owned()
    } else {
        clean.to_owned()
    }
}

#[cfg(test)]
mod tests;
