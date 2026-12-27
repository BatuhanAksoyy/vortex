//! The connection to the relay, against a relay of the test's own.

use std::net::TcpListener;

use super::*;

#[test]
fn the_tls_settings_are_made_with_ring() {
    assert!(tls_config().is_ok());
}

#[test]
fn addresses_are_split_into_host_port_and_security() {
    let wss = address("wss://r.dev/room/x?role=desktop").unwrap();
    assert_eq!(wss, ("r.dev".to_owned(), 443, true));
    let local = address("ws://127.0.0.1:8787/room/x").unwrap();
    assert_eq!(local, ("127.0.0.1".to_owned(), 8787, false));
    assert!(address("http://r.dev").is_err());
}

/// A relay that holds one socket, as the Worker does for the desktop.
#[test]
fn frames_go_both_ways_encrypted_and_a_joined_phone_is_noticed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let pairing = Pairing::generate().unwrap();
    let mut phone = Channel::new(&pairing, Side::Phone).unwrap();
    let sent = serde_json::to_vec(&FromPhone::Watch {
        session: "s1".into(),
    })
    .unwrap();
    let frame = phone.seal(&sent).unwrap();
    let relay = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        socket.send(Message::text(PHONE_JOINED)).unwrap();
        socket.send(Message::binary(vec![1, 2, 3])).unwrap();
        socket.send(Message::binary(frame)).unwrap();
        socket.send(Message::text(PHONE_LEFT)).unwrap();
        let mut replies = Vec::new();
        while replies.len() < 30 {
            replies.push(socket.read().unwrap());
        }
        replies
            .into_iter()
            .filter(Message::is_binary)
            .map(Message::into_data)
            .collect::<Vec<_>>()
    });
    let relay_url = format!("http://127.0.0.1:{port}");
    let (remote, events) = Remote::start(&pairing, &relay_url).unwrap();
    let wait = || events.recv_blocking().unwrap();
    assert_eq!(wait(), Event::Connected);
    assert_eq!(wait(), Event::PhoneJoined);
    assert_eq!(
        wait(),
        Event::Message(FromPhone::Watch {
            session: "s1".into()
        }),
        "a frame that does not open is dropped, not fatal"
    );
    assert_eq!(
        wait(),
        Event::PhoneLeft,
        "the relay says the last phone went"
    );
    for _ in 0..30 {
        remote.send(ToPhone::Sessions {
            sessions: Vec::new(),
            harnesses: Vec::new(),
            projects: Vec::new(),
            closes: false,
        });
    }
    let replies = relay.join().unwrap();
    assert_eq!(replies.len(), 30, "a long queue is sent, a few at a time");
    for reply in replies {
        let plain = phone.open(&reply).unwrap();
        assert_eq!(
            plain,
            br#"{"type":"sessions","sessions":[],"harnesses":[]}"#
        );
    }
}

/// Vortex's end against the real relay, with a phone in node: the same
/// bytes through the Worker as a person's phone would send them, from the
/// invitation's request to a message in the pairing it was handed.
#[test]
#[ignore = "needs a relay: `cd web && npm run dev`, or VORTEX_TEST_RELAY"]
fn a_phone_in_node_is_let_in_by_an_invitation_and_talks_to_vortex_through_the_real_relay() {
    let origin =
        std::env::var("VORTEX_TEST_RELAY").unwrap_or_else(|_| "http://localhost:8787".to_owned());
    let origin = origin.as_str();
    let invite = Invite::generate().unwrap();
    let (invitation, claims) = Remote::start_invite(&invite, origin).unwrap();
    assert_eq!(claims.recv_blocking().unwrap(), Event::Connected);
    let phone = std::process::Command::new("node")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../web/scripts/phone.mjs"
        ))
        .arg(invite.link(origin))
        .arg(origin)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let nonce = loop {
        match claims.recv_blocking().unwrap() {
            Event::PhoneJoined => {}
            Event::Message(Claim::PairClaim { nonce, .. }) => {
                break crate::invite::parse_nonce(&nonce).unwrap();
            }
            other => panic!("unexpected {other:?}"),
        }
    };
    let pairing = Pairing::generate().unwrap();
    let (remote, events) = Remote::start(&pairing, origin).unwrap();
    invitation.send(Grant::PairGrant {
        sealed: crate::invite::seal_grant(&invite, &nonce, &pairing).unwrap(),
    });
    assert_eq!(events.recv_blocking().unwrap(), Event::Connected);
    loop {
        match events.recv_blocking().unwrap() {
            Event::PhoneJoined => {}
            Event::Message(message) => {
                assert_eq!(
                    message,
                    FromPhone::Watch {
                        session: "s1".into()
                    }
                );
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    remote.send(ToPhone::Sessions {
        sessions: Vec::new(),
        harnesses: Vec::new(),
        projects: Vec::new(),
        closes: false,
    });
    let output = phone.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        r#"{"type":"sessions","sessions":[],"harnesses":[]}"#
    );
}

#[test]
fn a_wake_reaches_the_relay_as_a_word_of_text_and_nothing_more() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let pairing = Pairing::generate().unwrap();
    let relay = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        let first = socket.read().unwrap();
        let second = socket.read().unwrap();
        (first, second)
    });
    let relay_url = format!("http://127.0.0.1:{port}");
    let (remote, events) = Remote::start(&pairing, &relay_url).unwrap();
    assert_eq!(events.recv_blocking().unwrap(), Event::Connected);
    remote.wake(Wake::Ask);
    remote.wake(Wake::Done);
    let (first, second) = relay.join().unwrap();
    assert_eq!(first, Message::text("notify:ask"));
    assert_eq!(second, Message::text("notify:done"));
}

