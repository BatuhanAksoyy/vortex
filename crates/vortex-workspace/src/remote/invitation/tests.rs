//! How an invitation goes, and ends, without a relay: the machine on its own,
//! and the hub carrying it out with the events a relay would bring.

use gpui_kit::Entity;
use vortex_remote::{FromPhone, Saved};

use super::*;
use crate::remote::{STATE_FILE, hub, init};

fn invite() -> Invite {
    Invite::from_parts([7; 16], [8; 32])
}

/// The base64 of sixteen bytes that are all `3`, and of all `4`.
const THREES: &str = "AwMDAwMDAwMDAwMDAwMDAw";
const FOURS: &str = "BAQEBAQEBAQEBAQEBAQEBA";

fn claim(name: &str, nonce: &str) -> Claim {
    Claim::PairClaim {
        name: name.to_owned(),
        nonce: nonce.to_owned(),
    }
}

fn asked() -> Machine {
    let mut machine = Machine::new();
    machine.joined();
    machine.claimed(&invite(), &claim("Pixel", THREES));
    machine
}

#[test]
fn a_phone_opens_the_invitation_asks_and_is_allowed() {
    let mut machine = Machine::new();
    assert_eq!(machine.phase(), &Phase::Open);
    machine.joined();
    assert_eq!(machine.phase(), &Phase::Scanned);
    machine.claimed(&invite(), &claim("  Pixel\u{7} ", THREES));
    let code = invite::code(&invite(), &[3; 16]).unwrap();
    assert_eq!(
        machine.phase(),
        &Phase::Asked {
            name: "Pixel".to_owned(),
            code
        },
        "the name is cleaned, and the code is the one the phone works out"
    );
    assert_eq!(machine.allow(), Some([3; 16]));
    assert_eq!(machine.phase(), &Phase::Allowed);
    assert_eq!(machine.allow(), None, "an allowance is spent once");
}

#[test]
fn only_the_first_request_is_heard_and_a_second_phone_closes_the_invitation() {
    let mut machine = asked();
    machine.claimed(&invite(), &claim("Someone else", FOURS));
    assert!(matches!(machine.phase(), Phase::Asked { name, .. } if name == "Pixel"));
    machine.joined();
    assert_eq!(machine.phase(), &Phase::Ended(End::SecondPhone));
    assert_eq!(machine.allow(), None, "an ended invitation allows nothing");
}

#[test]
fn a_desktop_that_reconnects_meets_the_same_phone_again_and_that_is_not_a_second_one() {
    let mut machine = Machine::new();
    machine.connected();
    machine.joined();
    machine.claimed(&invite(), &claim("Pixel", THREES));
    // The relay drops and comes back: the phone is still there, and it is told again.
    machine.connected();
    machine.joined();
    assert!(
        matches!(machine.phase(), Phase::Asked { name, .. } if name == "Pixel"),
        "the same request still waits"
    );
    machine.joined();
    assert_eq!(
        machine.phase(),
        &Phase::Ended(End::SecondPhone),
        "a second phone on one connection is another"
    );
}

#[test]
fn a_request_with_no_good_nonce_is_not_heard() {
    let mut machine = Machine::new();
    machine.claimed(
        &invite(),
        &Claim::PairClaim {
            name: "x".into(),
            nonce: "AA".into(),
        },
    );
    assert_eq!(machine.phase(), &Phase::Open);
}

#[test]
fn denying_and_running_out_end_it_but_not_once_allowed() {
    let mut machine = asked();
    machine.deny();
    assert_eq!(machine.phase(), &Phase::Ended(End::Denied));

    let mut machine = Machine::new();
    machine.deny();
    assert_eq!(
        machine.phase(),
        &Phase::Open,
        "nobody asked, nothing to deny"
    );
    machine.expire();
    assert_eq!(machine.phase(), &Phase::Ended(End::Expired));
    machine.replaced();
    assert_eq!(
        machine.phase(),
        &Phase::Ended(End::Expired),
        "an end is not replaced"
    );

    let mut machine = asked();
    machine.allow();
    machine.expire();
    machine.replaced();
    assert_eq!(
        machine.phase(),
        &Phase::Allowed,
        "once allowed, only a second phone ends it"
    );
    machine.joined();
    assert_eq!(machine.phase(), &Phase::Ended(End::SecondPhone));
}

#[test]
fn taking_the_rooms_place_ends_an_invitation_that_was_not_yet_allowed() {
    let mut machine = asked();
    machine.replaced();
    assert_eq!(machine.phase(), &Phase::Ended(End::Replaced));
}

#[test]
fn the_phone_allowed_that_never_comes_leaves_the_end_to_say_so() {
    let mut machine = asked();
    machine.allow();
    machine.no_phone();
    assert_eq!(machine.phase(), &Phase::Ended(End::NoPhone));
}

/// A hub with a relay that is never reached, and a phone paired before.
fn hub_with_a_phone(
    cx: &mut gpui_kit::TestAppContext,
) -> (Entity<Hub>, tempfile::TempDir, Pairing) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx);
    });
    let dir = tempfile::tempdir().unwrap();
    let hub = cx.update(|cx| hub(cx));
    let data = dir.path().to_path_buf();
    hub.update(cx, |hub, cx| hub.use_data_dir(data, cx));
    hub.update(cx, |hub, cx| hub.set_relay("http://127.0.0.1:1", cx))
        .unwrap();
    let old = Pairing::generate().unwrap();
    let kept = old.clone();
    hub.update(cx, |hub, cx| {
        hub.change(
            |saved| {
                saved.pairing = Some(kept);
                Ok(())
            },
            cx,
        )
    })
    .unwrap();
    (hub, dir, old)
}

