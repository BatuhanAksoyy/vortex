//! The chats' pictures as GPUI draws them. GPUI keeps every image it decodes
//! until the app ends, at four bytes a pixel and again in the window's
//! textures, so a day of screenshots fills gigabytes; here they are let go.

use std::sync::{Arc, Weak};

use gpui_kit::{
    App, Context, Global, Image, ImageCacheError, ImageFormat, ImageSource, RenderImage, Window,
};
use vortex_agent::Picture;

/// Bytes of pictures out of sight that stay decoded, for scrolling back.
const SPARE: usize = 64 * 1024 * 1024;

/// Every picture decoded, the longest out of sight first.
#[derive(Default)]
struct Decoded(Vec<Kept>);

impl Global for Decoded {}

struct Kept {
    /// The picture's bytes, held weakly: they go with its chat.
    data: Weak<[u8]>,
    image: Arc<Image>,
    /// `None` until it is decoded.
    drawn: Option<Arc<RenderImage>>,
    /// How many elements show it.
    shown: usize,
}

impl Kept {
    /// The bytes it takes decoded, while it is worth keeping out of sight.
    fn worth(&self) -> Option<usize> {
        let drawn = self.drawn.as_ref()?;
        let frames = 0..drawn.frame_count();
        let bytes = frames.filter_map(|frame| drawn.as_bytes(frame));
        (self.data.strong_count() > 0).then(|| bytes.map(<[u8]>::len).sum())
    }
}

impl Decoded {
    fn image(&mut self, format: ImageFormat, data: &Arc<[u8]>) -> Arc<Image> {
        let held = Arc::downgrade(data);
        if let Some(kept) = self.0.iter().find(|kept| kept.data.ptr_eq(&held)) {
            return kept.image.clone();
        }
        let image = Arc::new(Image::from_bytes(format, data.to_vec()));
        self.0.push(Kept {
            data: held,
            image: image.clone(),
            drawn: None,
            shown: 0,
        });
        image
    }

    fn find(&mut self, image: &Arc<Image>) -> Option<&mut Kept> {
        let mut all = self.0.iter_mut();
        all.find(|kept| Arc::ptr_eq(&kept.image, image))
    }

    fn hide(&mut self, image: &Arc<Image>) {
        let mut all = self.0.iter();
        let Some(at) = all.position(|kept| Arc::ptr_eq(&kept.image, image)) else {
            return;
        };
        let mut kept = self.0.remove(at);
        kept.shown -= 1;
        self.0.push(kept);
    }

    /// Takes out what is out of sight and beyond the newest `spare` bytes, gone
    /// from every chat, or was never drawn.
    fn take_surplus(&mut self, mut spare: usize) -> Vec<Kept> {
        let mut surplus = Vec::new();
        for at in (0..self.0.len()).rev() {
            let kept = &self.0[at];
            if kept.shown > 0 {
                continue;
            }
            match kept.worth().and_then(|bytes| spare.checked_sub(bytes)) {
                Some(left) => spare = left,
                None => surplus.push(self.0.remove(at)),
            }
        }
        // GPUI knows an image by its contents, which another may share.
        surplus.retain(|gone| self.0.iter().all(|kept| kept.image.id() != gone.image.id()));
        surplus
    }
}

/// An element's hold on the picture it shows, for as long as it shows it.
struct Shown(Arc<Image>);

impl Shown {
    fn new(image: Arc<Image>, cx: &mut Context<Self>) -> Self {
        if let Some(kept) = cx.default_global::<Decoded>().find(&image) {
            kept.shown += 1;
        }
        cx.on_release(|this, cx| {
            cx.default_global::<Decoded>().hide(&this.0);
            free_surplus(SPARE, cx);
        })
        .detach();
        Self(image)
    }
}

