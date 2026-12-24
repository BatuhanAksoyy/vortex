//! A picture in a tab: fitted to it or at a scale of the user's own, moved
//! about by dragging, with its size and kind under it.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

use gpui_kit::prelude::*;
use gpui_kit::{
    Context, DevicePixels, Image, ImageFormat, ImageSource, Modifiers, MouseButton, MouseMoveEvent,
    ObjectFit, Pixels, Point, RenderImage, ScrollEvent, ScrollHandle, SharedString, Size, Task,
    TestSupportExt, Window,
    base::Selectable as _,
    checkerboard,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, img, px, size,
};

use super::{room::measured, unshown::size_label};
use crate::commands::AddToMessage;

/// Room around the picture.
const MARGIN: Pixels = px(16.);
/// Smaller pictures are shown larger, by a whole number of times, up to it.
const SMALL: f32 = 256.;
const LEAST: f32 = 0.02;
const MOST: f32 = 32.;
/// What a press of a zoom button does to the scale.
const STEP: f32 = 1.25;
const CHECKS: f32 = 8.;

struct Shown {
    image: Arc<RenderImage>,
    /// In pixels of its own.
    size: Size<f32>,
    /// `800 × 5000 · PNG · 212 KB`
    facts: SharedString,
}

pub struct PictureView {
    path: PathBuf,
    /// `None` until it is read; `Err` for one that cannot be shown.
    shown: Option<Result<Shown, ()>>,
    read_at: Option<SystemTime>,
    /// `None` fits it to the tab.
    scale: Option<f32>,
    pane: Size<Pixels>,
    scroll: ScrollHandle,
    /// Where the pointer was while it drags the picture.
    dragged: Option<Point<Pixels>>,
    load: Option<Task<()>>,
}

impl PictureView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            if let Some(Ok(shown)) = this.shown.take() {
                // GPUI keeps what it drew until told.
                cx.drop_image(shown.image, None);
            }
        })
        .detach();
        let mut this = Self {
            path,
            shown: None,
            read_at: None,
            scale: None,
            pane: Size::default(),
            scroll: ScrollHandle::new(),
            dragged: None,
            load: None,
        };
        this.read(cx);
        this
    }

    pub fn moved_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.path = path;
        self.read(cx);
    }

    /// Reads the file again if it was written since.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let written = std::fs::metadata(&self.path).and_then(|meta| meta.modified());
        if written.ok() != self.read_at {
            self.read(cx);
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let renderer = cx.svg_renderer();
        self.read_at = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok();
        let read = cx.background_spawn(async move {
            let format = format_of(&path)?;
            let bytes = std::fs::read(&path).ok()?;
            let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            let image = Image::from_bytes(format, bytes)
                .to_image_data(renderer)
                .ok()?;
            Some((format, length, image))
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let shown = read.map(|(format, length, image)| shown(format, length, image));
                this.show(shown.ok_or(()), cx);
            });
        }));
    }

    fn show(&mut self, shown: Result<Shown, ()>, cx: &mut Context<Self>) {
        if let Some(Ok(before)) = self.shown.replace(shown) {
            // GPUI keeps what it drew until told.
            cx.drop_image(before.image, None);
        }
        cx.notify();
    }

    /// How large it is drawn, once it is known how much room there is.
    fn scale(&self, own: Size<f32>) -> f32 {
        self.scale
            .unwrap_or_else(|| fitted(own, self.pane.map(|side| f32::from(side - MARGIN * 2.))))
    }

    /// Draws it at `scale`, with what is under `at` staying there.
    fn zoom(&mut self, scale: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Ok(shown)) = &self.shown else {
            return;
        };
        let before = self.scale(shown.size);
        let scale = scale.clamp(LEAST, MOST);
        let at = at - self.scroll.bounds().origin;
        let offset = self.scroll.offset();
        self.scroll
            .set_offset(at + (offset - at) * (scale / before));
        self.scale = Some(scale);
        cx.notify();
    }

    fn zoom_by(&mut self, times: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(Ok(shown)) = &self.shown {
            self.zoom(self.scale(shown.size) * times, at, cx);
        }
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Modifiers {
            control, platform, ..
        } = event.modifiers;
        if !control && !platform {
            return;
        }
        let turned = f32::from(event.delta.pixel_delta(px(20.)).y);
        self.zoom_by((turned / 200.).exp(), event.position, cx);
        cx.stop_propagation();
    }

    fn on_drag(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragged = None;
            return;
        }
        if let Some(from) = self.dragged.replace(event.position) {
            let moved = event.position - from;
            self.scroll.set_offset(self.scroll.offset() + moved);
            cx.notify();
        }
    }

    fn render_picture(&self, shown: &Shown, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scale = self.scale(shown.size);
        let (width, height) = (px(shown.size.width * scale), px(shown.size.height * scale));
        let checks = cx.theme().foreground.opacity(0.08);
        div()
            .id("editor-image-scroll")
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(Self::on_wheel))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, _, _| {
                    this.dragged = Some(event.position);
                }),
            )
            .on_mouse_move(cx.listener(Self::on_drag))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(self.pane.width.max(width + MARGIN * 2.))
                    .h(self.pane.height.max(height + MARGIN * 2.))
                    .child(
                        div()
                            .flex_none()
                            .w(width)
                            .h(height)
                            .bg(checkerboard(checks, CHECKS))
                            .child(
                                img(ImageSource::Render(shown.image.clone()))
                                    .size_full()
                                    .object_fit(ObjectFit::Fill),
                            ),
                    ),
            )
    }

    fn render_bar(&self, shown: &Shown, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scale = self.scale(shown.size);
        let path = self.path.clone();
        let step = |id, icon, tooltip, times: f32| {
            let button = Button::new(id).ghost().xsmall().icon(icon).tooltip(tooltip);
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.zoom_by(times, this.scroll.bounds().center(), cx);
            }))
        };
        let button = |id, label: &'static str| Button::new(id).ghost().xsmall().label(label);
        h_flex()
            .id("editor-image-bar")
            .test_support()
            .aria_label(shown.facts.clone())
            .flex_none()
            .flex_wrap()
            .gap_1()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(shown.facts.clone()),
            )
            .child(step(
                "image-zoom-out",
                IconName::Minus,
                "Zoom out",
                1. / STEP,
            ))
            .child(div().child(format!("{:.0}%", scale * 100.)))
            .child(step("image-zoom-in", IconName::Plus, "Zoom in", STEP))
            .child(
                button("image-fit", "Fit")
                    .selected(self.scale.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.scale = None;
                        this.scroll.set_offset(Point::default());
                        cx.notify();
                    })),
            )
            .child(
                button("image-whole", "100%").on_click(cx.listener(|this, _, _, cx| {
                    this.zoom(1., this.scroll.bounds().center(), cx);
                })),
            )
            .child(
                button("image-attach", "Add to Message").on_click(move |_, window, cx| {
                    window.dispatch_action(Box::new(AddToMessage(vec![path.clone()])), cx);
                }),
            )
    }
}

