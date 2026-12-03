//! The sockets under the connection: addresses, TCP and TLS.

use std::{
    net::{TcpStream, ToSocketAddrs as _},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, anyhow};

/// Gives up on a host that does not answer after this long.
pub(super) const HANDSHAKE: Duration = Duration::from_secs(10);

pub(super) fn is_timeout(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// The host, port and whether TLS is used, of a `ws://` or `wss://` address.
pub(super) fn address(url: &str) -> anyhow::Result<(String, u16, bool)> {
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
pub(super) fn connect(host: &str, port: u16) -> anyhow::Result<TcpStream> {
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
pub(super) fn tls_config() -> anyhow::Result<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    let found = rustls_native_certs::load_native_certs();
    roots.add_parsable_certificates(found.certs);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

pub(super) fn tls_stream(
    host: &str,
    tcp: TcpStream,
) -> anyhow::Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>> {
    let config = tls_config()?;
    let name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|_| anyhow!("bad relay host"))?;
    let connection = rustls::ClientConnection::new(Arc::new(config), name)?;
    Ok(rustls::StreamOwned::new(connection, tcp))
}
