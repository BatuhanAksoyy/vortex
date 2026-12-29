//! How the Git page fits the room it has: which side shows when there is
//! room for one, and what the bar over the diff keeps in sight.

use gpui_kit::{App, Context, component::diff::DiffMode};

use super::GitPage;
use crate::{
    bar_commands::Room,
    one_side::{OneSide, Side},
};

/// The bar over the diff names its ways to show it from this width on, and
/// has them in its menu below it.
const MODES_REMS: f32 = 46.;
/// Below it, the bar is down to the file and the way to the next.
const BARE_REMS: f32 = 26.;
/// Two sides of a diff below this are too narrow to read code in.
const SPLIT_REMS: f32 = 34.;

#[derive(Default)]
pub(super) struct Fit {
    pub sides: OneSide,
    pub header: Room,
    pub diff: Room,
    /// How the user wants the diff, which it has while there is room.
    mode: DiffMode,
}

impl Fit {
    pub fn has_modes(&self, cx: &App) -> bool {
        !self.diff.under(MODES_REMS, cx)
    }

    pub fn is_bare(&self, cx: &App) -> bool {
        self.diff.under(BARE_REMS, cx)
    }

    pub fn can_split(&self, cx: &App) -> bool {
        !self.diff.under(SPLIT_REMS, cx)
    }
}

impl GitPage {
    pub(super) fn pick_diff_mode(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        self.fit.mode = mode;
        self.fit_diff_mode(cx);
        cx.notify();
    }

    /// Shows the diff in one column while there is no room for two, and as
    /// the user wants it again once there is.
    pub(super) fn fit_diff_mode(&self, cx: &mut Context<Self>) {
        let mode = if self.fit.can_split(cx) {
            self.fit.mode
        } else {
            DiffMode::Unified
        };
        if self.diff.read(cx).mode() != mode {
            self.diff.update(cx, |diff, cx| diff.set_mode(mode, cx));
        }
    }

    /// Goes from the list to the diff of what was picked in it.
    pub(super) fn go_to_diff(&mut self, cx: &mut Context<Self>) {
        self.fit.sides.bring(Side::Detail);
        self.reveal_diff(cx);
    }

    /// Shows the list when it does not fit beside the diff.
    pub fn bring_list(&mut self, cx: &mut Context<Self>) {
        self.fit.sides.bring(Side::List);
        cx.notify();
    }

    /// Goes between the list and the diff; `false` when both show, or the
    /// diff is away and has to come back first.
    pub fn flip_sides(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        if self.shows_diff(cx) {
            return self.fit.sides.flip(cx);
        }
        self.fit.sides.bring(Side::Detail);
        false
    }
}
