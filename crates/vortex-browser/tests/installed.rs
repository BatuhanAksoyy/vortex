//! Drives the browser installed on this machine, in a profile of its own.
//! Passes without checking anything where there is none.

#[cfg(test)]
mod installed {
    use std::{path::Path, time::Duration};

    use async_channel::Receiver;
    use futures::executor::block_on;
    use vortex_browser::{
        Button, Chrome, Dialog, DialogKind, Frame, Key, Modifiers, MouseInput, MouseKind, Page,
        PageEvent, Profile, Viewport, find,
    };

    const VIEWPORT: Viewport = Viewport {
        width: 400,
        height: 300,
        phone: false,
    };
    const PAGE: &str = "<title>Vortex test</title><input autofocus><a href=/next target=_blank style='position:fixed;left:0;top:100px'>x</a><select style='position:fixed;left:0;top:140px' onchange='prompt(value)'><option value=one>One<optgroup label=More><option value=two>Two</select><input type=file style='position:fixed;left:0;top:180px' onchange='alert(files[0].name)'><script>console.log('ready', {a: 1});addEventListener('paste', e => alert(e.clipboardData.files[0].type))</script><p>hello</p>";

    /// The browser ends with the test, and its events with it, so a hang is a
    /// failure within `limit`.
    fn end_after(limit: Duration) {
        std::thread::spawn(move || {
            std::thread::sleep(limit);
            std::process::exit(1);
        });
    }

    async fn first_frame(page: &Page, events: &Receiver<PageEvent>) -> Frame {
        loop {
            match events.recv().await.unwrap() {
                PageEvent::Opened => while page.show().await.is_err() {},
                PageEvent::Frame(frame) => return frame,
                _ => {}
            }
        }
    }

    /// Goes on once the page's scripts ran, which focus the field.
    async fn loaded(events: &Receiver<PageEvent>) {
        while events.recv().await.unwrap() != PageEvent::Loading(false) {}
    }

    fn key(name: &str, typed: bool, modifiers: Modifiers) -> Key {
        Key {
            name: name.to_owned(),
            text: typed.then(|| name.to_owned()),
            modifiers,
            repeated: false,
        }
    }

    async fn open_popup(page: &Page, events: &Receiver<PageEvent>) {
        click(page, 4., 108.);
        let popup = loop {
            if let PageEvent::Popup(url) = events.recv().await.unwrap() {
                break url;
            }
        };
        assert_eq!(popup, "file:///next");
    }

