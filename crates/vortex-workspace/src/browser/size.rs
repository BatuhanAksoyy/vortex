//! The size the page is laid out in: the panel's own, or a screen's, which
//! the panel shows smaller when it has not the room.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Pixels, SharedString, Size, TestSupportExt, WeakEntity, Window,
    component::{
        ActiveTheme, ElementExt as _,
        menu::{PopupMenu, PopupMenuItem},
        v_flex,
    },
    div, px,
};
use vortex_bridge::{View, WIDTHS};
use vortex_browser::Viewport;
use vortex_chat::scale::ScaledText as _;

use super::Browser;
use crate::name_prompt::{self, Question};

/// Around a page of a size of its own.
const FRAME: f32 = 1.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PageSize {
    #[default]
    Panel,
    Phone,
    Tablet,
    Laptop,
    /// As high as the panel shows of it.
    Width(u16),
}

impl From<View> for PageSize {
    fn from(view: View) -> Self {
        match view {
            View::Panel => Self::Panel,
            View::Phone => Self::Phone,
            View::Tablet => Self::Tablet,
            View::Laptop => Self::Laptop,
            View::Width(width) => Self::Width(u16::try_from(width).unwrap_or(u16::MAX)),
        }
    }
}

/// The screens a page is commonly checked on.
const SCREENS: [PageSize; 3] = [PageSize::Phone, PageSize::Tablet, PageSize::Laptop];

/// How a page is laid out, in its own pixels, and how large it is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fit {
    pub width: u16,
    pub height: u16,
    pub zoom: f32,
}

impl PageSize {
    fn name(self) -> String {
        let name = match self {
            Self::Panel => return "Fit to Panel".to_owned(),
            Self::Width(width) => return format!("{width} wide"),
            Self::Phone => "Phone",
            Self::Tablet => "Tablet",
            Self::Laptop => "Laptop",
        };
        match self.pixels() {
            Some((width, height)) => format!("{name}, {width} x {height}"),
            None => name.to_owned(),
        }
    }

    const fn pixels(self) -> Option<(u16, u16)> {
        match self {
            Self::Panel | Self::Width(_) => None,
            Self::Phone => Some((390, 844)),
            Self::Tablet => Some((820, 1180)),
            Self::Laptop => Some((1280, 800)),
        }
    }

    /// The page in `room`; no larger than it is.
    pub fn fit(self, room: Size<Pixels>) -> Fit {
        let (wide, high) = (f32::from(room.width), f32::from(room.height));
        if let Some((width, height)) = self.pixels() {
            let zoom = (wide / f32::from(width)).min(high / f32::from(height));
            let zoom = zoom.min(1.);
            return Fit {
                width,
                height,
                zoom,
            };
        }
        let (width, zoom) = match self {
            Self::Width(width) => (width, (wide / f32::from(width)).min(1.)),
            _ => (whole(wide), 1.),
        };
        let height = if zoom > 0. { whole(high / zoom) } else { 0 };
        Fit {
            width,
            height,
            zoom,
        }
    }

    pub fn viewport(self, fit: Fit) -> Viewport {
        Viewport {
            width: fit.width.into(),
            height: fit.height.into(),
            // A tablet's browser says it is a desktop's.
            phone: self == Self::Phone,
        }
    }
}

/// A length in whole pixels.
fn whole(length: f32) -> u16 {
    u16::try_from(u32::from(px(length.max(0.)).floor())).unwrap_or(u16::MAX)
}

impl Browser {
    pub(super) fn set_size(&mut self, size: PageSize, cx: &mut Context<Self>) {
        if self.size == size {
            return;
        }
        self.set_picking(false, cx);
        self.size = size;
        // Shown or not, a screen's size is known already.
        if size.pixels().is_some() {
            let fit = size.fit(self.room);
            self.lay_out(size.viewport(fit));
        }
        cx.notify();
    }

    /// Has the page lay itself out anew.
    pub(super) fn lay_out(&mut self, viewport: Viewport) {
        if viewport == self.viewport || viewport.width == 0 || viewport.height == 0 {
            return;
        }
        let other_device = self.viewport.phone != viewport.phone;
        self.viewport = viewport;
        if let Some(page) = self.page() {
            page.resize(viewport);
            // Sites choose the page they send by the device.
            if other_device {
                page.reload();
            }
        }
    }

