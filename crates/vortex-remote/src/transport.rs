//! Vortex's end of the relay: a WebSocket kept open on a thread of its own,
//! reconnecting as it drops, carrying only encrypted frames.

use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs as _},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow};
use async_channel::{Receiver, Sender, TryRecvError};
use serde::{Serialize, de::DeserializeOwned};
use tungstenite::{Message, WebSocket};

use crate::{
    Channel, FromPhone, Invite, Pairing, Side, ToPhone,
    invite::{Claim, Grant},
};

/// How long a read waits, which is how often what Vortex wants to send is
/// looked at.
const POLL: Duration = Duration::from_millis(100);
/// Frames sent per poll, so a long transcript goes out under the relay's
/// limit of 100 a second (ten polls make a second) and stays queued meanwhile.
const BURST: usize = 5;
const HANDSHAKE: Duration = Duration::from_secs(10);
const KEEPALIVE: Duration = Duration::from_secs(25);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);
/// The relay's note that the phone connected, the cue to send it the state.
const PHONE_JOINED: &str = "phone-joined";
/// The relay's note that the last phone is gone, the cue to stop sending.
const PHONE_LEFT: &str = "phone-left";

/// What a phone that has closed the app may be woken for. The relay is told
/// only the kind; it sends the phone a push of its own, which says no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// An agent waits for the person to allow something or answer.
    Ask,
    /// A turn is over.
    Done,
}

impl Wake {
    fn note(self) -> &'static str {
        match self {
            Self::Ask => "notify:ask",
            Self::Done => "notify:done",
        }
    }
}

/// The close code the relay uses when another socket took this one's place.
const CLOSE_REPLACED: u16 = 4000;

/// What is queued for the relay.
enum Outgoing<O> {
    Message(O),
    Wake(Wake),
}

/// What happens at the relay, with `M` the messages the phone sends: a
/// pairing's, or an invitation's.
#[derive(Debug, PartialEq, Eq)]
pub enum Event<M = FromPhone> {
    /// The relay is reached.
    Connected,
    Disconnected,
    /// The phone is there, or came back, and knows nothing yet.
    PhoneJoined,
    /// The last phone went; what is sent now is read by nobody.
    PhoneLeft,
    Message(M),
    /// Another socket took this one's place in the room, which only
    /// someone who knows the room's name can do.
    Replaced,
}

/// The connection; it ends when this is dropped. `O` is what is sent to the
/// phone: a pairing's messages, or an invitation's grant.
pub struct Remote<O = ToPhone> {
    outgoing: Sender<Outgoing<O>>,
    stop: Arc<AtomicBool>,
}

impl Remote {
    /// Connects to `relay` for `pairing`, and keeps at it.
    pub fn start(pairing: &Pairing, relay: &str) -> anyhow::Result<(Self, Receiver<Event>)> {
        let url = pairing.socket_url(relay)?;
        let channel = Channel::new(pairing, Side::Desktop)?;
        Self::spawn(url, channel, false)
    }

    /// Asks the relay to wake a phone that has closed the app. Dropped while
    /// the relay is not reached: a push that late would be stale.
    pub fn wake(&self, wake: Wake) {
        let _ = self.outgoing.try_send(Outgoing::Wake(wake));
    }
}

impl Remote<Grant> {
    /// Waits in an invitation's room for a phone to ask to be let in. Like a
    /// pairing's it comes back after a drop, but not once the relay says
    /// another socket took its place: only someone who knows the room can
    /// have, and two ends taking the room from each other helps nobody.
    pub fn start_invite(
        invite: &Invite,
        relay: &str,
    ) -> anyhow::Result<(Self, Receiver<Event<Claim>>)> {
        let url = invite.socket_url(relay)?;
        let channel = Channel::for_invite(invite, Side::Desktop)?;
        Self::spawn(url, channel, true)
    }
}