    async fn type_and_select(page: &Page) {
        for letter in ["k", "ğ"] {
            let key = key(letter, true, Modifiers::default());
            page.key_down(&key);
            page.key_up(&key);
        }
        let select = if cfg!(target_os = "macos") {
            Modifiers::META
        } else {
            Modifiers::CONTROL
        };
        page.key_down(&key("a", false, select));
        // Keys are sent without waiting, so a busy Chrome may still be
        // typing when the selection is first read.
        let mut selection = String::new();
        for _ in 0..40 {
            selection = page.selection().await.unwrap();
            if selection == "kğ" {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(selection, "kğ");
    }

    fn click(page: &Page, x: f32, y: f32) {
        for kind in [MouseKind::Pressed, MouseKind::Released] {
            page.mouse(MouseInput {
                kind,
                x,
                y,
                button: Some(Button::Left),
                clicks: 1,
                modifiers: Modifiers::default(),
            });
        }
    }

    async fn choose_and_answer(page: &Page, events: &Receiver<PageEvent>) {
        click(page, 20., 148.);
        let select = loop {
            if let PageEvent::Select(select) = events.recv().await.unwrap() {
                break select;
            }
        };
        assert_eq!(select.choices[1].label, "Two");
        assert_eq!(select.choices[1].group.as_deref(), Some("More"));
        page.choose(&select, 1);
        let dialog = asked(events).await;
        assert_eq!((dialog.kind, &*dialog.message), (DialogKind::Prompt, "two"));
        page.answer_dialog(true, "ok");
        while events.recv().await.unwrap() != PageEvent::DialogClosed {}
    }

    async fn asked(events: &Receiver<PageEvent>) -> Dialog {
        loop {
            if let PageEvent::Dialog(dialog) = events.recv().await.unwrap() {
                return dialog;
            }
        }
    }

    async fn hand_over(page: &Page, events: &Receiver<PageEvent>, file: &Path) {
        click(page, 20., 190.);
        let node = loop {
            if let PageEvent::ChooseFiles { node, .. } = events.recv().await.unwrap() {
                break node;
            }
        };
        page.give_files(node, &[file.to_path_buf()]);
        assert_eq!(asked(events).await.message, "page.html");
        page.answer_dialog(true, "");
        page.paste_image("image/png", b"not read");
        assert_eq!(asked(events).await.message, "image/png");
        page.answer_dialog(true, "");
    }

    async fn pick_and_read(page: &Page, events: &Receiver<PageEvent>) {
        page.pick(true);
        // The pointer picks from the next frame on, which a picture waits for.
        page.screenshot().await.unwrap();
        page.mouse(MouseInput {
            kind: MouseKind::Moved,
            x: 20.,
            y: 148.,
            button: None,
            clicks: 0,
            modifiers: Modifiers::default(),
        });
        click(page, 20., 148.);
        let node = loop {
            match events.recv().await.unwrap() {
                PageEvent::Picked(node) => break node,
                PageEvent::Console(entry) => assert_eq!(entry.text, "ready {a: 1}"),
                _ => {}
            }
        };
        page.pick(false);
        let element = page.element(node).await.unwrap();
        assert_eq!(element.name, "select");
        assert_eq!(element.selector, "html > body > select");
        let picture = page.element_screenshot(node).await.unwrap();
        assert_eq!(&picture.data[1..4], b"PNG");
        let page_picture = page.screenshot().await.unwrap();
        assert!(page_picture.data.len() > picture.data.len());
    }

    async fn exchange(page: &Page, events: &Receiver<PageEvent>, file: &Path) {
        open_popup(page, events).await;
        choose_and_answer(page, events).await;
        hand_over(page, events, file).await;
        pick_and_read(page, events).await;
        read_and_act(page).await;
    }

    async fn read_and_act(page: &Page) {
        let value = "document.querySelector('input').value";
        assert_eq!(
            page.evaluate(&format!("{value} = 'old'; 1 + 1"))
                .await
                .unwrap(),
            "2"
        );
        assert_eq!(
            page.evaluate("Promise.resolve({a: 1})").await.unwrap(),
            r#"{"a":1}"#
        );
        assert!(page.evaluate("throw new Error('no')").await.is_err());
        let outline = page.snapshot().await.unwrap();
        assert!(outline.contains("- combobox"), "{outline}");
        let field = outline
            .lines()
            .find(|line| line.contains("- textbox"))
            .unwrap();
        let target = field.split("[ref=").nth(1).unwrap().trim_end_matches(']');
        let target = target.parse().unwrap();
        page.click_node(target).await.unwrap();
        page.fill_node(target, "new").await.unwrap();
        assert_eq!(page.evaluate(value).await.unwrap(), "new");
        assert!(page.loaded().await);
    }

    /// As a browser with a window: sign-in pages turn others away.
    async fn named_as_chrome(page: &Page) {
        assert_eq!(page.evaluate("navigator.webdriver").await.unwrap(), "false");
        let brands = "navigator.userAgentData.brands.map(b => b.brand).join()";
        let brands = page.evaluate(brands).await.unwrap();
        assert!(brands.contains("Google Chrome"), "{brands}");
        let agent = page.evaluate("navigator.userAgent").await.unwrap();
        assert!(!agent.contains("Headless"), "{agent}");
    }

    async fn drive(chrome: &Chrome, file: &Path) {
        let (page, events) = chrome.open_page(VIEWPORT).await.unwrap();
        let url = format!("file://{}", file.display());
        page.navigate(&url).await.unwrap();
        let frame = first_frame(&page, &events).await;
        assert_eq!(&frame.jpeg[..2], [0xff, 0xd8], "a JPEG");
        page.acknowledge(&frame);
        page.reload();
        loaded(&events).await;
        let history = page.history().await.unwrap();
        assert_eq!(history.title, "Vortex test");
        assert!(!history.can_go_back());
        named_as_chrome(&page).await;
        type_and_select(&page).await;
        exchange(&page, &events, file).await;
        assert!(page.navigate("http://127.0.0.1:1/").await.is_err());
    }

    /// `openssl s_server` serving `dir` over HTTPS with a certificate of its
    /// own; `None` without `openssl`.
    fn self_signed_server(dir: &Path) -> Option<(std::process::Child, u16)> {
        let made = std::process::Command::new("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            ])
            .args([
                "-subj",
                "/CN=localhost",
                "-keyout",
                "key.pem",
                "-out",
                "cert.pem",
            ])
            .current_dir(dir)
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        assert!(made.success());
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let server = std::process::Command::new("openssl")
            .args([
                "s_server", "-quiet", "-WWW", "-cert", "cert.pem", "-key", "key.pem",
            ])
            .args(["-accept", &port.to_string()])
            .current_dir(dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Some((server, port))
    }

    /// The page's title once it is `wanted`, or after a second as it is.
    async fn settled_title(page: &Page, wanted: &str) -> String {
        let mut title = String::new();
        for _ in 0..10 {
            title = page.evaluate("document.title").await.unwrap();
            if title == wanted {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        title
    }

    /// The title of the page at `url` once a frame told it `framed`. The
    /// frame's server may still be starting, so the page is loaded again.
    async fn framed_title(chrome: &Chrome, url: &str) -> String {
        let (page, _events) = chrome.open_page(VIEWPORT).await.unwrap();
        let mut title = String::new();
        for _ in 0..20 {
            page.navigate(url).await.unwrap();
            title = settled_title(&page, "framed").await;
            if title == "framed" {
                break;
            }
        }
        title
    }

    /// A local service with a self-signed certificate loads in a frame, as
    /// it does in a browser with a window once its warning is passed.
    #[test]
    fn a_frame_of_a_self_signed_local_service_loads() {
        let Some(browser) = find() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let Some((mut server, port)) = self_signed_server(dir.path()) else {
            return;
        };
        end_after(Duration::from_secs(60));
        let inner = "<script>parent.postMessage('framed', '*')</script>";
        std::fs::write(dir.path().join("inner.html"), inner).unwrap();
        let outer = format!(
            "<title>waiting</title><iframe src='https://localhost:{port}/inner.html'></iframe>\
             <script>addEventListener('message', e => document.title = e.data)</script>"
        );
        let file = dir.path().join("outer.html");
        std::fs::write(&file, outer).unwrap();
        let chrome = Chrome::launch(
            &browser,
            &Profile::claim(&dir.path().join("profile")).unwrap(),
            1.0,
        )
        .unwrap();
        let url = format!("file://{}", file.display());
        let title = block_on(framed_title(&chrome, &url));
        let _ = server.kill();
        assert_eq!(title, "framed");
    }

    /// Logs 240 megabytes, a little at a time.
    const LOGGING: &str = "<script>let i = 0; (function log() { console.log(Array.from({length: 1e5}, (_, k) => k + .5)); if (++i < 300) setTimeout(log, 1); else console.log('done'); })()</script>";

    async fn heap_after_logging(chrome: &Chrome, file: &Path) -> u64 {
        let (page, events) = chrome.open_page(VIEWPORT).await.unwrap();
        page.navigate(&format!("file://{}", file.display()))
            .await
            .unwrap();
        loop {
            if let PageEvent::Console(entry) = events.recv().await.unwrap()
                && entry.text == "done"
            {
                return page.metrics().await.unwrap().heap_used;
            }
        }
    }

    #[test]
    fn a_page_does_not_keep_what_it_logged() {
        let Some(browser) = find() else {
            return;
        };
        end_after(Duration::from_secs(60));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("logging.html");
        std::fs::write(&file, LOGGING).unwrap();
        let chrome = Chrome::launch(
            &browser,
            &Profile::claim(&dir.path().join("profile")).unwrap(),
            1.0,
        )
        .unwrap();
        let heap = block_on(heap_after_logging(&chrome, &file));
        assert!(heap < 120_000_000, "{heap} bytes");
    }

    #[test]
    fn a_page_is_drawn_and_typed_into() {
        let Some(browser) = find() else {
            return;
        };
        end_after(Duration::from_secs(60));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("page.html");
        std::fs::write(&file, PAGE).unwrap();
        let chrome = Chrome::launch(
            &browser,
            &Profile::claim(&dir.path().join("profile")).unwrap(),
            2.0,
        )
        .unwrap();
        block_on(drive(&chrome, &file));
    }
}
