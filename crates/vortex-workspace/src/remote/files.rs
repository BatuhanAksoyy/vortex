//! A file of the project, read on the phone: what the agent wrote there, as
//! text or as a picture. Only what lies in the project, and nothing git is
//! told to leave alone or that looks like a secret.

use std::{io::Read as _, path::Path, sync::Arc};

use anyhow::bail;
use gpui_kit::{AppContext as _, Context};
use vortex_remote::{PagePicture, PictureInfo, ToPhone};

use super::{Hub, pages::Page};

/// Rows are counted from 0, so none has this id: the entries a phone asks
/// for a file's picture by come after it. JavaScript still counts there.
const FIRST_ENTRY: u64 = 1 << 50;
/// Pictures of files kept for a phone to fetch.
const KEPT: usize = 4;
/// More than a page takes, so the page says that there is more.
const MOST_BYTES: u64 = 2 * 1024 * 1024;

/// Pictures of files a phone opened, by the entry it asks for them by.
#[derive(Default)]
pub(super) struct FilePictures {
    held: Vec<(u64, String, Arc<[u8]>)>,
    opened: u64,
}

impl FilePictures {
    fn hold(&mut self, media_type: &str, data: Vec<u8>) -> PagePicture {
        let entry = FIRST_ENTRY + self.opened;
        self.opened += 1;
        let info = PictureInfo {
            media_type: media_type.to_owned(),
            bytes: data.len() as u64,
        };
        self.held.push((entry, media_type.to_owned(), data.into()));
        if self.held.len() > KEPT {
            self.held.remove(0);
        }
        PagePicture { entry, info }
    }

    pub fn get(&self, entry: u64) -> Option<(String, Arc<[u8]>)> {
        let (_, media_type, data) = self.held.iter().find(|(id, ..)| *id == entry)?;
        Some((media_type.clone(), data.clone()))
    }
}

/// What a file is to a phone.
#[derive(Debug, PartialEq, Eq)]
enum Contents {
    Text(String),
    Picture(&'static str, Vec<u8>),
}

impl Hub {
    /// Sends the file a row called `name`.
    pub(super) fn send_file(&self, session: &str, name: String, cx: &mut Context<Self>) {
        let found = self.chat_of(session, cx).and_then(|(chat, _)| {
            let chat = chat.read(cx);
            Some((chat.remote_file(&name)?, chat.cwd().to_path_buf()))
        });
        let Some((file, project)) = found else {
            self.refuse(format!("{name} is not in the project any more."));
            return;
        };
        let read = cx.background_spawn(async move { read(&file, &project) });
        let session = session.to_owned();
        cx.spawn(async move |hub, cx| {
            let contents = read.await;
            let _ = hub.update(cx, |hub, _| hub.show_file(&session, &name, contents));
        })
        .detach();
    }

    fn show_file(&mut self, session: &str, name: &str, contents: anyhow::Result<Contents>) {
        let page = Page {
            key: format!("file:{name}"),
            title: name.to_owned(),
            ..Page::default()
        };
        match contents {
            Ok(Contents::Text(text)) => self.send_page(session, Page { text, ..page }),
            Ok(Contents::Picture(media_type, data)) => {
                let picture = Some(self.file_pictures.hold(media_type, data));
                self.send_page(session, Page { picture, ..page });
            }
            Err(error) => self.tell(ToPhone::Refused {
                text: format!("{name} is not shown on the phone: {error}."),
            }),
        }
    }
}

fn read(file: &Path, project: &Path) -> anyhow::Result<Contents> {
    let file = vortex_sys::canonical(file)?;
    let project = vortex_sys::canonical(project)?;
    if !file.starts_with(&project) {
        bail!("it is outside the project");
    }
    if vortex_git::holds_secrets(&file) {
        bail!("it may hold secrets");
    }
    if vortex_git::is_ignored(&project, &file) {
        bail!("git ignores it");
    }
    let mut data = Vec::new();
    let mut opened = std::fs::File::open(&file)?;
    let picture = picture_type(&file);
    let most = if picture.is_some() {
        vortex_remote::pictures::MAX_PICTURE as u64
    } else {
        MOST_BYTES
    };
    opened.by_ref().take(most + 1).read_to_end(&mut data)?;
    if let Some(media_type) = picture {
        if data.len() as u64 > most {
            bail!("the picture is too big");
        }
        return Ok(Contents::Picture(media_type, data));
    }
    if data.contains(&0) {
        bail!("it is no text");
    }
    Ok(Contents::Text(String::from_utf8_lossy(&data).into_owned()))
}

/// The kind of picture a phone is sent, by the file's name.
fn picture_type(file: &Path) -> Option<&'static str> {
    let ending = file.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ending.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    })
}
