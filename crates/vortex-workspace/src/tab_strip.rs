//! A strip of tabs that may have more of them than it has room for.

use std::{cell::Cell, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, EntityId, Pixels, ScrollHandle,
    component::{ElementExt as _, tab::TabBar, v_flex},
    px,
};

/// Where a strip is scrolled to. The shown tab is brought into sight as
/// another is shown, or as the room for the tabs or their width changes;
/// otherwise the strip stays where the user scrolled it.
#[derive(Default)]
pub(crate) struct TabStrip {
    scroll: ScrollHandle,
    laid_out: Rc<Cell<LaidOut>>,
    in_sight: Cell<InSight>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct LaidOut {
    room: Pixels,
    crowded: bool,
}

/// What the shown tab was last brought into sight for.
#[derive(Clone, Copy, Default, PartialEq)]
struct InSight {
    shown: Option<EntityId>,
    wide: Option<Pixels>,
    laid_out: LaidOut,
}

impl TabStrip {
    /// Whether some tabs were out of sight in the last frame.
    pub fn is_crowded(&self) -> bool {
        self.laid_out.get().crowded
    }

    pub fn reveal(&self, at: usize) {
        self.scroll.scroll_to_item(at);
    }

    /// Draws `bar`, in which `shown` is the tab in front, by its place and
    /// what it is of; `wide` is what every tab's width follows, if anything.
    pub fn render(
        &self,
        bar: TabBar,
        shown: Option<(usize, EntityId)>,
        wide: Option<Pixels>,
        view: EntityId,
    ) -> AnyElement {
        let now = InSight {
            shown: shown.map(|(_, of)| of),
            wide,
            laid_out: self.laid_out.get(),
        };
        let before = self.in_sight.replace(now);
        if let Some((at, _)) = shown.filter(|_| before != now) {
            self.reveal(at);
        }
        let (scroll, laid_out) = (self.scroll.clone(), self.laid_out.clone());
        v_flex()
            .flex_none()
            .w_full()
            .child(bar.track_scroll(&self.scroll))
            .on_prepaint(move |_, window, _| {
                let now = LaidOut {
                    room: scroll.bounds().size.width,
                    crowded: scroll.max_offset().x > px(0.),
                };
                if laid_out.replace(now) != now {
                    // A frame being drawn cannot ask for another.
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            })
            .into_any_element()
    }
}
