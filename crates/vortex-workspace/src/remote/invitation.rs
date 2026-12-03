//! Pairing a phone through an invitation: the code the dialog shows is an
//! invitation that lives for minutes, and a phone that uses it is let in
//! only when the user allows it, with a pairing made then.
//!
//! The state machine is plain data, so each way an invitation can end is
//! tried without a socket; the hub's part is to carry it out.

use std::time::{Duration, Instant};

use async_channel::Receiver;
use gpui_kit::{Context, Task, WeakEntity};
use vortex_remote::{
    Event, Invite, Pairing, Remote,
    invite::{self, Claim, Grant},
};

use super::Hub;

mod machine;
use machine::Machine;
pub use machine::{End, Phase};

/// How long an invitation lasts.
pub const LIFETIME: Duration = Duration::from_secs(300);
/// How long Vortex waits, after allowing a phone, for it to turn up with what
/// it was given; the pairing before stays until then.
const GRANT_WAIT: Duration = Duration::from_secs(120);

/// What the dialog is told of the invitation.
#[derive(Clone, Debug)]
pub struct InviteView {
    pub phase: Phase,
    /// The link the QR code carries, while the invitation can be scanned.
    pub link: Option<String>,
    pub left: Duration,
    /// Whether the relay is reached; the code works only once it is.
    pub online: bool,
}

struct Live {
    invite: Invite,
    machine: Machine,
    relay: String,
    deadline: Instant,
    online: bool,
    /// Dropped once the invitation is over, which closes its room.
    remote: Option<Remote<Grant>>,
    _events: Task<()>,
    _clock: Task<()>,
}

/// A pairing made for a phone that was allowed, and waiting in its room for
/// the phone's first message before it replaces the one before.
struct Pending {
    pairing: Pairing,
    _remote: Remote,
    _events: Task<()>,
    _give_up: Task<()>,
}

#[derive(Default)]
pub(super) struct Invitations {
    live: Option<Live>,
    pending: Option<Pending>,
}

impl Invitations {
    /// Once the invitation is over, its room is closed and a pairing waiting
    /// for the phone allowed is dropped, so what the dialog says is true.
    fn settle(&mut self) {
        if self.live.as_ref().is_some_and(|live| !live.machine.live()) {
            if let Some(live) = &mut self.live {
                live.remote = None;
            }
            self.pending = None;
        }
    }
}

/// How often the connection's events are looked at. They are polled rather
/// than awaited so that nothing wakes the hub from the connection's own
/// thread, which keeps a test's clock the only thing that moves it; a tenth of
/// a second is nothing beside a person answering a prompt.
const POLL: Duration = Duration::from_millis(100);

/// Carries each event of `events` to the hub, as `apply` says, until the hub
/// is gone or the connection is.
fn follow<M: Send + 'static>(
    cx: &mut Context<Hub>,
    events: Receiver<Event<M>>,
    apply: fn(&mut Hub, &Event<M>, &mut Context<Hub>),
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            if !deliver(&this, cx, &events, apply) {
                return;
            }
        }
    })
}

/// Hands the hub what has come; false once the hub or the connection is gone.
fn deliver<M>(
    this: &WeakEntity<Hub>,
    cx: &mut gpui_kit::AsyncApp,
    events: &Receiver<Event<M>>,
    apply: fn(&mut Hub, &Event<M>, &mut Context<Hub>),
) -> bool {
    while let Some(next) = next(events) {
        let Ok(event) = next else {
            return false;
        };
        if this.update(cx, |this, cx| apply(this, &event, cx)).is_err() {
            return false;
        }
    }
    true
}

/// The next event waiting, `Some(Err(()))` once there will be no more.
fn next<M>(events: &Receiver<Event<M>>) -> Option<Result<Event<M>, ()>> {
    match events.try_recv() {
        Ok(event) => Some(Ok(event)),
        Err(async_channel::TryRecvError::Empty) => None,
        Err(async_channel::TryRecvError::Closed) => Some(Err(())),
    }
}

/// Tells the hub the time every second, until the hub is gone.
fn keep_time(cx: &mut Context<Hub>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let running = this.update(cx, |this, cx| this.tick(Instant::now(), cx));
            if !running.unwrap_or(false) {
                return;
            }
        }
    })
}

impl Hub {
    /// Starts an invitation, which ends any before it; the pairing there is
    /// is not touched until a phone is allowed.
    pub fn create_invite(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let relay = self.saved.in_use().to_owned();
        anyhow::ensure!(!relay.is_empty(), "set the relay address first");
        self.invitations = Invitations::default();
        let invite = Invite::generate()?;
        let (remote, events) = Remote::start_invite(&invite, &relay)?;
        let task = follow(cx, events, Self::on_invite_event);
        let clock = keep_time(cx);
        self.invitations.live = Some(Live {
            invite,
            machine: Machine::new(),
            relay,
            deadline: Instant::now() + LIFETIME,
            online: false,
            remote: Some(remote),
            _events: task,
            _clock: clock,
        });
        cx.notify();
        Ok(())
    }