impl<O: Serialize + Send + 'static> Remote<O> {
    fn spawn<M: DeserializeOwned + Send + Sync + 'static>(
        url: String,
        channel: Channel,
        yields_when_replaced: bool,
    ) -> anyhow::Result<(Self, Receiver<Event<M>>)> {
        let (outgoing, to_send) = async_channel::unbounded();
        let (events, received) = async_channel::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = Connection {
            url,
            channel,
            to_send,
            events,
            stop: stop.clone(),
            yields_when_replaced,
            replaced: false,
        };
        std::thread::Builder::new()
            .name("vortex-remote".to_owned())
            .spawn(move || thread.run())
            .context("cannot start the remote thread")?;
        Ok((Self { outgoing, stop }, received))
    }

    /// Sends `message` to the phone, if it is connected; otherwise it is
    /// dropped, as the phone is told everything again when it comes.
    pub fn send(&self, message: O) {
        let _ = self.outgoing.try_send(Outgoing::Message(message));
    }
}

impl<O> Drop for Remote<O> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Connection<O, M> {
    url: String,
    channel: Channel,
    to_send: Receiver<Outgoing<O>>,
    events: Sender<Event<M>>,
    stop: Arc<AtomicBool>,
    /// Whether to stay away once another socket has taken the room's place.
    yields_when_replaced: bool,
    replaced: bool,
}

impl<O: Serialize, M: DeserializeOwned + Send + Sync + 'static> Connection<O, M> {
    fn run(mut self) {
        let mut delay = FIRST_RETRY;
        while !self.stopped() {
            let started = Instant::now();
            if let Err(error) = self.once() {
                log::info!("the remote connection ended: {error:#}");
            }
            if self.events.try_send(Event::Disconnected).is_err()
                || (self.yields_when_replaced && self.replaced)
            {
                return;
            }
            // A connection that held for a while was a good one.
            if started.elapsed() > LAST_RETRY {
                delay = FIRST_RETRY;
            }
            self.wait(delay);
            delay = (delay * 2).min(LAST_RETRY);
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.events.is_closed()
    }

    /// Waits, throwing away what Vortex wanted to send meanwhile.
    fn wait(&self, delay: Duration) {
        let until = Instant::now() + delay;
        while Instant::now() < until && !self.stopped() {
            while self.to_send.try_recv().is_ok() {}
            std::thread::sleep(POLL);
        }
    }

    fn once(&mut self) -> anyhow::Result<()> {
        let (host, port, secure) = address(&self.url)?;
        let tcp = connect(&host, port)?;
        tcp.set_nodelay(true)?;
        tcp.set_read_timeout(Some(HANDSHAKE))?;
        let timeout = tcp.try_clone()?;
        if secure {
            let tls = tls_stream(&host, tcp)?;
            let (socket, _) = tungstenite::client(self.url.as_str(), tls)
                .map_err(|error| anyhow!("handshake: {error}"))?;
            self.pump(socket, &timeout)
        } else {
            let (socket, _) = tungstenite::client(self.url.as_str(), tcp)
                .map_err(|error| anyhow!("handshake: {error}"))?;
            self.pump(socket, &timeout)
        }
    }

    fn pump<S: Read + Write>(
        &mut self,
        mut socket: WebSocket<S>,
        timeout: &TcpStream,
    ) -> anyhow::Result<()> {
        timeout.set_read_timeout(Some(POLL))?;
        self.events.try_send(Event::Connected)?;
        let mut pinged = Instant::now();
        loop {
            if self.stopped() {
                let _ = socket.close(None);
                return Ok(());
            }
            if !self.read_one(&mut socket)? || !self.send_waiting(&mut socket)? {
                return Ok(());
            }
            if pinged.elapsed() > KEEPALIVE {
                socket.send(Message::Ping(Vec::new().into()))?;
                pinged = Instant::now();
            }
        }
    }

    /// Waits a moment for one message; false once the relay closed.
    fn read_one<S: Read + Write>(&mut self, socket: &mut WebSocket<S>) -> anyhow::Result<bool> {
        match socket.read() {
            Ok(Message::Binary(frame)) => self.received(&frame)?,
            Ok(Message::Text(note)) if note.as_str() == PHONE_JOINED => {
                self.events.try_send(Event::PhoneJoined)?;
            }
            Ok(Message::Text(note)) if note.as_str() == PHONE_LEFT => {
                self.events.try_send(Event::PhoneLeft)?;
            }
            Ok(Message::Close(frame)) => {
                self.closed_by_relay(frame.map(|frame| u16::from(frame.code)))?;
                return Ok(false);
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error)) if is_timeout(&error) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(true)
    }

    /// The relay closed the connection with `code`; being replaced is told, and
    /// remembered, for a connection that stays away once it has been.
    fn closed_by_relay(&mut self, code: Option<u16>) -> anyhow::Result<()> {
        if code == Some(CLOSE_REPLACED) {
            self.replaced = true;
            self.events.try_send(Event::Replaced)?;
        }
        Ok(())
    }

    /// Sends some of what Vortex has queued; false once Vortex stopped
    /// queueing.
    fn send_waiting<S: Read + Write>(&mut self, socket: &mut WebSocket<S>) -> anyhow::Result<bool> {
        for _ in 0..BURST {
            match self.to_send.try_recv() {
                Ok(Outgoing::Message(message)) => {
                    let json = serde_json::to_vec(&message)?;
                    let frame = self.channel.seal(&json)?;
                    socket.send(Message::binary(frame))?;
                }
                Ok(Outgoing::Wake(wake)) => socket.send(Message::text(wake.note()))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Closed) => return Ok(false),
            }
        }
        Ok(true)
    }

    /// A frame that does not open or does not read is not the phone's;
    /// it is dropped, and the connection goes on.
    fn received(&mut self, frame: &[u8]) -> anyhow::Result<()> {
        let message = self
            .channel
            .open(frame)
            .and_then(|plain| Ok(serde_json::from_slice::<M>(&plain)?));
        match message {
            Ok(message) => self.events.try_send(Event::Message(message))?,
            Err(error) => log::warn!("a frame from the relay was refused: {error:#}"),
        }
        Ok(())
    }
}