    pub(super) fn size_text(&self) -> String {
        match self.size {
            PageSize::Panel => "The page is as large as the panel now.".to_owned(),
            size => format!("The page is laid out as {} now.", size.name()),
        }
    }

    /// The page in a frame of its size, under a line that tells it.
    pub(super) fn render_sized(&self, cx: &Context<Self>) -> AnyElement {
        if self.size == PageSize::Panel {
            return self.render_page(cx).into_any_element();
        }
        let theme = cx.theme();
        let fit = self.size.fit(self.room);
        let shown = |length: u16| px((f32::from(length) * fit.zoom).floor());
        let page = div()
            .w(shown(fit.width))
            .h(shown(fit.height))
            .child(self.render_page(cx));
        let view = cx.weak_entity();
        let room = v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_center()
            .on_prepaint(move |bounds, _, cx| {
                let (view, room) = (view.clone(), bounds.size);
                // Later: a frame being drawn cannot ask for another.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| this.set_room(room, cx));
                });
            })
            .child(div().border_1().border_color(theme.border).child(page));
        let said = format!("{} x {}, {:.0}%", fit.width, fit.height, fit.zoom * 100.);
        v_flex()
            .size_full()
            .gap_1()
            .p_2()
            .bg(theme.muted)
            .child(
                div()
                    .id("browser-page-size")
                    .test_support()
                    .aria_label(SharedString::from(said.clone()))
                    .flex_none()
                    .text_center()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(said),
            )
            .child(room)
            .into_any_element()
    }

    fn set_room(&mut self, room: Size<Pixels>, cx: &mut Context<Self>) {
        let frame = px(2. * FRAME);
        let room = Size {
            width: room.width - frame,
            height: room.height - frame,
        };
        if self.room != room {
            self.room = room;
            cx.notify();
        }
    }

    fn ask_width(&self, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question {
            title: "Width of the page in pixels".into(),
            action: "Set Width",
            initial: self.viewport.width.to_string(),
        };
        let view = cx.weak_entity();
        let answer = move |typed: &str, _: &mut Window, cx: &mut gpui_kit::App| {
            let width = typed.trim().parse().ok();
            let width = width.filter(|width: &u16| WIDTHS.contains(&u32::from(*width)));
            let Some(width) = width else {
                anyhow::bail!("Type a number, {} to {}.", WIDTHS.start(), WIDTHS.end());
            };
            view.update(cx, |this, cx| this.set_size(PageSize::Width(width), cx))
        };
        name_prompt::ask(question, answer, window, cx);
    }
}

/// The sizes to pick from, for the toolbar's button.
pub(super) fn menu(menu: PopupMenu, now: PageSize, view: &WeakEntity<Browser>) -> PopupMenu {
    let item = |size: PageSize| {
        let view = view.clone();
        PopupMenuItem::new(size.name())
            .checked(size == now)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| this.set_size(size, cx));
            })
    };
    let menu = menu.item(item(PageSize::Panel)).separator();
    let menu = SCREENS
        .into_iter()
        .fold(menu, |menu, size| menu.item(item(size)));
    let view = view.clone();
    let custom = PopupMenuItem::new("Other Width…")
        .checked(matches!(now, PageSize::Width(_)))
        .on_click(move |_, window, cx| {
            let _ = view.update(cx, |this, cx| this.ask_width(window, cx));
        });
    menu.separator().item(custom)
}

#[cfg(test)]
mod tests {
    use gpui_kit::size;

    use super::*;

    #[test]
    fn a_screen_is_shown_smaller_when_it_has_not_the_room() {
        let laptop = PageSize::Laptop.fit(size(px(640.), px(700.)));
        assert_eq!((laptop.width, laptop.height), (1280, 800));
        assert!((laptop.zoom - 0.5).abs() < 0.001);
        let phone = PageSize::Phone.fit(size(px(800.), px(900.)));
        assert!((phone.zoom - 1.).abs() < 0.001, "but never larger");
        assert!(PageSize::Phone.viewport(phone).phone);
    }

    #[test]
    fn a_width_of_ones_own_is_as_high_as_the_panel_shows() {
        let wide = PageSize::Width(1000).fit(size(px(500.), px(400.)));
        assert_eq!((wide.width, wide.height), (1000, 800));
        let panel = PageSize::Panel.fit(size(px(503.4), px(774.)));
        assert_eq!((panel.width, panel.height), (503, 774));
    }
}
