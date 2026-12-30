//! One Vortex per data folder. A second start hands what it was asked for to
//! the Vortex already running there and ends, so the same windows and
//! conversations are not opened twice.

use std::{
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context as _;
use async_channel::{Receiver, Sender};

use crate::socket::{self, Listener, Stream};

/// A build from source keeps to itself, so it can be tried beside the
/// installed Vortex that is used to write it.
const NAME: &str = if cfg!(debug_assertions) {
    "instance-debug"
} else {
    "instance"
};
/// How long the running Vortex may take to say it heard.
const PATIENCE: Duration = Duration::from_secs(2);
const HEARD: &str = "heard";

/// What a second start asks of the Vortex that runs: to come to the front,
/// with `folder` open if one was given, and `file` in the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub folder: Option<PathBuf>,
    pub file: Option<PathBuf>,
}

/// Being the Vortex that second starts turn to, until dropped.
pub struct Instance {
    socket: PathBuf,
}

pub enum Claim {
    /// No other Vortex runs; the starts it hears of come in here.
    First(Instance, Receiver<Start>),
    /// Another one runs, and has been told.
    Told,
}

impl Instance {
    /// Hands `start` to the Vortex that keeps its data in `dir`, or becomes
    /// that Vortex when none runs.
    pub fn claim(dir: &Path, start: &Start) -> anyhow::Result<Claim> {
        let socket = place(dir);
        if let Ok(running) = Stream::connect(&socket) {
            tell(running, start).context("the Vortex that runs does not answer")?;
            return Ok(Claim::Told);
        }
        if let Some(parent) = socket.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Left by a Vortex that ended without cleaning up.
        let _ = std::fs::remove_file(&socket);
        let listener = Listener::bind(&socket)
            .with_context(|| format!("cannot listen at {}", socket.display()))?;
        #[cfg(unix)]
        socket::restrict(&socket)?;
        let (starts, received) = async_channel::unbounded();
        std::thread::spawn(move || {
            let streams = listener.incoming().flatten();
            for error in streams.filter_map(|stream| hear(stream, &starts).err()) {
                log::warn!("a second start was not understood: {error:#}");
            }
        });
        Ok(Claim::First(Self { socket }, received))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

fn place(dir: &Path) -> PathBuf {
    let socket = dir.join(format!("{NAME}.sock"));
    if socket::fits(&socket) {
        return socket;
    }
    let mut hasher = DefaultHasher::new();
    dir.hash(&mut hasher);
    std::env::temp_dir().join(format!("vortex-{NAME}-{:x}.sock", hasher.finish()))
}

fn tell(mut stream: Stream, start: &Start) -> anyhow::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let folder = start.folder.as_deref().map(Path::to_string_lossy);
    let file = start.file.as_deref().map(Path::to_string_lossy);
    let asked = serde_json::json!({ "folder": folder, "file": file });
    writeln!(stream, "{asked}")?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    anyhow::ensure!(answer.trim() == HEARD, "it said {answer:?}");
    Ok(())
}

fn hear(mut stream: Stream, starts: &Sender<Start>) -> anyhow::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    BufReader::new(stream.try_clone()?).read_line(&mut line)?;
    let asked: serde_json::Value = serde_json::from_str(&line)?;
    let path = |key: &str| asked[key].as_str().map(PathBuf::from);
    let start = Start {
        folder: path("folder"),
        file: path("file"),
    };
    // Answered only once passed on: a Vortex that is ending must not take a
    // start it will not act on.
    starts.send_blocking(start)?;
    writeln!(stream, "{HEARD}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(claim: Claim) -> (Instance, Receiver<Start>) {
        match claim {
            Claim::First(instance, starts) => (instance, starts),
            Claim::Told => panic!("another Vortex answered"),
        }
    }

    #[test]
    fn a_second_start_is_handed_to_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let none = Start::default();
        let (_instance, starts) = first(Instance::claim(dir.path(), &none).unwrap());
        let folder = Start {
            folder: Some(dir.path().join("a project")),
            file: Some(dir.path().join("a project/notes.txt")),
        };
        for second in [none, folder] {
            let claim = Instance::claim(dir.path(), &second).unwrap();
            assert!(matches!(claim, Claim::Told));
            assert_eq!(starts.recv_blocking().unwrap(), second);
        }
    }

    #[test]
    fn the_next_start_takes_over_from_one_that_ended() {
        let dir = tempfile::tempdir().unwrap();
        let none = Start::default();
        let (ended, _) = first(Instance::claim(dir.path(), &none).unwrap());
        drop(ended);
        let (crashed, _starts) = first(Instance::claim(dir.path(), &none).unwrap());
        drop(crashed);
        std::fs::write(place(dir.path()), "").unwrap();
        first(Instance::claim(dir.path(), &none).unwrap());
    }
}