fn is_timeout(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// The host, port and whether TLS is used, of a `ws://` or `wss://` address.
fn address(url: &str) -> anyhow::Result<(String, u16, bool)> {
    let (secure, rest) = match url.strip_prefix("wss://") {
        Some(rest) => (true, rest),
        None => (
            false,
            url.strip_prefix("ws://")
                .context("not a WebSocket address")?,
        ),
    };
    let authority = rest.split(['/', '?']).next().unwrap_or(rest);
    let default = if secure { 443 } else { 80 };
    match authority.rsplit_once(':') {
        Some((host, port)) => Ok((host.to_owned(), port.parse().context("bad port")?, secure)),
        None => Ok((authority.to_owned(), default, secure)),
    }
}

/// Gives up on a host that does not answer, so dropping [`Remote`] does not
/// wait on it.
fn connect(host: &str, port: u16) -> anyhow::Result<TcpStream> {
    let addresses = (host, port)
        .to_socket_addrs()
        .context("cannot find the relay")?;
    let mut last = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, HANDSHAKE) {
            Ok(tcp) => return Ok(tcp),
            Err(error) => last = Some(error),
        }
    }
    Err(anyhow!(
        "cannot reach the relay: {}",
        last.map_or_else(|| "no address".to_owned(), |e| e.to_string())
    ))
}

/// The system's roots, with `ring` named outright so another crypto provider
/// turned on elsewhere in the build cannot make the choice ambiguous.
fn tls_config() -> anyhow::Result<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    let found = rustls_native_certs::load_native_certs();
    roots.add_parsable_certificates(found.certs);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

fn tls_stream(
    host: &str,
    tcp: TcpStream,
) -> anyhow::Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>> {
    let config = tls_config()?;
    let name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|_| anyhow!("bad relay host"))?;
    let connection = rustls::ClientConnection::new(Arc::new(config), name)?;
    Ok(rustls::StreamOwned::new(connection, tcp))
}

#[cfg(test)]
mod tests;