fn free_surplus(spare: usize, cx: &mut App) {
    for Kept { image, drawn, .. } in cx.default_global::<Decoded>().take_surplus(spare) {
        image.remove_asset(cx);
        if let Some(drawn) = drawn {
            cx.drop_image(drawn, None);
        }
    }
}

/// `picture` for an image element to draw; `None` for a type GPUI cannot.
pub fn source(picture: &Picture) -> Option<ImageSource> {
    let format = ImageFormat::from_mime_type(&picture.media_type)?;
    Some(decoded(format, picture.data.clone()))
}

fn decoded(format: ImageFormat, data: Arc<[u8]>) -> ImageSource {
    ImageSource::from(move |window: &mut Window, cx: &mut App| draw(format, &data, window, cx))
}

fn draw(
    format: ImageFormat,
    data: &Arc<[u8]>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let image = cx.default_global::<Decoded>().image(format, data);
    let key = ("shown-picture", image.id());
    window.use_keyed_state(key, cx, |_, cx| Shown::new(image.clone(), cx));
    let drawn = image.clone().use_render_image(window, cx)?;
    if let Some(kept) = cx.default_global::<Decoded>().find(&image) {
        kept.drawn = Some(drawn.clone());
    }
    Some(Ok(drawn))
}

#[cfg(test)]
mod tests {
    use gpui_kit::prelude::*;
    use gpui_kit::{TestAppContext, div, img, px, size};

    use super::*;

    const SIDE: usize = 1024;

    /// Shows one picture of many, as a scrolled transcript does.
    struct Scrolled {
        pictures: Vec<Arc<[u8]>>,
        at: Option<usize>,
    }

    impl Render for Scrolled {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let shown = self.at.map(|at| self.pictures[at].clone());
            let shown = shown.map(|data| img(decoded(ImageFormat::Pnm, data)).size(px(100.)));
            div().size_full().children(shown)
        }
    }

    /// A picture of one gray, four megabytes once decoded.
    fn gray(shade: u8) -> Arc<[u8]> {
        let mut data = format!("P5 {SIDE} {SIDE} 255\n").into_bytes();
        data.resize(data.len() + SIDE * SIDE, shade);
        data.into()
    }

    /// The bytes kept decoded, and how many of `images` GPUI still holds.
    fn held(images: &[Arc<Image>], cx: &mut App) -> (usize, usize) {
        let kept = &cx.default_global::<Decoded>().0;
        let bytes = kept.iter().filter_map(Kept::worth).sum();
        let cached = images.iter().filter(|image| image.is_asset_cached(cx));
        (bytes, cached.count())
    }

    #[gpui_kit::test]
    fn pictures_out_of_sight_are_let_go(cx: &mut TestAppContext) {
        const MANY: u8 = 40;
        let pictures: Vec<_> = (0..MANY).map(gray).collect();
        let shown = pictures.clone();
        let window = cx.open_window(size(px(400.), px(400.)), |_, _| Scrolled {
            pictures: shown,
            at: None,
        });
        let mut images = Vec::new();
        for (at, data) in pictures.iter().enumerate() {
            window
                .update(cx, |view, _, cx| {
                    view.at = Some(at);
                    cx.notify();
                })
                .unwrap();
            cx.run_until_parked();
            images.push(cx.update(|cx| {
                let decoded = cx.default_global::<Decoded>();
                decoded.image(ImageFormat::Pnm, data)
            }));
        }
        let one = SIDE * SIDE * 4;
        // The one in sight comes on top of those kept for scrolling back.
        let (bytes, cached) = cx.update(|cx| held(&images, cx));
        assert_eq!(bytes, SPARE + one);
        assert_eq!(cached, SPARE / one + 1);

        // Their chat closes.
        drop(pictures);
        window
            .update(cx, |view, _, cx| {
                view.at = None;
                view.pictures.clear();
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        // An element's state goes with the update after its last frame.
        cx.update(|_| ());
        assert_eq!(cx.update(|cx| held(&images, cx)), (0, 0));
    }
}
