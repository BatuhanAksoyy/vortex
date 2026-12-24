//! Two files side by side in a tab, by what differs between them.

use std::path::PathBuf;

use gpui_kit::{
    AppContext as _, Context, SharedString, Window,
    component::{
        WindowExt as _,
        diff::{DiffFile, DiffState},
        notification::Notification,
    },
};

use super::{
    EditorPane,
    document::{Contents, file_title},
    preview::Kind,
    reading::read_text,
};

impl EditorPane {
    /// Shows how the file at `one` becomes the one at `other`.
    pub fn compare(files: [PathBuf; 2], window: &mut Window, cx: &mut Context<Self>) {
        let names = [&files[0], &files[1]].map(|path| file_title(path));
        let read = cx.background_spawn(async move {
            let [one, other] = files;
            anyhow::Ok([read_text(&one)?, read_text(&other)?])
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.show_compared(&names, read, window, cx);
            });
        })
        .detach();
    }

    fn show_compared(
        &mut self,
        [from, to]: &[SharedString; 2],
        read: anyhow::Result<[String; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let [one, other] = match read {
            Ok(texts) => texts,
            Err(error) => {
                let told = format!("Cannot compare {from} and {to}: {error:#}");
                window.push_notification(Notification::error(told), cx);
                return;
            }
        };
        if one == other {
            let told = format!("{from} and {to} hold the same text.");
            window.push_notification(Notification::info(told), cx);
            return;
        }
        let patch = vortex_git::patch(to, &one, &other);
        let files = DiffFile::parse(&patch).unwrap_or_default();
        let contents = Contents {
            title: format!("{from} ↔ {to}").into(),
            path: None,
            text: String::new(),
            kind: Kind::Compared(cx.new(|cx| DiffState::new(files, cx))),
            language: "text",
        };
        self.add_tab(contents, window, cx);
    }
}
