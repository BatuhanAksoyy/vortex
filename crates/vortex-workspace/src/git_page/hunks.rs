//! Taking a change apart in its diff: a button beside each hunk, and a bar
//! for the lines selected by their numbers.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, ElementId, Entity, SharedString, TestSupportExt, Window,
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        diff::{Diff, DiffFile, DiffGutterMarker, DiffLinePosition, DiffSide},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    div,
};
use vortex_chat::{
    alert::{self, Choice},
    scale::{ScaledButton as _, ScaledText as _},
};
use vortex_git::{Area, FilePatch, Part, PartAct, Spot, Version};

use super::{GitPage, committing::Done};

const HUNK: &str = "git-hunk";

/// What can be done with a part of a change in `area`, each with the start
/// of its words.
fn acts(area: Area) -> &'static [(PartAct, &'static str)] {
    match area {
        Area::Unstaged => &[(PartAct::Stage, "Stage"), (PartAct::Discard, "Discard")],
        Area::Staged => &[(PartAct::Unstage, "Unstage")],
        Area::Untracked | Area::Conflicted => &[],
    }
}

impl GitPage {
    /// Reads `patch`, the picked change's, to be taken apart.
    pub(super) fn read_parts(&mut self, patch: &str) {
        let area = self.selected.as_ref().map(|change| change.area);
        let can = area.is_some_and(|area| !acts(area).is_empty());
        self.parts = can.then(|| FilePatch::parse(patch)).flatten();
    }

    /// `diff` with a button at the start of each hunk.
    pub(super) fn with_hunk_buttons(
        &self,
        diff: Diff,
        file: &DiffFile,
        cx: &Context<Self>,
    ) -> Diff {
        let (Some(parts), Some(change)) = (&self.parts, &self.selected) else {
            return diff;
        };
        let markers = parts.hunks().into_iter().enumerate().map(|(at, spot)| {
            let side = match spot.version {
                Version::Old => DiffSide::Original,
                Version::New => DiffSide::Modified,
            };
            let position = DiffLinePosition::new(file.path().clone(), side, spot.line);
            DiffGutterMarker::new((HUNK, at), position)
        });
        let (view, area) = (cx.entity(), change.area);
        diff.gutter_markers(markers)
            .render_gutter_marker(move |marker, _, _| hunk_button(marker.id().clone(), area, &view))
    }

    /// The lines selected in the diff that can go on their own, and how
    /// many of them changed.
    fn selected_part(&self, cx: &App) -> Option<(Part, usize)> {
        let range = self.diff.read(cx).selected_lines()?;
        let spot = |side, line| Spot {
            version: match side {
                DiffSide::Original => Version::Old,
                DiffSide::Modified => Version::New,
            },
            line,
        };
        let part = Part::Lines(
            spot(range.side(), range.start()),
            spot(range.end_side(), range.end()),
        );
        let count = self.parts.as_ref()?.count(part);
        (count > 0).then_some((part, count))
    }

    pub(super) fn render_selected_lines(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let area = self.selected.as_ref()?.area;
        let (part, count) = self.selected_part(cx)?;
        let said = match count {
            1 => "1 changed line selected".to_owned(),
            count => format!("{count} changed lines selected"),
        };
        let buttons = acts(area).iter().map(|(act, verb)| {
            Button::new(SharedString::from(format!(
                "git-lines-{}",
                verb.to_lowercase()
            )))
            .control()
            .label(format!("{verb} Lines"))
            .disabled(self.write.is_some())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ask_part(part, *act, window, cx);
            }))
        });
        let theme = cx.theme();
        Some(
            h_flex()
                .id("git-lines")
                .test_support()
                .flex_none()
                .gap_2()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .child(div().flex_1().text_caption().child(said))
                .children(buttons),
        )
    }

    fn ask_part(&mut self, part: Part, act: PartAct, window: &mut Window, cx: &mut Context<Self>) {
        if act != PartAct::Discard {
            self.take_part(part, act, window, cx);
            return;
        }
        let view = cx.entity().downgrade();
        let discard = Choice::new("ok", "Discard", move |window, cx| {
            let _ = view.update(cx, |this, cx| this.take_part(part, act, window, cx));
        });
        alert::ask(
            match part {
                Part::Hunk(_) => "Discard this change?",
                Part::Lines(..) => "Discard these lines?",
            },
            "They go back to how they are staged, or committed. This cannot be undone.",
            vec![Choice::cancel("cancel"), discard.main().danger()],
            window,
            cx,
        );
    }

    fn take_part(&mut self, part: Part, act: PartAct, window: &mut Window, cx: &mut Context<Self>) {
        let Some(patch) = self.parts.clone() else {
            return;
        };
        self.write(window, cx, Done::Staging, move |root| {
            vortex_git::apply_part(root, &patch, part, act)
        });
    }
}

/// The button beside a hunk, whose place among them is in `id`.
fn hunk_button(id: ElementId, area: Area, view: &Entity<GitPage>) -> impl IntoElement + use<> {
    let at = match &id {
        ElementId::NamedInteger(_, at) => usize::try_from(*at).unwrap_or_default(),
        _ => 0,
    };
    let view = view.clone();
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(Lucide::Ellipsis)
        .tooltip("Stage or discard this change")
        .dropdown_menu(move |menu, _, _| {
            acts(area).iter().fold(menu, |menu, (act, verb)| {
                let view = view.clone();
                let item = PopupMenuItem::new(format!("{verb} This Change"));
                let ask =
                    move |this: &mut GitPage, window: &mut Window, cx: &mut Context<GitPage>| {
                        this.ask_part(Part::Hunk(at), *act, window, cx);
                    };
                menu.item(item.on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| ask(this, window, cx));
                }))
            })
        })
}
