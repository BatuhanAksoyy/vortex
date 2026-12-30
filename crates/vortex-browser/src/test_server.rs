//! A page served on this machine, for tests that need an origin, which a
//! file lacks.

use std::{
    io::{Read as _, Write as _},
    net::TcpListener,
    time::Duration,
};

use async_channel::Receiver;
use futures::executor::block_on;

use crate::{
    Button, Chrome, Modifiers, MouseInput, MouseKind, Page, PageEvent, Profile, Viewport, find,
};

/// Serves `page` at every path; the origin it is served from.
pub fn serve(page: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{page}",
                page.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    origin
}

/// A page of the browser installed on this machine, open at a page served
/// as `serve` does.
pub struct Visit {
    pub chrome: Chrome,
    pub page: Page,
    pub events: Receiver<PageEvent>,
    pub origin: String,
    _profile: tempfile::TempDir,
}

pub const VIEWPORT: Viewport = Viewport {
    width: 400,
    height: 300,
    phone: false,
};

/// Opens `page`; `None` where no browser is installed. The test ends with a
/// failure when it hangs.
pub fn visit(page: &'static str) -> Option<Visit> {
    let browser = find()?;
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        std::process::exit(1);
    });
    let origin = serve(page);
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::claim(&dir.path().join("profile")).unwrap();
    let chrome = Chrome::launch(&browser, &profile, 1.0).unwrap();
    let (page, events) = block_on(chrome.open_page(VIEWPORT)).unwrap();
    block_on(page.navigate(&format!("{origin}/"))).unwrap();
    // The blank page it starts with loads as well.
    for awaited in [PageEvent::Opened, PageEvent::Loading(false)] {
        while events.recv_blocking().unwrap() != awaited {}
    }
    Some(Visit {
        chrome,
        page,
        events,
        origin,
        _profile: dir,
    })
}

impl Visit {
    /// Presses the mouse where a user would, which lets the page do more
    /// than it may by itself.
    pub fn click(&self, x: f32, y: f32) {
        for kind in [MouseKind::Pressed, MouseKind::Released] {
            self.page.mouse(MouseInput {
                kind,
                x,
                y,
                button: Some(Button::Left),
                clicks: 1,
                modifiers: Modifiers::default(),
            });
        }
    }

    /// What `wanted` makes of the first event it takes.
    pub fn wait_for<T>(&self, wanted: impl Fn(PageEvent) -> Option<T>) -> T {
        loop {
            if let Some(found) = wanted(self.events.recv_blocking().unwrap()) {
                return found;
            }
        }
    }
}
