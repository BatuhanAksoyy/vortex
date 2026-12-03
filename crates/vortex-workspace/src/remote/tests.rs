//! The hub keeps remote control's state and runs its deploy.

use super::*;

#[gpui_kit::test]
fn the_state_is_kept_in_the_data_folder_and_only_the_dialog_changes_it(
    cx: &mut gpui_kit::TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx);
    });
    let hub = cx.update(|cx| hub(cx));
    let data = dir.path().to_path_buf();
    hub.update(cx, |hub, cx| hub.use_data_dir(data, cx));
    // With nothing chosen, the relay Vortex comes with is used.
    assert!(hub.read_with(cx, |hub, _| hub.uses_default()));
    // Pairing is by invitation, which the default relay also serves.
    hub.update(cx, Hub::create_invite).unwrap();
    let first = hub
        .read_with(cx, |hub, _| hub.link())
        .expect("an invitation");
    assert!(first.starts_with(vortex_remote::DEFAULT_RELAY), "{first}");
    assert!(hub.update(cx, |hub, cx| hub.set_relay("nope", cx)).is_err());
    hub.update(cx, |hub, cx| hub.set_relay("https://relay.example.dev", cx))
        .unwrap();
    assert_eq!(
        hub.read_with(cx, |hub, _| hub.link()),
        None,
        "the first code no longer fits"
    );
    assert!(!hub.read_with(cx, |hub, _| hub.uses_default()));
    hub.update(cx, Hub::create_invite).unwrap();
    let link = hub
        .read_with(cx, |hub, _| hub.link())
        .expect("an invitation");
    assert!(
        link.starts_with("https://relay.example.dev/#v=2&i="),
        "{link}"
    );
    hub.update(cx, Hub::create_invite).unwrap();
    let again = hub.read_with(cx, |hub, _| hub.link()).unwrap();
    assert_ne!(link, again, "a new invitation replaces the old");
    assert!(
        Saved::load(&dir.path().join(STATE_FILE)).pairing.is_none(),
        "an invitation is not kept"
    );
    hub.update(cx, |hub, cx| hub.set_relay("https://other.example.dev", cx))
        .unwrap();
    assert_eq!(
        hub.read_with(cx, |hub, _| hub.link()),
        None,
        "another relay ends it"
    );
    assert_eq!(hub.read_with(cx, |hub, _| hub.status()), Status::Off);
    hub.update(cx, |hub, cx| hub.set_enabled(true, cx)).unwrap();
    assert_eq!(hub.read_with(cx, |hub, _| hub.status()), Status::Unpaired);
    assert!(Saved::load(&dir.path().join(STATE_FILE)).enabled);
}

#[gpui_kit::test]
fn a_finished_deploy_gives_the_relay_and_turns_remote_control_on(
    cx: &mut gpui_kit::TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx);
    });
    let hub = cx.update(|cx| hub(cx));
    let data = dir.path().to_path_buf();
    hub.update(cx, |hub, cx| hub.use_data_dir(data, cx));
    let handle = gpui_kit::VisualContext::window_handle(cx.add_empty_window());
    let command = hub
        .update(cx, |hub, cx| hub.start_deploy(handle, cx))
        .unwrap();
    let events = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = events.clone();
    let _watch = cx.update(|cx| {
        cx.subscribe(&hub, move |_, _: &Deployed, _| {
            counted.set(counted.get() + 1);
        })
    });
    assert!(command.contains("wrangler@"), "{command}");
    assert!(
        dir.path().join("relay/src/worker.js").is_file(),
        "the files are written"
    );
    assert!(hub.read_with(cx, |hub, _| hub.deploying()));
    let reported = r#"{"type":"deploy","targets":["https://vortex-remote.me.workers.dev"]}"#;
    std::fs::write(
        dir.path()
            .join("relay")
            .join(vortex_remote::deploy::OUTPUT_FILE),
        reported,
    )
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    let (relay, enabled, deploying, old) = hub.read_with(cx, |hub, _| {
        (
            hub.relay().to_owned(),
            hub.enabled(),
            hub.deploying(),
            hub.relay_is_old(),
        )
    });
    assert_eq!(relay, "https://vortex-remote.me.workers.dev");
    assert!(enabled && !deploying && !old);
    assert_eq!(events.get(), 1, "the window that asked is told");
    let kept = Saved::load(&dir.path().join(STATE_FILE));
    assert_eq!(kept.deployed, vortex_remote::deploy::bundle_id());
}

#[gpui_kit::test]
fn nothing_is_sent_once_the_last_phone_has_gone(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx);
    });
    let hub = cx.update(|cx| hub(cx));
    hub.update(cx, |hub, cx| {
        hub.on_event(Event::PhoneJoined, cx);
        hub.watching = Some(EntityId::from(1_u64));
        assert!(hub.phone);
        hub.on_event(Event::PhoneLeft, cx);
        assert!(!hub.phone && hub.watching.is_none());
        hub.on_event(Event::Disconnected, cx);
        assert!(!hub.phone, "a lost relay has no phone either");
    });
}

/// What a phone attached goes with its message: a small picture as one, a
/// document saved where the agent reads it, and nothing it did not finish.
#[test]
fn attachments_go_with_the_message_as_pictures_or_saved_files() {
    use vortex_remote::uploads::Piece;

    let mut hub = Hub::default();
    let id = |name: &str| format!("{name}-{}", std::process::id());
    // `data` is base64: "cG5n" is `png`, "cGRm" is `pdf`.
    let piece = |upload: &str, name: &str, media_type: &str, data: &str| Piece {
        session: "c1".into(),
        upload: upload.to_owned(),
        name: name.into(),
        media_type: media_type.into(),
        part: 0,
        parts: 1,
        data: data.to_owned(),
    };
    let (photo, doc) = (id("photo"), id("doc"));
    hub.uploads
        .receive(&piece(&photo, "photo.png", "image/png", "cG5n"))
        .unwrap();
    hub.uploads
        .receive(&piece(&doc, "../notes.pdf", "application/pdf", "cGRm"))
        .unwrap();
    let message = hub
        .attached("c1", "look".into(), &[photo, doc.clone()])
        .unwrap();
    assert_eq!(message.text, "look");
    assert_eq!(message.pictures.len(), 1);
    assert_eq!(&*message.pictures[0].data, b"png");
    let root = std::env::temp_dir().join("vortex-phone");
    assert_eq!(message.files, [root.join(&doc).join("notes.pdf")]);
    assert_eq!(std::fs::read(&message.files[0]).unwrap(), b"pdf");
    std::fs::remove_dir_all(root.join(&doc)).unwrap();
    assert!(
        hub.attached("c1", "again".into(), &[doc]).is_err(),
        "sent once"
    );
}
