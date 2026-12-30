//! What the user's shell is given so it tells of each command it runs and
//! how it ended. It tells by setting the window's title to a mark, which
//! goes no further than the emulator: other terminals show unknown titles,
//! so what runs inside, such as tmux, does not get these.
//!
//! bash takes its hooks from the environment, fish as an option, and zsh
//! only from a startup file, which hands on to the user's own. A shell set
//! up to drop the hooks, and one not known here, tells nothing.

use std::path::{Path, PathBuf};

use alacritty_terminal::tty;

use crate::TerminalEvent;

const MARK: &str = "vortex:";

const BASH_PROMPT: &str = r#"printf "\033]2;vortex:ended;%s;%s\007" "$?" "$PWD"; export -n PROMPT_COMMAND PS0; _vortex_last=$(HISTTIMEFORMAT= history 1)"#;
/// The line comes from the history, where bash puts it before it runs. A
/// line can be kept out of it, as one that starts with a space often is; the
/// last one there is then another command, and no name is told. Where lines
/// are only left out for being the same again, the last one is this one too.
const BASH_RUN: &str = r#"$(last=$(HISTTIMEFORMAT= history 1); read -r _ line <<<"$last"
if [[ $last == "$_vortex_last" ]] && [[ :$HISTCONTROL: == *:ignore@(space|both):* || -n $HISTIGNORE || ! -o history ]]; then line=; fi
printf "\033]2;vortex:ran;%s\007" "$line")"#;
const FISH: &str = r#"function __vortex_ran --on-event fish_preexec
printf "\033]2;vortex:ran;%s\007" (string split \n -- "$argv[1]")[1]
end
function __vortex_ended --on-event fish_postexec
printf "\033]2;vortex:ended;%s;%s\007" $status "$PWD"
end"#;
/// Read in place of the user's `.zshenv`, which it reads itself; every other
/// startup file is found where it always was.
const ZSH: &str = r#"if [[ -n "$VORTEX_ZDOTDIR" ]]; then export ZDOTDIR="$VORTEX_ZDOTDIR"; else unset ZDOTDIR; fi
unset VORTEX_ZDOTDIR
if [[ -o interactive ]]; then
  _vortex_ran() { printf '\033]2;vortex:ran;%s\007' "${1%%$'\n'*}" }
  _vortex_ended() { printf '\033]2;vortex:ended;%s;%s\007' "$?" "$PWD" }
  preexec_functions+=(_vortex_ran)
  precmd_functions=(_vortex_ended $precmd_functions)
fi
[[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]] && source "${ZDOTDIR:-$HOME}/.zshenv"
:
"#;

/// How the shell is started.
#[derive(Default)]
pub(crate) struct Integration {
    pub env: Vec<(String, String)>,
    /// `None` starts the user's shell the usual way.
    pub shell: Option<tty::Shell>,
}

/// For the shell at `path`; `scripts` is where a file for it may be put.
pub(crate) fn of(path: &str, scripts: Option<&Path>) -> Integration {
    let set = |pairs: &[(&str, &str)]| Integration {
        env: (pairs.iter())
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        shell: None,
    };
    match Path::new(path).file_name().and_then(|name| name.to_str()) {
        Some("bash") => set(&[("PROMPT_COMMAND", BASH_PROMPT), ("PS0", BASH_RUN)]),
        Some("zsh") => {
            let Some(folder) = scripts.and_then(zsh_folder) else {
                return Integration::default();
            };
            let own = std::env::var("ZDOTDIR").unwrap_or_default();
            set(&[
                ("ZDOTDIR", &folder.to_string_lossy()),
                ("VORTEX_ZDOTDIR", &own),
            ])
        }
        Some("fish") => {
            let args = ["-l", "-C", FISH].map(str::to_owned).to_vec();
            Integration {
                env: Vec::new(),
                shell: Some(tty::Shell::new(path.to_owned(), args)),
            }
        }
        _ => Integration::default(),
    }
}

/// The folder with [`ZSH`] in it, made if it is not there.
fn zsh_folder(scripts: &Path) -> Option<PathBuf> {
    let folder = scripts.join("zsh");
    let file = folder.join(".zshenv");
    if std::fs::read_to_string(&file).is_ok_and(|text| text == ZSH) {
        return Some(folder);
    }
    let written = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, ZSH));
    written.is_ok().then_some(folder)
}

/// What a title means when it is one of the marks.
pub(crate) fn told(title: &str) -> Option<TerminalEvent> {
    let mark = title.strip_prefix(MARK)?;
    if let Some(line) = mark.strip_prefix("ran;") {
        return Some(TerminalEvent::Ran(line.trim().to_owned()));
    }
    let (code, folder) = mark.strip_prefix("ended;")?.split_once(';')?;
    Some(TerminalEvent::Ended {
        code: code.parse().ok()?,
        folder: folder.into(),
    })
}
