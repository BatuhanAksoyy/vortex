//! What a terminal does and is called: the command that runs in it or ran
//! last, how that ended, and the name the user gave it.

/// How the last command stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Command {
    #[default]
    None,
    Running(String),
    /// With the code it ended with.
    Ended(String, i32),
}

/// What a tab shows of it, for a glance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Running,
    Done,
    Failed,
}

#[derive(Default)]
pub(super) struct Work {
    pub name: Option<String>,
    command: Command,
    /// What the program names the window; only kept while one runs, once
    /// the shell tells when that is, as prompts often set one too.
    title: Option<String>,
    /// Whether the shell tells what it runs.
    told: bool,
    /// Whether a command ended while the user looked elsewhere.
    unseen: bool,
}

impl Work {
    pub fn titled(&mut self, title: Option<String>) {
        if !self.told || matches!(self.command, Command::Running(_)) {
            self.title = title;
        }
    }

    pub fn ran(&mut self, line: String) {
        self.told = true;
        self.unseen = false;
        self.title = None;
        // The agent's is known whole, which the shell tells only a line of.
        if !matches!(self.command, Command::Running(_)) {
            self.command = Command::Running(line);
        }
    }

    pub fn ended(&mut self, code: i32) {
        self.told = true;
        self.title = None;
        if let Command::Running(line) = std::mem::take(&mut self.command) {
            self.command = Command::Ended(line, code);
            self.unseen = true;
        }
    }

    /// `command` was typed for the agent.
    pub fn typed(&mut self, command: &str) {
        let line = command.lines().next().unwrap_or(command);
        self.command = Command::Running(line.to_owned());
        self.unseen = false;
    }

    /// The user sees the terminal now.
    pub fn look(&mut self) {
        self.unseen = false;
    }

    /// Whether the shell tells when its commands end.
    pub fn is_told(&self) -> bool {
        self.told
    }

    pub fn running(&self) -> Option<&str> {
        match &self.command {
            Command::Running(line) => Some(line),
            _ => None,
        }
    }

    /// The command that runs, when the shell said which.
    pub fn named(&self) -> Option<&str> {
        self.running().filter(|line| !line.is_empty())
    }

    /// What the last command ended with, if it did.
    pub fn code(&self) -> Option<i32> {
        match self.command {
            Command::Ended(_, code) => Some(code),
            _ => None,
        }
    }

    /// `for_agent`: the terminal is there for the agent's command, which
    /// names it also once it ended.
    pub fn label(&self, for_agent: bool) -> String {
        let title = self.title.as_ref();
        let command = match &self.command {
            Command::Running(line) => Some(title.filter(|_| self.told).unwrap_or(line)),
            Command::Ended(line, _) if for_agent => Some(line),
            _ => None,
        };
        let command = command.filter(|line| !line.is_empty());
        let label = self.name.as_ref().or(command).or(title);
        label.cloned().unwrap_or_else(|| {
            let shell = self.told.then(shell_name).flatten();
            shell.unwrap_or_else(|| "Terminal".to_owned())
        })
    }

    /// The user's own commands leave no mark once they were seen: many end
    /// with a code that is no failure.
    pub fn mark(&self, for_agent: bool) -> Option<Mark> {
        match &self.command {
            Command::Running(_) => self.told.then_some(Mark::Running),
            Command::Ended(_, 0) => self.unseen.then_some(Mark::Done),
            Command::Ended(..) => (self.unseen || for_agent).then_some(Mark::Failed),
            Command::None => None,
        }
    }

    /// How it stands in words, for the agent; `None` when nobody knows.
    pub fn said(&self) -> Option<String> {
        match &self.command {
            Command::Running(_) if self.told => Some("still running".to_owned()),
            Command::Ended(_, code) => Some(format!("exited with code {code}")),
            Command::None if self.told => Some("at its prompt".to_owned()),
            _ => None,
        }
    }
}

/// Such as `bash`.
fn shell_name() -> Option<String> {
    let shell = std::env::var_os("SHELL")?;
    let name = std::path::Path::new(&shell).file_name()?;
    Some(name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told() -> Work {
        let mut work = Work::default();
        work.ended(0);
        work
    }

    #[test]
    fn a_command_names_the_tab_while_it_runs() {
        let mut work = told();
        let idle = work.label(false);
        work.titled(Some("me@home: ~".into()));
        assert_eq!(work.label(false), idle, "the prompt's title is left out");
        work.ran("npm run dev".into());
        assert_eq!(work.label(false), "npm run dev");
        assert_eq!(work.mark(false), Some(Mark::Running));
        work.titled(Some("vite".into()));
        assert_eq!(work.label(false), "vite", "the program knows better");
        work.ended(1);
        assert_eq!(work.label(false), idle);
        assert_eq!(work.label(true), "npm run dev", "the agent's stays named");
    }

    #[test]
    fn how_a_command_ended_stays_until_it_was_seen() {
        let mut work = told();
        work.ran("make".into());
        work.ended(2);
        assert_eq!(work.mark(false), Some(Mark::Failed));
        assert_eq!(work.said().as_deref(), Some("exited with code 2"));
        work.look();
        assert_eq!(work.mark(false), None);
        assert_eq!(work.mark(true), Some(Mark::Failed));
    }

    #[test]
    fn a_shell_that_tells_nothing_keeps_the_agents_command() {
        let mut work = Work::default();
        assert_eq!(work.label(true), "Terminal");
        work.typed("bun dev\nmore");
        assert_eq!(work.label(true), "bun dev");
        assert_eq!((work.mark(true), work.said()), (None, None));
    }

    #[test]
    fn a_command_the_shell_does_not_name_runs_without_one() {
        let mut work = told();
        let idle = work.label(false);
        work.ran(String::new());
        assert_eq!(work.label(false), idle);
        assert_eq!(work.mark(false), Some(Mark::Running));
        assert_eq!(work.named(), None, "nothing to run again");
        work.titled(Some("vite".into()));
        assert_eq!(work.label(false), "vite");
    }

    #[test]
    fn a_name_given_comes_first() {
        let mut work = told();
        work.name = Some("server".into());
        work.ran("npm run dev".into());
        assert_eq!(work.label(false), "server");
    }
}
