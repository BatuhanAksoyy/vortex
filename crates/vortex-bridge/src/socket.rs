//! The local socket the bridge speaks over. Windows has had Unix domain
//! sockets since Windows 10 1803, but the standard library offers them only
//! on Unix, so there they come from `uds_windows`.

#[cfg(unix)]
pub(crate) use std::os::unix::net::UnixListener as Listener;
#[cfg(unix)]
pub use std::os::unix::net::UnixStream as Stream;

#[cfg(windows)]
pub(crate) use uds_windows::UnixListener as Listener;
#[cfg(windows)]
pub use uds_windows::UnixStream as Stream;

/// Lets only this user open the socket. On Windows the socket file takes
/// its folder's access list, and the user's own data folder already lets
/// only them in.
#[cfg(unix)]
pub(crate) fn restrict(socket: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))
}

/// Longer, a socket's path does not fit the address it is bound to.
const MAX_PATH: usize = 100;

pub(crate) fn fits(socket: &std::path::Path) -> bool {
    socket.as_os_str().len() <= MAX_PATH
}
