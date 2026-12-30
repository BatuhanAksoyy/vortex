use futures::executor::block_on;

use crate::{
    PageEvent, Popup,
    test_server::{VIEWPORT, Visit, visit},
};

/// The same page at every address: a sign-in window at `/login`, which
/// tells its opener and closes, and else a page with buttons that open it.
const PAGE: &str = "<style>button { position: fixed; left: 0; width: 200px; height: 40px }</style>\
    <button style='top: 0' onclick=\"window.open('/login', 'l', 'width=300,height=200')\">1</button>\
    <button style='top: 50px' onclick=\"const w = window.open(''); setTimeout(() => w.location = '/report', 100)\">2</button>\
    <script>\
    if (location.pathname === '/login') { opener.postMessage('code', location.origin); setTimeout(close, 500); }\
    addEventListener('message', e => document.title = e.data);\
    if (location.search) window.open('/unasked');\
    </script>";

fn opened(visit: &Visit) -> Popup {
    visit.wait_for(|event| match event {
        PageEvent::Popup(popup) => Some(popup),
        _ => None,
    })
}

#[test]
fn a_window_stays_tied_to_the_page_that_opened_it() {
    let Some(visit) = visit(PAGE) else {
        return;
    };
    visit.click(20., 20.);
    let popup = opened(&visit);
    let (_page, events) = block_on(visit.chrome.take_in(popup, VIEWPORT)).unwrap();
    let mut shown = false;
    while let Ok(event) = events.recv_blocking() {
        shown |= event == PageEvent::Opened;
    }
    assert!(shown, "it opened, and closed itself");
    let title = block_on(visit.page.evaluate("document.title")).unwrap();
    assert_eq!(title, "code");

    visit.click(20., 70.);
    let popup = opened(&visit);
    let (page, _events) = block_on(visit.chrome.take_in(popup, VIEWPORT)).unwrap();
    let report = format!("{}/report", visit.origin);
    while block_on(page.history()).unwrap().url != report {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn a_window_nobody_asked_for_is_blocked() {
    let Some(visit) = visit(PAGE) else {
        return;
    };
    block_on(visit.page.navigate(&format!("{}/?open", visit.origin))).unwrap();
    let told = visit.wait_for(|event| match event {
        PageEvent::Console(entry) => Some(entry.text),
        PageEvent::Popup(_) => Some("a window".to_owned()),
        _ => None,
    });
    assert!(told.contains("/unasked"), "{told}");
}

/// A page there at once was missed, and never drawn.
#[test]
fn a_page_that_answers_at_once_is_told_of() {
    let Some(visit) = visit(PAGE) else {
        return;
    };
    for _ in 0..10 {
        let (page, events) = block_on(visit.chrome.open_page(VIEWPORT)).unwrap();
        block_on(page.navigate(&format!("{}/", visit.origin))).unwrap();
        while events.recv_blocking().unwrap() != PageEvent::Opened {}
    }
}
