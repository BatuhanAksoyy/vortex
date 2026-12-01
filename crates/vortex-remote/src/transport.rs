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
use tungstenite::{Message, WebSocket};

use crate::{Channel, FromPhone, Pairing, Side, ToPhone};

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

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The relay is reached.
    Connected,
    Disconnected,
    /// The phone is there, or came back, and knows nothing yet.
    PhoneJoined,
    Message(FromPhone),
}

/// The connection; it ends when this is dropped.
pub struct Remote {
    outgoing: Sender<ToPhone>,
    stop: Arc<AtomicBool>,
}

impl Remote {
    /// Connects to `relay` for `pairing`, and keeps at it.
    pub fn start(pairing: &Pairing, relay: &str) -> anyhow::Result<(Self, Receiver<Event>)> {
        let url = pairing.socket_url(relay)?;
        let channel = Channel::new(pairing, Side::Desktop)?;
        let (outgoing, to_send) = async_channel::unbounded();
        let (events, received) = async_channel::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = Connection {
            url,
            channel,
            to_send,
            events,
            stop: stop.clone(),
        };
        std::thread::Builder::new()
            .name("vortex-remote".to_owned())
            .spawn(move || thread.run())
            .context("cannot start the remote thread")?;
        Ok((Self { outgoing, stop }, received))
    }

    /// Sends `message` to the phone, if it is connected; otherwise it is
    /// dropped, as the phone is told everything again when it comes.
    pub fn send(&self, message: ToPhone) {
        let _ = self.outgoing.try_send(message);
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Connection {
    url: String,
    channel: Channel,
    to_send: Receiver<ToPhone>,
    events: Sender<Event>,
    stop: Arc<AtomicBool>,
}

impl Connection {
    fn run(mut self) {
        let mut delay = FIRST_RETRY;
        while !self.stopped() {
            let started = Instant::now();
            if let Err(error) = self.once() {
                log::info!("the remote connection ended: {error:#}");
            }
            if self.events.try_send(Event::Disconnected).is_err() {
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
            Ok(Message::Close(_)) => return Ok(false),
            Ok(_) => {}
            Err(tungstenite::Error::Io(error)) if is_timeout(&error) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(true)
    }

    /// Sends some of what Vortex has queued; false once Vortex stopped
    /// queueing.
    fn send_waiting<S: Read + Write>(&mut self, socket: &mut WebSocket<S>) -> anyhow::Result<bool> {
        for _ in 0..BURST {
            match self.to_send.try_recv() {
                Ok(message) => {
                    let json = serde_json::to_vec(&message)?;
                    let frame = self.channel.seal(&json)?;
                    socket.send(Message::binary(frame))?;
                }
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
            .and_then(|plain| Ok(serde_json::from_slice::<FromPhone>(&plain)?));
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
mod tests {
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
        for _ in 0..30 {
            remote.send(ToPhone::Sessions {
                sessions: Vec::new(),
            });
        }
        let replies = relay.join().unwrap();
        assert_eq!(replies.len(), 30, "a long queue is sent, a few at a time");
        for reply in replies {
            let plain = phone.open(&reply).unwrap();
            assert_eq!(plain, br#"{"type":"sessions","sessions":[]}"#);
        }
    }

    /// Vortex's end against the real relay, with a phone in node: the same
    /// bytes through the Worker, as a person's phone would send them.
    #[test]
    #[ignore = "needs a local relay: `cd web && npm run dev`"]
    fn a_phone_in_node_and_the_real_relay_talk_to_vortex() {
        let origin = "http://localhost:8787";
        let pairing = Pairing::generate().unwrap();
        let (remote, events) = Remote::start(&pairing, origin).unwrap();
        assert_eq!(events.recv_blocking().unwrap(), Event::Connected);
        let phone = std::process::Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../web/scripts/phone.mjs"
            ))
            .arg(pairing.link(origin))
            .arg(origin)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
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
        });
        let output = phone.wait_with_output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            r#"{"type":"sessions","sessions":[]}"#
        );
    }
}
