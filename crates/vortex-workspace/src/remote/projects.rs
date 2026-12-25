//! Starting a session where none is open: in the projects the user worked in
//! last, from the window they use, unless they keep that to the computer.

use std::path::{Path, PathBuf};

use gpui_kit::{AnyWindowHandle, Context, WeakEntity};
use vortex_remote::{Harness, ProjectChoice};

use super::Hub;
use crate::{project::folder_name, workspace::Workspace};

/// Projects a phone is offered; the rest are for the computer's own list.
const PROJECTS: usize = 12;

/// A window that starts sessions.
pub(super) struct Window {
    handle: AnyWindowHandle,
    workspace: WeakEntity<Workspace>,
}

/// What may be started with no session there.
#[derive(Clone, Debug, Default)]
pub(super) struct Offer {
    pub harnesses: Vec<Harness>,
    pub projects: Vec<ProjectChoice>,
    folders: Vec<PathBuf>,
}

impl Hub {
    /// Has a window's `workspace` start the sessions a phone asks for.
    pub fn add_window(&mut self, handle: AnyWindowHandle, workspace: WeakEntity<Workspace>) {
        self.windows.push(Window { handle, workspace });
        self.offer = None;
    }

    /// The window to start in: the one in use, else the last opened.
    fn starting_window(&mut self, cx: &Context<Self>) -> Option<&Window> {
        self.windows
            .retain(|window| window.workspace.upgrade().is_some());
        let active = cx.active_window();
        let used = self
            .windows
            .iter()
            .find(|window| Some(window.handle) == active);
        used.or(self.windows.last())
    }

    /// What the windows offer, as last read.
    pub(super) fn offered(&mut self, cx: &Context<Self>) -> Offer {
        if let Some(offer) = &self.offer {
            return offer.clone();
        }
        let starts = self.starts_in_projects();
        let workspace = self
            .starting_window(cx)
            .and_then(|window| window.workspace.upgrade());
        let Some(workspace) = workspace else {
            return Offer::default();
        };
        let workspace = workspace.read(cx);
        let mut folders = Vec::new();
        if starts {
            folders = workspace.recent_folders();
            folders.truncate(PROJECTS);
        }
        let offer = Offer {
            harnesses: workspace
                .harnesses(cx)
                .into_iter()
                .map(super::control::harness)
                .collect(),
            projects: folders
                .iter()
                .map(|folder| ProjectChoice {
                    starts_on: Some(workspace.starts_on(folder, cx)),
                    ..choice(folder)
                })
                .collect(),
            folders,
        };
        self.offer = Some(offer.clone());
        offer
    }

    /// The window and folder of the project a phone calls `id`.
    pub(super) fn offered_project(
        &mut self,
        id: &str,
        cx: &Context<Self>,
    ) -> Option<(AnyWindowHandle, PathBuf)> {
        let offer = self.offered(cx);
        let at = offer.projects.iter().position(|project| project.id == id)?;
        let window = self.starting_window(cx)?.handle;
        Some((window, offer.folders[at].clone()))
    }
}

fn choice(folder: &Path) -> ProjectChoice {
    let place = folder.parent().map_or_default(vortex_sys::slashed);
    let home = std::env::home_dir().map(|home| vortex_sys::slashed(&home));
    let from_home = home.and_then(|home| Some(format!("~{}", place.strip_prefix(&home)?)));
    ProjectChoice {
        id: format!("project:{}", vortex_sys::slashed(folder)),
        name: folder_name(folder),
        place: from_home.unwrap_or(place),
        starts_on: None,
    }
}