fn phase(hub: &Entity<Hub>, cx: &gpui_kit::TestAppContext) -> Option<Phase> {
    hub.read_with(cx, |hub, _| hub.invitation().map(|view| view.phase))
}

fn asks(hub: &Entity<Hub>, cx: &mut gpui_kit::TestAppContext) {
    hub.update(cx, |hub, cx| {
        hub.on_invite_event(&Event::Connected, cx);
        hub.on_invite_event(&Event::PhoneJoined, cx);
        hub.on_invite_event(&Event::Message(claim("Pixel", THREES)), cx);
    });
}

#[gpui_kit::test]
fn an_invitation_carries_its_own_link_and_leaves_the_pairing_alone(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (hub, dir, old) = hub_with_a_phone(cx);
    hub.update(cx, Hub::create_invite).unwrap();
    let link = hub
        .read_with(cx, |hub, _| hub.link())
        .expect("a link to scan");
    assert!(link.starts_with("http://127.0.0.1:1/#v=2&i="), "{link}");
    assert!(!link.contains("room="), "the permanent secret is not in it");
    assert_eq!(phase(&hub, cx), Some(Phase::Open));
    let kept = Saved::load(&dir.path().join(STATE_FILE));
    assert_eq!(
        kept.pairing,
        Some(old),
        "making an invitation unpairs nobody"
    );
    hub.update(cx, Hub::create_invite).unwrap();
    assert_ne!(
        hub.read_with(cx, |hub, _| hub.link()),
        Some(link),
        "a new one replaces the old"
    );
    hub.update(cx, Hub::cancel_invite);
    assert_eq!(phase(&hub, cx), None);
    assert_eq!(hub.read_with(cx, |hub, _| hub.link()), None);
}

#[gpui_kit::test]
fn the_pairing_before_goes_only_once_the_phone_allowed_has_spoken(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (hub, dir, old) = hub_with_a_phone(cx);
    hub.update(cx, Hub::create_invite).unwrap();
    asks(&hub, cx);
    assert!(matches!(phase(&hub, cx), Some(Phase::Asked { .. })));
    hub.update(cx, Hub::allow_invite).unwrap();
    assert_eq!(phase(&hub, cx), Some(Phase::Allowed));
    let kept = Saved::load(&dir.path().join(STATE_FILE));
    assert_eq!(kept.pairing, Some(old.clone()), "allowed is not yet paired");
    hub.update(cx, |hub, cx| hub.on_pending_event(&Event::PhoneJoined, cx));
    assert_eq!(
        Saved::load(&dir.path().join(STATE_FILE)).pairing,
        Some(old.clone()),
        "arriving in the room is not speaking in it"
    );
    let message = Event::Message(FromPhone::Watch {
        session: String::new(),
    });
    hub.update(cx, |hub, cx| hub.on_pending_event(&message, cx));
    let paired = Saved::load(&dir.path().join(STATE_FILE)).pairing;
    assert!(
        paired.is_some() && paired != Some(old),
        "the new pairing took its place"
    );
    assert_eq!(phase(&hub, cx), None, "the invitation is spent");
}

#[gpui_kit::test]
fn a_phone_allowed_that_never_comes_leaves_the_pairing_before(cx: &mut gpui_kit::TestAppContext) {
    let (hub, dir, old) = hub_with_a_phone(cx);
    hub.update(cx, Hub::create_invite).unwrap();
    asks(&hub, cx);
    hub.update(cx, Hub::allow_invite).unwrap();
    hub.update(cx, Hub::give_up_pending);
    assert_eq!(phase(&hub, cx), Some(Phase::Ended(End::NoPhone)));
    assert_eq!(Saved::load(&dir.path().join(STATE_FILE)).pairing, Some(old));
}

#[gpui_kit::test]
fn denied_second_phone_replaced_and_expired_invitations_pair_nobody(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (hub, dir, old) = hub_with_a_phone(cx);
    hub.update(cx, Hub::create_invite).unwrap();
    asks(&hub, cx);
    hub.update(cx, Hub::deny_invite);
    assert_eq!(phase(&hub, cx), Some(Phase::Ended(End::Denied)));
    assert!(hub.update(cx, Hub::allow_invite).is_err());

    hub.update(cx, Hub::create_invite).unwrap();
    asks(&hub, cx);
    hub.update(cx, |hub, cx| hub.on_invite_event(&Event::PhoneJoined, cx));
    assert_eq!(phase(&hub, cx), Some(Phase::Ended(End::SecondPhone)));

    hub.update(cx, Hub::create_invite).unwrap();
    hub.update(cx, |hub, cx| hub.on_invite_event(&Event::Replaced, cx));
    assert_eq!(phase(&hub, cx), Some(Phase::Ended(End::Replaced)));

    hub.update(cx, Hub::create_invite).unwrap();
    hub.update(cx, |hub, cx| hub.tick(Instant::now() + LIFETIME, cx));
    assert_eq!(phase(&hub, cx), Some(Phase::Ended(End::Expired)));
    assert_eq!(
        hub.read_with(cx, |hub, _| hub.link()),
        None,
        "an ended invitation shows no code"
    );
    assert_eq!(Saved::load(&dir.path().join(STATE_FILE)).pairing, Some(old));
}

#[gpui_kit::test]
fn another_relay_makes_the_invitation_moot(cx: &mut gpui_kit::TestAppContext) {
    let (hub, _dir, _) = hub_with_a_phone(cx);
    hub.update(cx, Hub::create_invite).unwrap();
    hub.update(cx, |hub, cx| hub.set_relay("http://127.0.0.1:2", cx))
        .unwrap();
    assert_eq!(phase(&hub, cx), None);
}
