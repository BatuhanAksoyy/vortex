//! The commands at the end of a panel's bar: a button for each while there is
//! room, and the rest in one menu behind "…". A narrow panel so keeps its
//! title readable and its bar one line high, and loses no command.

use std::{cell::Cell, rc::Rc};

use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, App, EntityId, Pixels, SharedString, Window,
    assets::IconName as Lucide,
    base::Selectable as _,
    canvas,
    component::{
        ActiveTheme as _, Disableable as _, Icon,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
    px,
};
use vortex_chat::scale::ScaledButton as _;

/// What an icon button and the gap beside it take, in rems.
const BUTTON_REMS: f32 = 2.15;

/// How wide a bar is, as the last frame laid it out.
#[derive(Clone, Default)]
pub(crate) struct Room(Rc<Cell<Pixels>>);

impl Room {
    /// Fills the bar it is put in, which has to be `relative`, and draws
    /// `view` again as the bar's width changes.
    pub fn measure(&self, view: EntityId) -> impl IntoElement + use<> {
        let kept = self.0.clone();
        canvas(
            move |bounds, window, _| {
                if kept.replace(bounds.size.width) != bounds.size.width {
                    // A frame being drawn cannot ask for another.
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    /// Whether the bar is narrower than `rems` of the interface's text. Not
    /// laid out yet, it is not.
    pub fn under(&self, rems: f32, cx: &App) -> bool {
        let width = self.0.get();
        width > px(0.) && width < cx.theme().font_size * rems
    }

    /// How many of `count` commands get a button when the rest of the bar
    /// needs `others` rems.
    fn buttons(&self, count: usize, others: f32, cx: &App) -> usize {
        let width = self.0.get();
        if width == px(0.) {
            return count;
        }
        fitting(count, width / cx.theme().font_size - others)
    }
}

/// How many of `count` buttons fit in `room` rems. The menu's own button
/// takes the place of one when not all do.
fn fitting(count: usize, room: f32) -> usize {
    let fits = |buttons: usize| {
        f32::from(u16::try_from(buttons).unwrap_or(u16::MAX)) * BUTTON_REMS <= room
    };
    if fits(count) {
        return count;
    }
    (0..count).rev().find(|shown| fits(shown + 1)).unwrap_or(0)
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// A command of a bar, the same one as a button and in the menu.
#[derive(Clone)]
pub(crate) struct BarCommand {
    id: &'static str,
    icon: Lucide,
    label: SharedString,
    disabled: bool,
    /// For one that is on or off.
    on: Option<bool>,
    act: Act,
}

impl BarCommand {
    pub fn new(
        id: &'static str,
        icon: Lucide,
        label: impl Into<SharedString>,
        act: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            icon,
            label: label.into(),
            disabled: false,
            on: None,
            act: Rc::new(act),
        }
    }

    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    #[must_use]
    pub fn on(self, on: bool) -> Self {
        Self {
            on: Some(on),
            ..self
        }
    }

    fn button(self) -> Button {
        let act = self.act;
        Button::new(self.id)
            .ghost()
            .control_icon(self.icon)
            .tooltip(self.label)
            .selected(self.on.unwrap_or_default())
            .disabled(self.disabled)
            .on_click(move |_, window, cx| act(window, cx))
    }

    fn item(&self) -> PopupMenuItem {
        let act = self.act.clone();
        let item = PopupMenuItem::new(self.label.clone());
        match self.on {
            Some(on) => item.checked(on),
            None => item.icon(Icon::new(self.icon)),
        }
        .disabled(self.disabled)
        .on_click(move |_, window, cx| act(window, cx))
    }
}

/// `commands`, the most used first, in a bar whose other parts need `others`
/// rems: as buttons while they fit, the last ones in the menu named `menu`
/// when they do not.
pub(crate) fn render(
    menu: &'static str,
    room: &Room,
    others: f32,
    mut commands: Vec<BarCommand>,
    cx: &App,
) -> impl IntoElement + use<> {
    let rest = commands.split_off(room.buttons(commands.len(), others, cx));
    h_flex()
        .flex_none()
        .gap_1()
        .children(commands.into_iter().map(BarCommand::button))
        .children((!rest.is_empty()).then(|| more(menu, rest)))
}

/// The button behind which what has no room is.
pub(crate) fn more(id: &'static str, commands: Vec<BarCommand>) -> impl IntoElement + use<> {
    Button::new(id)
        .ghost()
        .control_icon(Lucide::Ellipsis)
        .tooltip("More actions")
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            let items = commands.iter().map(BarCommand::item);
            items.fold(menu, PopupMenu::item)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_takes_the_place_of_what_does_not_fit() {
        let room = |buttons: f32| buttons * BUTTON_REMS + 0.1;
        assert_eq!(fitting(4, room(4.)), 4, "all fit, so no menu");
        assert_eq!(fitting(4, room(3.)), 2, "two and the menu");
        assert_eq!(fitting(4, room(1.)), 0, "the menu alone");
        assert_eq!(fitting(4, -3.), 0, "it stays when nothing fits");
        assert_eq!(fitting(0, 0.), 0);
    }
}
