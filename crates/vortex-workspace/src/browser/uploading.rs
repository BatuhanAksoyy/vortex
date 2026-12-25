//! The agent handing files of the project to a page: for a site off this
//! machine only once the user agrees to those files.

use std::path::PathBuf;

use async_channel::Sender;
use gpui_kit::{AnyElement, Context, Window};
use vortex_bridge::{Browse, Reply};

use super::{
    Browser,
    agent::{answer, site},
    site_question::{self, Asking},
};

pub(super) struct Upload {
    site: String,
    target: i64,
    files: Vec<PathBuf>,
    reply: Sender<Reply>,
}

impl Browser {
    /// Asks the user about `request` when it hands files to a site off this
    /// machine; gives it back when there is nothing to ask.
    pub(super) fn ask_to_upload(
        &mut self,
        request: Browse,
        reply: &Sender<Reply>,
        cx: &mut Context<Self>,
    ) -> Option<Browse> {
        let (Browse::Upload { target, files }, Some(site)) = (&request, site(&self.url)) else {
            return Some(request);
        };
        self.uploads.push(Upload {
            site,
            target: *target,
            files: files.clone(),
            reply: reply.clone(),
        });
        cx.notify();
        None
    }

    fn decide_upload(&mut self, allow: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.uploads.is_empty() {
            return;
        }
        let Upload {
            site,
            target,
            files,
            reply,
        } = self.uploads.remove(0);
        if allow {
            self.run(Browse::Upload { target, files }, reply, window, cx);
        } else {
            let refused = format!("The user did not allow the upload to {site}.");
            answer(&reply, Reply::failed(refused));
        }
        cx.notify();
    }

    pub(super) fn render_upload_question(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Upload { site, files, .. } = self.uploads.first()?;
        let who = self.agent.who();
        let names: Vec<String> = files
            .iter()
            .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
            .collect();
        let asking = Asking {
            ids: [
                "browser-upload-question",
                "browser-upload-deny",
                "browser-upload-allow",
            ],
            title: format!("Let {who} upload to {site}?"),
            detail: format!(
                "{} goes to the page. This is asked each time.",
                names.join(", ")
            ),
            decide: Self::decide_upload,
        };
        Some(site_question::render(asking, cx))
    }
}
