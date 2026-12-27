<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-horizontal-dark.svg">
    <img src="assets/brand/lockup-horizontal-light.svg" alt="Vortex" width="320">
  </picture>
</p>

<p align="center">
  A native IDE for working with Claude Code, Codex, OpenCode and Antigravity side by side.
</p>

<p align="center">
  <a href="https://github.com/BatuhanAksoyy/vortex/releases/latest"><img src="https://img.shields.io/github/v/release/BatuhanAksoyy/vortex?label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey" alt="macOS, Linux and Windows">
  <img src="https://img.shields.io/badge/rust-1.100-orange" alt="Rust 1.100">
</p>

---

Vortex runs coding agents through their local command-line tools. Open two
chats side by side, give each a separate Git worktree, then review both diffs
in the same window. Vortex is built in Rust with GPUI.

[Download Vortex](https://github.com/BatuhanAksoyy/vortex/releases/latest) ·
[Release notes](CHANGELOG.md) · [Build from source](#from-source)

## Start your first chat

1. [Install Vortex](#install) and put at least one of these commands on your
   `PATH`.

   | Agent | Command |
   |---|---|
   | Claude Code | `claude` |
   | Codex | `codex` |
   | OpenCode | `opencode` |
   | Antigravity | `agy` |

2. Open a project. In the chat's account menu, choose an agent and sign in
   if needed. For OpenCode, you can also connect a provider through the terminal.
3. Choose a model in the composer and send a prompt. To resume earlier work,
   search past conversations by message content from the chat tab.

## Working in Vortex

- **Parallel chats.** Split the window to follow several tasks at once.
  Switch agents or accounts mid-conversation to hand off work. Vortex remembers
  the last account used in each project. If you reach a usage limit, you
  can queue a message for the next reset.
- **Approvals and plans.** Review tool requests, answer questions and
  follow subagent progress in the transcript. Permission modes vary by agent.
- **Git and worktrees.** Install Git to give a chat its own branch and
  worktree. Stage individual lines, hunks or files. Commit, pull and push
  from the Changes page, or browse earlier commits in the history graph.
- **Editor and search.** Find files with Quick Open, compare two files or
  search and replace across the project with regular expressions and file
  filters. Follow a file reference in chat straight to the relevant line.
- **Terminals and processes.** Each split chat has its own terminal. Split
  a terminal to run two shells together, or use the process list to find
  and stop a dev server started in another window.
- **Browser.** Let an agent test a local app while you watch in the browser
  panel. Vortex runs an installed Chromium-based browser such as Chrome,
  Edge or Brave in headless mode. By default, it asks before the agent
  visits a new site. Preview layouts at phone, tablet and laptop sizes.
- **Claude in Chrome.** To let Claude Code use sites where you're already
  signed in, install the optional Claude in Chrome extension, enable it in
  **Settings → Sessions** and sign in to the extension with the chat's account.
- **Window layouts.** Arrange panels and chats across windows. Vortex
  restores open windows and their layouts on restart.

### Continue from your phone

Use the phone button at the bottom of the activity bar to enable remote
control. Choose **Create invitation** and scan the QR code with your phone.
Check that the six digits match on both devices before choosing **Allow**.

Keep Vortex running on your computer. From your phone you can start chats,
answer approval requests, open files, follow terminal output, commit and
push. If these controls are missing, choose **Update the relay** in Vortex.

Vortex uses a
shared relay by default. See [Vortex Remote](web/README.md) to host your own
relay on Cloudflare.

## Install

### macOS

1. Download `Vortex-<version>-macos-arm64.zip` (Apple silicon) or
   `-x86_64.zip` (Intel) from the [latest release](https://github.com/BatuhanAksoyy/vortex/releases/latest).
2. Unzip it and move `Vortex.app` to `Applications`.
3. The app is not notarized yet. The first time, open it from its context menu
   (**Open**), or run `xattr -dr com.apple.quarantine /Applications/Vortex.app`.

### Windows

1. Download `Vortex-<version>-windows-x86_64-setup.exe` from the
   [latest release](https://github.com/BatuhanAksoyy/vortex/releases/latest)
   and run it. It installs Vortex for your user into
   `%LOCALAPPDATA%\Programs\Vortex` without asking for administrator rights.
2. Or download `Vortex-<version>-windows-x86_64.zip` and unzip `vortex.exe`
   into a folder you can write to. Vortex updates itself in its folder.
3. The program is not signed yet. The first time, Windows SmartScreen asks;
   choose **More info**, then **Run anyway**.

Windows 10 1803 or later is needed.

### Linux

1. Download `Vortex-<version>-linux-x86_64.tar.gz` from the
   [latest release](https://github.com/BatuhanAksoyy/vortex/releases/latest).
2. Unpack the `vortex` program into a folder you can write to, such as
   `~/.local/bin`, and run it. Vortex updates itself there.

### From source

Install Git and use rustup to install Rust. The first build uses the toolchain pinned in
[`rust-toolchain.toml`](rust-toolchain.toml).

On Ubuntu 24.04, install the same development packages used by the
[release workflow](.github/workflows/release.yml) before building.

```sh
sudo apt-get update
sudo apt-get install -y libxkbcommon-x11-dev libwayland-dev libfontconfig-dev \
  libx11-xcb-dev libxcb1-dev libvulkan-dev libasound2-dev libzstd-dev
```

```sh
git clone https://github.com/BatuhanAksoyy/vortex.git
cd vortex
cargo run --release --locked -p vortex
```

## Configuration

Use the settings page or edit the JSONC files directly.

| What | Where |
|---|---|
| Settings | `~/.config/vortex/settings.json` (macOS, Linux), `%APPDATA%\vortex\settings.json` (Windows) |
| Keybindings | `keybindings.json`, beside the settings |
| Project settings | `.vortex/settings.json` (shared), `.vortex/local.json` (personal, gitignored) |
| Accounts, chats, worktrees | `~/Library/Application Support/vortex` (macOS), `~/.local/share/vortex` (Linux), `%APPDATA%\vortex` (Windows) |

Open the settings page from the gear in the activity bar, or with <kbd>⌘</kbd> <kbd>,</kbd>
(<kbd>Ctrl</kbd> <kbd>,</kbd> on Windows and Linux). Open the keyboard shortcuts with
<kbd>⌘</kbd> <kbd>K</kbd> <kbd>⌘</kbd> <kbd>S</kbd> (<kbd>Ctrl</kbd> <kbd>K</kbd> <kbd>Ctrl</kbd> <kbd>S</kbd>).

## Development

The workspace is split into crates by capability. The protocol, settings, git
and process logic are GPUI-free and tested without a UI.

| Crate | What it does |
|---|---|
| `vortex` | The application window and `vortex mcp` for the agents' tools |
| `vortex-workspace` | The window's layout, panels, pickers and commands |
| `vortex-chat` | Chat transcript, prompts and composer |
| `vortex-agent` | The agent-neutral session model |
| `vortex-agent-claude` | Drives `claude -p` over `stream-json` |
| `vortex-agent-codex` | Drives `codex app-server` over JSON-RPC |
| `vortex-agent-acp` | Runs OpenCode and Antigravity over the Agent Client Protocol |
| `vortex-accounts` | Subscription accounts and their usage |
| `vortex-bridge` | Vortex's MCP tools for the agents |
| `vortex-browser` | The headless browser panel |
| `vortex-git` | git status, diffs, commits and worktrees |
| `vortex-project` | The file tree, search and file changes |
| `vortex-terminal` | Shell processes and terminal emulation |
| `vortex-remote` | Phone pairing, encryption and remote control |
| `vortex-services` | The processes behind a session |
| `vortex-settings` | Layered JSONC settings |
| `vortex-keymap` | VS Code-compatible keybindings |
| `vortex-update` | Updates from GitHub releases |
| `vortex-devices` | USB, HID and serial devices for web pages |
| `vortex-file-icons` | File and folder icons |
| `vortex-sys` | What differs between macOS, Linux and Windows |

Before you send a change, run the quality gate. It checks formatting, clippy
and the custom rules, then runs the tests:

```sh
cargo xtask check
```

Read [`AGENTS.md`](AGENTS.md) for the ground rules. The design lives in
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), which is written in Turkish.

### Releases

`scripts/release.sh <version>` sets the version and writes `CHANGELOG.md`.
Pushing the `v<version>` tag makes the release workflow build Vortex for both
macOS architectures, Linux and Windows and publish the release with every
archive.

## License

Vortex is released under the [MIT License](LICENSE). The file icons are from
[Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme)
(MIT).

Vortex is an independent project. The supported agents belong to their
respective owners and are subject to their own terms.