/// An invitation's room: the phone's request arrives, a grant goes back, and
/// a connection the relay closes as replaced is the end of it, not a cue to
/// come back.
#[test]
fn an_invitation_hears_one_request_answers_it_and_does_not_come_back_once_replaced() {
    use tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let invite = Invite::generate().unwrap();
    let mut phone = Channel::for_invite(&invite, Side::Phone).unwrap();
    let nonce = [5; crate::invite::NONCE_BYTES];
    let claim = Claim::PairClaim {
        name: "Pixel".into(),
        nonce: base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, nonce),
    };
    let frame = phone.seal(&serde_json::to_vec(&claim).unwrap()).unwrap();
    let relay = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        socket.send(Message::text(PHONE_JOINED)).unwrap();
        socket.send(Message::binary(frame)).unwrap();
        let grant = loop {
            let message = socket.read().unwrap();
            if message.is_binary() {
                break message.into_data();
            }
        };
        socket
            .close(Some(CloseFrame {
                code: CloseCode::from(4000),
                reason: "replaced by a newer connection".into(),
            }))
            .unwrap();
        // The desktop must not knock again: a second connection would be
        // accepted here.
        listener.set_nonblocking(true).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2500));
        (grant, listener.accept().is_ok())
    });
    let relay_url = format!("http://127.0.0.1:{port}");
    let (remote, events) = Remote::start_invite(&invite, &relay_url).unwrap();
    let wait = || events.recv_blocking().unwrap();
    assert_eq!(wait(), Event::Connected);
    assert_eq!(wait(), Event::PhoneJoined);
    assert_eq!(wait(), Event::Message(claim));
    let granted = Pairing::generate().unwrap();
    remote.send(Grant::PairGrant {
        sealed: crate::invite::seal_grant(&invite, &nonce, &granted).unwrap(),
    });
    assert_eq!(wait(), Event::Replaced);
    assert_eq!(wait(), Event::Disconnected);
    let (grant, came_back) = relay.join().unwrap();
    assert!(!came_back, "an invitation's connection is not tried again");
    let plain = phone.open(&grant).unwrap();
    let Grant::PairGrant { sealed } = serde_json::from_slice(&plain).unwrap();
    assert_eq!(
        crate::invite::open_grant(&invite, &nonce, &sealed).unwrap(),
        granted
    );
}

/// A network that goes away leaves the socket open on this end. The connection
/// must notice that nothing, not even an answer to a ping, comes back, and
/// make a new one.
#[test]
fn a_relay_that_goes_quiet_is_given_up_on_and_tried_again() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let pairing = Pairing::generate().unwrap();
    let relay = std::thread::spawn(move || {
        // Accepts, and then says and hears nothing, as a dead network does.
        let (stream, _) = listener.accept().unwrap();
        let socket = tungstenite::accept(stream).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2500));
        drop(socket);
        listener.accept().is_ok()
    });
    let relay_url = format!("http://127.0.0.1:{port}");
    let timing = Timing {
        keepalive: std::time::Duration::from_millis(150),
        dead_after: std::time::Duration::from_millis(600),
    };
    let url = pairing.socket_url(&relay_url).unwrap();
    let channel = Channel::new(&pairing, Side::Desktop).unwrap();
    let (_remote, events) =
        Remote::<ToPhone>::spawn::<FromPhone>(url, channel, false, timing).unwrap();
    assert_eq!(events.recv_blocking().unwrap(), Event::Connected);
    let started = std::time::Instant::now();
    assert_eq!(events.recv_blocking().unwrap(), Event::Disconnected);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "given up on while the socket was still open"
    );
    assert!(relay.join().unwrap(), "and a new connection is made");
}

/// The relay answers pings, which is what keeps a quiet connection from being
/// taken for a dead one.
#[test]
#[ignore = "needs a relay: `cd web && npm run dev`, or VORTEX_TEST_RELAY"]
fn a_quiet_connection_to_the_real_relay_is_not_taken_for_dead() {
    let origin =
        std::env::var("VORTEX_TEST_RELAY").unwrap_or_else(|_| "http://localhost:8787".to_owned());
    let pairing = Pairing::generate().unwrap();
    let timing = Timing {
        keepalive: std::time::Duration::from_millis(300),
        dead_after: std::time::Duration::from_millis(1500),
    };
    let url = pairing.socket_url(&origin).unwrap();
    let channel = Channel::new(&pairing, Side::Desktop).unwrap();
    let (_remote, events) =
        Remote::<ToPhone>::spawn::<FromPhone>(url, channel, false, timing).unwrap();
    assert_eq!(events.recv_blocking().unwrap(), Event::Connected);
    std::thread::sleep(std::time::Duration::from_secs(6));
    assert!(
        events.try_recv().is_err(),
        "nothing happened in six quiet seconds"
    );
}