    /// What the dialog shows of the invitation, if there is one.
    #[must_use]
    pub fn invitation(&self) -> Option<InviteView> {
        let live = self.invitations.live.as_ref()?;
        let scannable = matches!(live.machine.phase(), Phase::Open | Phase::Scanned);
        Some(InviteView {
            phase: live.machine.phase().clone(),
            link: scannable.then(|| live.invite.link(&live.relay)),
            left: live.deadline.saturating_duration_since(Instant::now()),
            online: live.online,
        })
    }

    /// Whether a phone is paired.
    #[must_use]
    pub fn paired(&self) -> bool {
        self.saved.pairing.is_some()
    }

    /// The link the QR code carries, while an invitation can be scanned.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        self.invitation()?.link
    }

    pub fn cancel_invite(&mut self, cx: &mut Context<Self>) {
        self.invitations = Invitations::default();
        cx.notify();
    }

    pub fn deny_invite(&mut self, cx: &mut Context<Self>) {
        if let Some(live) = &mut self.invitations.live {
            live.machine.deny();
        }
        self.invitations.settle();
        cx.notify();
    }

    /// The user allows the phone that asked: it is handed a pairing made now,
    /// sealed to its request. The pairing before stays until that phone has
    /// shown up with it.
    pub fn allow_invite(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let relay = self.saved.in_use().to_owned();
        let Some(live) = &mut self.invitations.live else {
            anyhow::bail!("there is no invitation");
        };
        anyhow::ensure!(
            live.online,
            "the relay is not reached, so the phone could not hear"
        );
        let Some(nonce) = live.machine.allow() else {
            anyhow::bail!("no phone is asking");
        };
        let pairing = Pairing::generate()?;
        let sealed = invite::seal_grant(&live.invite, &nonce, &pairing)?;
        if let Some(remote) = &live.remote {
            remote.send(Grant::PairGrant { sealed });
        }
        let (remote, events) = Remote::start(&pairing, &relay)?;
        let task = follow(cx, events, Self::on_pending_event);
        let give_up = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GRANT_WAIT).await;
            let _ = this.update(cx, Self::give_up_pending);
        });
        self.invitations.pending = Some(Pending {
            pairing,
            _remote: remote,
            _events: task,
            _give_up: give_up,
        });
        cx.notify();
        Ok(())
    }

    pub(crate) fn on_invite_event(&mut self, event: &Event<Claim>, cx: &mut Context<Self>) {
        let Some(live) = &mut self.invitations.live else {
            return;
        };
        match event {
            Event::Connected => {
                live.online = true;
                live.machine.connected();
            }
            Event::Disconnected => live.online = false,
            Event::PhoneJoined => live.machine.joined(),
            Event::Message(claim) => live.machine.claimed(&live.invite, claim),
            Event::Replaced => live.machine.replaced(),
            Event::PhoneLeft => {}
        }
        self.invitations.settle();
        cx.notify();
    }

    /// Time has come to `now`: an invitation past its life ends. Whether
    /// there is anything left to time.
    pub(super) fn tick(&mut self, now: Instant, cx: &mut Context<Self>) -> bool {
        let Some(live) = &mut self.invitations.live else {
            return false;
        };
        if now >= live.deadline {
            live.machine.expire();
        }
        let running = live.machine.live();
        self.invitations.settle();
        cx.notify();
        running
    }

    /// The phone that was allowed came with its first message: the pairing
    /// made for it takes the place of the one before.
    fn on_pending_event(&mut self, event: &Event, cx: &mut Context<Self>) {
        if !matches!(event, Event::Message(_)) {
            return;
        }
        let Some(pending) = self.invitations.pending.take() else {
            return;
        };
        let pairing = pending.pairing.clone();
        drop(pending);
        let saved = self.change(
            |saved| {
                saved.pairing = Some(pairing);
                Ok(())
            },
            cx,
        );
        match saved {
            Ok(()) => self.invitations = Invitations::default(),
            Err(error) => {
                if let Some(live) = &mut self.invitations.live {
                    live.machine.not_saved(format!("{error:#}"));
                }
                self.invitations.settle();
            }
        }
        cx.notify();
    }

    fn give_up_pending(&mut self, cx: &mut Context<Self>) {
        if self.invitations.pending.take().is_some() {
            if let Some(live) = &mut self.invitations.live {
                live.machine.no_phone();
            }
            self.invitations.settle();
            cx.notify();
        }
    }

    /// An invitation made through another relay than the one in use is moot.
    pub(super) fn settle_invitations(&mut self) {
        let relay = self.saved.in_use();
        if self
            .invitations
            .live
            .as_ref()
            .is_some_and(|live| live.relay != relay)
        {
            self.invitations = Invitations::default();
        }
    }
}

#[cfg(test)]
mod tests;