impl Render for PictureView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (picture, bar) = match &self.shown {
            None => (None, None),
            Some(Err(())) => (
                Some(
                    div()
                        .p_4()
                        .child("This picture cannot be shown.")
                        .into_any_element(),
                ),
                None,
            ),
            Some(Ok(shown)) => (
                Some(self.render_picture(shown, cx).into_any_element()),
                Some(self.render_bar(shown, cx)),
            ),
        };
        v_flex()
            .id("editor-image")
            .test_support()
            .size_full()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.theme().muted)
                    .child(measured(self.pane, |this, pane| this.pane = pane, cx))
                    .children(picture),
            )
            .children(bar)
    }
}

fn shown(format: ImageFormat, length: u64, image: Arc<RenderImage>) -> Shown {
    // More than a picture that can be drawn has.
    let side = |side: DevicePixels| f32::from(u16::try_from(side.0).unwrap_or(u16::MAX));
    let drawn = image.size(0).map(side);
    // Drawn at twice its size, to stay sharp.
    let own = if format == ImageFormat::Svg {
        drawn.map(|side| side / 2.)
    } else {
        drawn
    };
    let facts = format!(
        "{:.0} × {:.0} · {} · {}",
        own.width,
        own.height,
        format.extension().to_uppercase(),
        size_label(length)
    );
    Shown {
        image,
        size: own,
        facts: facts.into(),
    }
}

fn format_of(path: &std::path::Path) -> Option<ImageFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "svg" => ImageFormat::Svg,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "tif" | "tiff" => ImageFormat::Tiff,
        _ => return None,
    })
}

/// The scale at which a picture of size `own` fits `room`: never larger than
/// it is, but for a small one, whose pixels stay whole.
fn fitted(own: Size<f32>, room: Size<f32>) -> f32 {
    let fits = |within: Size<f32>| (within.width / own.width).min(within.height / own.height);
    let most = fits(room);
    let larger = fits(size(SMALL, SMALL)).min(most).floor();
    if larger >= 2. {
        larger
    } else {
        most.clamp(LEAST, 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fitted_picture_is_seen_whole() {
        let room = size(800., 600.);
        let scale = |width, height| (fitted(size(width, height), room) * 1000.).round();
        assert_eq!(scale(1600., 600.), 500.);
        assert_eq!(scale(400., 300.), 1000., "never larger than it is");
        assert_eq!(scale(16., 16.), 16_000., "but for a small one");
        assert_eq!(scale(100., 100.), 2000.);
        assert_eq!(scale(6000., 4000.), 133.);
    }
}
