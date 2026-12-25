//! The page in the panel: its latest picture, and the mouse over it.

use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Corners, DispatchPhase, ElementInputHandler, Entity, Hitbox, HitboxBehavior,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels, Point,
    ScrollEvent, TestSupportExt, Window, canvas, div, px, size,
};
use vortex_browser::{Button, Modifiers, MouseInput, MouseKind, Wheel};

use super::{Browser, size::PageSize};

/// How far a wheel that counts lines moves the page per line.
const LINE: f32 = 40.;

impl Browser {
    pub(super) fn render_page(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let painted = this.clone();
        div()
            .id("browser-page")
            .test_support()
            .track_focus(&self.focus)
            .key_context(super::KEY_CONTEXT)
            .relative()
            .size_full()
            .overflow_hidden()
            .on_any_mouse_down(cx.listener(Self::on_mouse_down))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        this.update(cx, |this, _| this.fit(bounds, window));
                        window.insert_hitbox(bounds, HitboxBehavior::Normal)
                    },
                    move |bounds, hitbox, window, cx| paint(&painted, bounds, hitbox, window, cx),
                )
                .size_full(),
            )
            .children(self.render_marks(cx))
    }

    /// Lays the page out for `bounds`, which it is shown in.
    fn fit(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        self.bounds = bounds;
        self.scale = window.scale_factor();
        let room = match self.size {
            PageSize::Panel => bounds.size,
            _ => self.room,
        };
        let fit = self.size.fit(room);
        self.zoom = fit.zoom;
        self.lay_out(self.size.viewport(fit));
    }

    fn paint_picture(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        if let Some((image, scale)) = &self.picture {
            let pixels = image.size(0);
            // Its own size, not the panel's: while the panel is dragged, the
            // page stays in place instead of stretching.
            let shown = |pixels: i32| px(f32::from(u16_of(pixels)) / scale * self.zoom);
            let natural = size(shown(pixels.width.into()), shown(pixels.height.into()));
            let place = Bounds::new(bounds.origin, natural);
            let corners = Corners::default();
            if let Err(error) = window.paint_image(place, place, corners, image.clone(), 0, false) {
                log::warn!("cannot draw the page: {error:#}");
            }
        }
        // So the browser draws no faster than the window, and not at all
        // while the window is covered.
        self.ahead = false;
        for frame in std::mem::take(&mut self.unpainted) {
            if let Some(page) = self.page() {
                page.acknowledge(&frame);
            }
        }
    }

    /// `position` of the window in the page's own pixels.
    fn at(&self, position: Point<Pixels>) -> (f32, f32) {
        let place = position - self.bounds.origin;
        (
            f32::from(place.x) / self.zoom,
            f32::from(place.y) / self.zoom,
        )
    }

    fn send_mouse(&self, input: MouseInput) {
        if let Some(page) = self.page() {
            page.mouse(input);
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let button = button(event.button);
        self.pressed = Some(button);
        self.last_press = event.position;
        let (x, y) = self.at(event.position);
        self.send_mouse(MouseInput {
            kind: MouseKind::Pressed,
            x,
            y,
            button: Some(button),
            clicks: event.click_count,
            modifiers: modifiers(event.modifiers),
        });
        cx.stop_propagation();
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent) {
        let button = button(event.button);
        if self.pressed != Some(button) {
            return;
        }
        self.pressed = None;
        let (x, y) = self.at(event.position);
        self.send_mouse(MouseInput {
            kind: MouseKind::Released,
            x,
            y,
            button: Some(button),
            clicks: event.click_count,
            modifiers: modifiers(event.modifiers),
        });
    }

    fn on_mouse_move(&self, event: &MouseMoveEvent, hovered: bool) {
        // A drag that began outside is not the page's.
        let foreign = event.pressed_button.is_some() && self.pressed.is_none();
        if foreign || (!hovered && self.pressed.is_none()) {
            return;
        }
        let (x, y) = self.at(event.position);
        self.send_mouse(MouseInput {
            kind: MouseKind::Moved,
            x,
            y,
            button: self.pressed,
            clicks: 0,
            modifiers: modifiers(event.modifiers),
        });
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(LINE));
        let (x, y) = self.at(event.position);
        if let Some(page) = self.page() {
            page.wheel(Wheel {
                x,
                y,
                right: -f32::from(delta.x) / self.zoom,
                down: -f32::from(delta.y) / self.zoom,
                modifiers: modifiers(event.modifiers),
            });
        }
        cx.stop_propagation();
    }
}

fn paint(
    browser: &Entity<Browser>,
    bounds: Bounds<Pixels>,
    hitbox: Hitbox,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let (focus, cursor) = browser.update(cx, |this, _| {
        this.paint_picture(bounds, window);
        (this.focus.clone(), this.cursor)
    });
    let input = ElementInputHandler::new(bounds, browser.clone());
    window.handle_input(&focus, input, cx);
    window.set_cursor_style(cursor, &hitbox);
    // On the window, not the element: a drag goes on outside the page.
    let moved = browser.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let hovered = hitbox.is_hovered(window);
            moved.read(cx).on_mouse_move(event, hovered);
        }
    });
    let released = browser.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            released.update(cx, |this, _| this.on_mouse_up(event));
        }
    });
}

fn button(button: MouseButton) -> Button {
    match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Navigate(NavigationDirection::Back) => Button::Back,
        MouseButton::Navigate(NavigationDirection::Forward) => Button::Forward,
    }
}

pub(super) fn modifiers(held: gpui_kit::Modifiers) -> Modifiers {
    Modifiers::default()
        .with(Modifiers::ALT, held.alt)
        .with(Modifiers::CONTROL, held.control)
        .with(Modifiers::META, held.platform)
        .with(Modifiers::SHIFT, held.shift)
}

/// No picture is wider.
fn u16_of(pixels: i32) -> u16 {
    u16::try_from(pixels).unwrap_or(u16::MAX)
}
