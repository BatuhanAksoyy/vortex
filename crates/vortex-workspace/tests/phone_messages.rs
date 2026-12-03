//! What the phone writes and answers reaches the session it names, through
//! the hub, as the user's own would.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod phone_messages {
    use gpui_kit::TestAppContext;
    use vortex_remote::FromPhone;

    use super::common::{Stored, labels, no_accounts, open_in, spawned};

    fn send(session: &str, text: &str) -> FromPhone {
        FromPhone::Send {
            session: session.to_owned(),
            text: text.to_owned(),
            attachments: Vec::new(),
        }
    }

    #[gpui_kit::test]
    fn a_message_from_the_phone_reaches_the_session_it_names(cx: &mut TestAppContext) {
        let backend = Stored::default();
        let window = open_in(
            cx,
            backend.clone(),
            None,
            no_accounts(),
            Some(env!("CARGO_MANIFEST_DIR").into()),
        );
        let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
        let session = hub.read_with(cx, |hub, _| hub.session_ids()).remove(0);
        // The chat starts its agent when it opens.
        let started = spawned(&backend);

        hub.update(cx, |hub, cx| {
            hub.handle(send("no-such-session", "to nobody"), cx)
        });
        cx.run_until_parked();
        assert_eq!(
            labels(cx, window, "to nobody"),
            0,
            "a closed session takes nothing"
        );
        assert_eq!(spawned(&backend), started, "and starts nothing");

        hub.update(cx, |hub, cx| {
            hub.handle(send(&session, "from the phone"), cx)
        });
        cx.run_until_parked();
        assert_eq!(
            labels(cx, window, "from the phone"),
            1,
            "the named one gets it"
        );

        // Allowing what is not asked changes nothing, and does not fail.
        let answer = FromPhone::Answer {
            session,
            request: "not-asked".to_owned(),
            allow: true,
        };
        hub.update(cx, |hub, cx| hub.handle(answer, cx));
        cx.run_until_parked();
        assert_eq!(labels(cx, window, "from the phone"), 1);
    }
}
