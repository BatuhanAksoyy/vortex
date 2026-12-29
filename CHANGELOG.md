# Changelog

## 1.17.0 — 2026-12-29

### Added

- The Files icon says how many files have unsaved changes.
- Pointing at a button that opens a page or a panel also shows its shortcut.
- The gear's menu opens the list of all commands.

### Changed

- What a narrow panel has no room for is in a "…" menu, so its bar stays one
  line high. This goes for Files, Changes and the bar over a diff.
- A panel too narrow for its list and the file or diff beside it shows one of
  them at a time. Picking from the list goes to it, and the list button goes
  back.
- A diff too narrow for two columns shows in one, and in two again once there
  is room.
- A file with unsaved changes has its dot at the end of the tab, where
  pointing shows the close button.
- Going to a file by name lists the file's name first, then its folder.
- A narrow window's status bar leaves out the folder first and then the file,
  and keeps the rest whole.

### Fixed

- The history on the Changes page no longer covers the changed files and the
  commit button.
- The list button on the Search page puts the results away and brings them
  back. Before, it did nothing.
- The find box of a narrow terminal keeps room to type in.
- The names of the activity bar's buttons no longer cover the next button.

## 1.16.0 — 2026-12-28

### Added

- A strip with more sessions than it has room for ends with a list of all
  of them, and so does the strip of open files.
- Pointing at a session's tab shows its whole name.

### Changed

- With many sessions open, a tab's name keeps enough room to be read.
- The tab you are in stays in sight when the Browser opens, the window gets
  narrower or Vortex starts again. Files too.
- Opening a folder that has sessions goes to the one you used last there,
  no longer to the first.
- A tab can be dragged to the place past the last one.

### Fixed

- A click on a session's tab goes to that session also when a Browser opens
  or closes with it. Before, only the Browser changed.
- Closing a session behind the one you see, and then keeping it, no longer
  leaves the window between the two.
- Of new sessions that look alike, the one you were in is the one that comes
  back at the next start.
- On Linux, a message of a kind Vortex does not know can no longer stop its
  notifications.

## 1.15.0 — 2026-12-27

### Added

- After each turn, a strip names the files it changed. Review shows only
  that turn's lines, Undo puts them back and Redo does them again. A file
  changed since is asked about first.
- An agent's own step list stands over the message box, with the step it is
  at, and on the phone.
- `@` in a message lists the project's files, and Claude Code's subagents
  as `@agent-…`.
- The system tells you when an agent waits for you or finishes while you
  look elsewhere. A setting turns each off.
- Three layouts, Sessions, Review and Web, on Ctrl+K and 1, 2 or 3. The
  same keys go back, and "Save layout as…" keeps your own.
- Sessions can be archived, and a tab closed and deleted in one step. Rows
  with the same name say how long they are and what came last.
- An MCP panel for Claude Code says which servers run and why one does not,
  tries again and turns one off.
- The subagents page lists the types Claude Code can start, and sets a
  type's model or makes a new type.
- Skills can be searched, read, opened and written into the message.
- The context panel compacts, or goes on in a new session. The phone can
  compact too.
- Agents can open a file at a line, show the changes, and list, show or
  start sessions. Starting one always asks you.
- Settings for less motion, and for Enter to break the line instead of
  sending.
- Pictures that Codex draws show in the session.
- The phone can close a session. Press Update the relay in Vortex to get
  what is new on the phone.

### Changed

- It is a "session" everywhere, no longer also a chat or a conversation,
  and labels are in sentence case. "Start over" empties a tab.
- A plan can be agreed to with or without a question at each edit, or
  worked on further.
- "Don't ask again" can be for that one command only. Claude Code's
  settings page lists what you have allowed, and takes it back.
- A waiting message can be moved, and comes back to its place once edited.
- Codex reads `CLAUDE.md` in a project that has no `AGENTS.md`.

### Fixed

- A Claude Code session opened again no longer misses steps the agent took
  at the same time as others.
- Main buttons and warnings can be read in every theme.
- Removing a hook the project shares asks first, and any removal can be
  undone.
- An install that fails says why, and the version panel says in plain words
  that it could not look for a newer one.
- When Claude declines and another model answers, the session says so and
  shows the model in use.
- The bars of the panels line up, the settings window is as tall as it
  needs to be, and a dragged tab shows its session's name.

## 1.14.0 — 2026-12-25

### Added

- When a plan's limit is reached, a message can wait and is sent when the
  limit opens, and a turn it cut off can go on by itself. The usage panel
  says how long until a reset and whether the limit will last.
- Each project goes on with the account last used in it.
- The Changes page fetches, pulls and pushes, stages or discards a file, a
  hunk or picked lines, shows pictures before and after, and picks among
  the repositories in a folder. The commit card has a tick for each file
  and names the session another file was changed in.
- A worktree starts from any branch, under a name you give.
- Search has whole words, patterns, a filter for files, and replacing with
  a way back.
- The editor has go to line, commenting, moving and copying lines, Ctrl+D
  and comparing two files, and keeps to a file's own indentation. Pictures
  zoom, and a file that cannot be shown says why.
- The terminal has clickable paths and addresses, find, a right-click menu,
  any number of splits, tabs named after what runs in them, and a font of
  its own. Terminals come back after a restart with their last output.
- Browser tabs come back with their session. Pages can be laid out as a
  phone, a tablet or a laptop, and the agent can go back, read requests,
  choose from lists and upload the project's files.
- Conversations are found by what was said in them, and can be renamed and
  deleted, one or several at a time.
- Sessions move to another window, reopen with Ctrl+Shift+T, close in
  groups, and are reached by name from the command palette.
- Files the agent names open at the line it gives, pictures in its answers
  show, runs of lookups fold into one line, and long pastes become cards.
- Subagents can stand beside the chat, and a setting picks the model Claude
  Code's subagents run on.
- The phone starts sessions, commits and pushes, opens files, follows the
  agent's terminals and shows long answers whole. Press Update the relay in
  Vortex to get this.

### Changed

- The settings page takes a value once you have typed it, resets one
  setting or a page with a way back, and shows themes as pictures.
- Customize Chat is one small panel with ticks. OpenCode and Antigravity
  have their own color and mark. The permission mode always shows.
- Session commands have default keys, and the shortcuts page asks before it
  takes a key from another command. In a terminal, Ctrl with a letter goes
  to the shell, except Ctrl+J.
- Ctrl+B hides only the side panel, which is as wide as its list until a
  file opens.
- Bypass permissions, and edits accepted from a card, end with the
  conversation they were given in.

### Fixed

- A failed turn says why and offers Try Again, Sign In or Compact. While an
  agent waits for its server, the chat says so.
- Permission cards show every file of a change, what a connected app's tool
  is given and which subagent asks, and keep their answers in view.
- OpenCode and Antigravity show edits, questions, subagents, limits and
  errors as the other agents do. Codex asks its questions on a card, plans
  in its own plan mode and lists all its conversations.
- Words typed at a permission card go to the message box. An unsent message
  stays with its conversation after a restart.
- A turn cut off by closing Vortex says so and can go on.
- Adding an account no longer moves other sessions to it, and the usual
  sign-in stays chosen.
- A conversation opens in one window only, and starting Vortex again no
  longer opens copies of its windows. Only the sessions shown start their
  agent at launch.
- A file changed or deleted by an agent keeps your cursor and undo, and
  says so. A file that is not UTF-8 opens for reading.
- The chat's scrollbar covers the whole conversation, and Page Up and Down
  scroll it.
- Closing a session or quitting asks about programs running in terminals.
- A project whose folder is away keeps its tabs.
- A settings file with a mistake is named with its line, and the other
  settings stay in use.

## 1.13.1 — 2026-12-24

### Added

- A session's tab shows whether it works, waits for you, or finished while
  you were elsewhere.
- Session commands in the command palette: new, close, next, previous, and
  next one waiting for you. Give them keys in `keybindings.json`.
- The permission card shows the lines an edit changes and a formatted plan,
  and code blocks have a copy button.
- The Conversations page lists the conversations in the project's
  worktrees, and opens them there. Closing a worktree's tab says which
  branch keeps its work.
- A folder without git can be made a repository from the Git page.
- The phone lists messages waiting to be sent, and can remove them.

### Fixed

- Closing a window or quitting asks about files you have not saved, and
  about agents still at work.
- Saving a file no longer overwrites what an agent wrote to it meanwhile.
  Both changes are kept, and Vortex asks when they touch the same lines.
- A permission card that opens while you type no longer takes your keys as
  its answer.
- A push that fails is told, and the commit card says where the commit goes
  and whether it is pushed. It leaves the keyboard to a message you write.
- A file with conflict markers in it is not marked as resolved without
  asking. A worktree's merge that clashes names the files.
- The Git page explains a refused push in a sentence, keeps the list of
  changes in view, and leaves room for branch names and commit titles.
- The chat scrolls to the message you send and to a new card, keeps its
  room in a narrow window, and says when it waits for you.
- Edits count only the lines that differ, and long ones open whole.
- Errors read as a sentence, with the details a click away. Searches show
  what they looked for, and questions and plans read as such.
- Chats in a worktree go by the project's name.
- Table headings are readable in Vortex Dark, and tooltips no longer cover
  the right-click menu.
- On the phone, requests no longer replace or lose one another, and an
  answer given while offline is kept. Press Update the relay in Vortex to
  get this.

## 1.13.0 — 2026-12-23

### Added

- Claude in Chrome works in Claude Code chats, with your own Chrome and its
  sign-ins. Turn it on in the settings, under Chat. The extension must be
  signed in to the same account as the chat.
- Right-click an open file's tab to close it, the others or all of them,
  show the file in its folder, or copy its path.

### Fixed

- A chat keeps the permission mode and effort you chose. Auto comes back
  when the agent falls back to Ask before edits, also when Auto comes from
  your settings, after an approved plan, and in new tabs, other harnesses
  and sessions started from the phone.
- Vortex uses less memory: it lets go of the screenshots in a chat once
  they are out of sight. Before, it kept every one until you quit. Pages
  the agent opened out of sight close after ten minutes without use, and
  pages no longer keep what they log.

## 1.12.2 — 2026-12-23

### Fixed

- A new chat tab no longer starts a conversation until you use it. Opening
  a past conversation from it leaves no empty one in the history.
- On Windows, long conversations can be handed over to Claude without
  running into the command line's length limit.

## 1.12.1 — 2026-12-21

### Added

- Start or resume Antigravity chats with `agy`. See five-hour and weekly
  usage for the selected model group.
- Sign in to Antigravity or OpenCode from any chat's account panel.
  After a successful sign-in, matching chats in the window reconnect
  automatically once their running turns finish.

### Fixed

- Switching agents now respects the account you pick. Continue skips
  accounts known to be at their limit. If the new session ends during
  startup, select the same account again to retry with the conversation.
- The process list includes all open windows. Changes to the CLI path
  trigger a fresh check in each window.
- The Linux and Windows packaging scripts are executable in release builds.

## 1.12.0 — 2026-12-20

### Added

- Vortex is released for Windows. Download the installer
  (`Vortex-1.12.0-windows-x86_64-setup.exe`), which installs for your user
  without administrator rights, or the zip with `vortex.exe`. Vortex updates
  itself on Windows as on macOS.
- Vortex is released for Linux as a `tar.gz` archive and updates itself there.

## 1.11.0 — 2026-12-17

### Added

- The browser can fill the window's work area and go back, or move with its
  tabs to a window of its own.
- Hover an entry of the agent's to see when it began, and how long a tool
  ran or has been running. Stored Codex conversations have no such times.

### Changed

- Vortex reopens every window left open, each where it was with its chats
  and side panel. A window closed while others are open stays closed.
- The project and the conversation are switched from the chat's tab. A tab
  not in front is gone to first.
- The account button names the harness, such as `Codex`, beside the address.

### Fixed

- The file tree shows the files and folders git ignores, dimmed. Quick Open
  and search still leave them out.

## 1.10.0 — 2026-12-17

### Added

- Fast mode in the effort menu, for the Claude and Codex models that have
  one. It costs more: Claude bills it as extra usage, and Codex counts it
  against the plan faster.
- Ultracode in the effort menu, for Claude.
- A setting to stop the agent's browser asking before it uses a site. A
  project's settings cannot turn the question off.

## 1.9.3 — 2026-12-17

### Fixed

- A picture Codex looks at shows in the chat and in the phone app.
- With several windows open on different projects, each keeps its own
  layout instead of taking the other's when you switch. The theme, colors
  and keybindings follow the front window's project.
- The recent projects include those opened in another window.

## 1.9.2 — 2026-12-16

### Added

- Search the models in the composer's model menu: type part of a name, and
  Enter picks the first match.
- Vortex source builds on Windows; the release still ships macOS builds only.

### Fixed

- A model picked before the OpenCode session had started is applied once it
  has, instead of the old model staying.
- The usage percent in the title bar is no longer clipped when the
  conversation's title is long.

## 1.9.1 — 2026-12-15

### Added

- Sign in to your OpenCode account from the account menu, in the browser.
  Other OpenCode providers are added in the terminal from the same menu.
- Type a slash in the phone app to pick one of the commands the agent
  offers, as in the desktop composer.
- When the agent's browser asks to use a site, the question also reaches
  the phone, and the phone's answer decides it.

### Changed

- OpenCode now asks only what OpenCode itself asks, as in its desktop app.
  Its modes are Ask before edits, Plan and Bypass permissions. OpenCode
  has no sandbox, so no mode keeps it from changing files outside the
  project; Bypass permissions says so.
- The phone's usage chip names each plan window by its length.

### Fixed

- A chat started without a project no longer disappears from the project
  picker and the session switcher once there are many recent folders.
- The close button of a browser panel's last tab closes the panel.

## 1.9.0 — 2026-12-08

### Added

- Run OpenCode 2 chats alongside Claude Code and Codex. OpenCode chats
  support model and effort selection, Build and Plan, conversation history,
  and Vortex's MCP tools. Vortex can help install OpenCode with Homebrew or npm.
- OpenCode can remember a tool approval for the project. Vortex asks before
  its terminal tools run and can reconnect a chat to the same conversation
  after an account change in OpenCode.
- View and edit Claude Code and Codex settings from the Vortex settings page.
- Start a chat without opening a project first. Vortex uses a default folder.
- Open the standard macOS menus and see labels for each account's usage window.
- Each split chat has its own terminal. Drag tabs between chats and split
  a terminal to show two shells side by side.

### Changed

- Messages sent during a turn wait above the composer. Use **Steer** to
  send one into the running turn or **Run in background** to hand it to a
  subagent. Waiting messages can be taken back for editing.
- Narrow chats keep queued-message actions and composer controls within
  the pane. The actions on narrow chat tabs share a menu.

### Fixed

- Browser frames for local services load after accepting their self-signed
  certificates.
- Opening the Claude Code settings page no longer runs SessionStart hooks.
  Clearing a text setting removes it from the harness settings file.
- Vortex notices settings changes under linked project folders.

## 1.8.1 — 2026-12-07

### Added

- Codex chats suggest commands that run in Vortex, including `/compact`
  to summarize the conversation and `/review` to review changes inline.

### Fixed

- A chat set to Auto Mode remembers that choice if the agent falls back
  to Ask before edits. It requests Auto again and keeps the draft until
  Auto is confirmed or the user picks another mode.
- Local file links in agent replies open in the project editor, including
  links with encoded spaces and source references.
- Claude's suggested next prompt comes back when the text typed over it
  is cleared, instead of disappearing until the next suggestion.

## 1.8.0 — 2026-12-07

### Added

- Eight bundled themes: Dracula, One Dark, Tokyo Night, Catppuccin Mocha,
  GitHub Light, Solarized Light, Catppuccin Latte and One Light. The phone
  can pick its own theme from the ones Vortex has.
- The phone shows the chat's subagents, processes and repository:
  - each subagent opens to everything it did, coloured orange while
    running, grey when done and red when failed;
  - every process of the agent is listed under the one that started it,
    with its CPU, memory, age, command line and folder;
  - the Git page lists the branch, the changed files and the commits, and
    a commit opens to its changes, coloured as a diff.
- The phone shows when each message was sent or written.
- The phone reads further back than the latest 500 rows.
- The phone keeps each session's unsent message across reloads.
- On the Git page, double-clicking a change opens its file. A right-click
  offers Open File, Reveal and Copy Path.

### Changed

- A conversation keeps its name instead of taking its latest prompt's. A
  name given in Vortex still replaces it, and a Codex thread named by its
  first message is named on one line.
- The phone's chips follow the desktop's composer strip:
  - mode, model, effort and account come first;
  - subagents, processes, branch and context follow;
  - every chip has an icon and words.

  The top shows the Session and Weekly windows.
- The phone's pinned message is drawn as a message is, and gives way to
  the next one as the chat scrolls, as a list's header does.
- Safari and Chrome on phones draw the app alike.
- The Git page stays current while it is in view, instead of only after
  Refresh.
- The activity bar's icons no longer grow past a sensible size.

### Fixed

- A phone got no Git details while the desktop's side panel was closed.
- A saved draft on the phone could show in another chat after a restart.

## 1.7.0 — 2026-12-04

### Added

- The browser has tabs, and the agent can list, open, close and switch them
  with the `browser_tabs` tool.
- The pinned prompt has "Show more" and "Show less", on the desktop and on
  the phone, to read the whole message.
- Hovering a commit in the Git history shows a card: the message, the
  author and email, the date, the hash, the branches and tags at the commit
  and how many files and lines it changed. A commit has a right-click menu
  that copies its hash or message.
- Opening a file's diff from the Git page shows the diff panel if it was
  closed, and the history can be dragged down to its heading.

### Changed

- An update installs the newest release, not the one first found: the
  newest is asked for again before it is downloaded.
- Closing a terminal that runs a program asks first.
- A narrow chat shows its project, account, mode, model and effort buttons
  as icons, and its composer strip wraps instead of running under the send
  button.
- Meters and the status bar use icons where they used words: the usage
  windows are tagged `5h` and `7d`, tokens, cache, context and agents carry
  an icon, the processes show a chip, and the browser tools' console,
  network and storage actions are icons.
- The remote line is gone from the status bar. The phone icon is yellow
  while Vortex reaches the relay and green once a phone is there.
- The Git graph gives each commit row the width its own lanes need.

### Removed

- The list of files over a picked commit's diff.

## 1.6.0 — 2026-12-04

### Added

- A long conversation that sits idle is compacted before its prompt cache
  runs out, as Claude Code does in the terminal. It happens when the context
  is at least 200k tokens and the cache lives an hour, once nine tenths of
  that have passed. The line it leaves says it happened while idle.
- Each harness's default sign-in is listed as an account, on the desktop and
  on the phone, with its usage and the limits the phone is told about.
- A session can be renamed, and the name stays over the last prompt. The
  phone's home marks what each session is doing.
- A command opens into a box of its own, and what a terminal tool printed is
  shown.
- The phone says which way to Vortex is silent when it gets nothing.
- The phone's settings show what the push service answered to the last push.

### Changed

- The pinned prompt hands over to the message's own box as you scroll up,
  has a hover state, and keeps off the title bar.
- The default sign-in is called "Default sign-in", not "Usual sign-in".
- The light theme's gray fills are lighter.

### Fixed

- Choosing the default sign-in works while an added account is in use: the
  CLI restarts on the terminal's current account and its email is refreshed.
- A phone whose page the system froze before it could say it had hidden no
  longer counts as looking, so it gets its notifications.
- A conversation keeps the name given to it before the listing has it.
- A closed phone socket no longer stops frames to the newer one.

## 1.5.1 — 2026-12-03

### Fixed

- The phone now checks that the relay can still hear it. If a network change
  leaves an old connection open but unresponsive, the phone reconnects after
  45 seconds instead of waiting for that connection to close.

## 1.5.0 — 2026-12-03

### Added

- Pair a phone with a single-use invitation. The QR code or link works once
  and for five minutes; Vortex shows the name the phone gives itself and a
  six-digit code that must match on both screens, and you choose Allow.
  Phones paired before keep working.
- In the phone app, scan the QR code or enter the link by hand (iPhone
  Safari included). Vortex can copy the link.
- While a turn runs, the phone's timeline ends in Vortex's own word for it
  ("Crafting…") and a running clock. Thoughts are rows with their tokens
  counting on, and open to their summary.
- On the phone, pull the sessions list down to refresh it, retry a lost
  connection at once, and see when Vortex is not answering. Usage sits beside
  the session's title, sessions are grouped clearly under their project, and
  the home and settings screens are redone.
- Phone sheets can be pulled down by their grip. A tool's or subagent's
  detail opens at the middle of the screen and goes to the top when you pull
  it up or scroll it.
- Remove an added account from its row's context menu. Vortex asks first;
  chats using it carry on with another account, or your usual sign-in, and
  its sign-in is deleted from the Keychain.
- After an update, a notice at the window's lower right says so, with View
  Release Notes, instead of a dialog over your work.

### Changed

- Open a command's row to see the whole command, on the desktop and on the
  phone. Opening it no longer folds the output away.

### Fixed

- macOS asked for your workspace folders again after every update. Updates
  from this one on keep the permissions you gave; this update asks one last
  time.
- The phone gives up on a relay connection that has gone quiet and renews
  it, instead of saying Vortex is not answering for good after the network
  was lost.
- The phone's app colours follow the system text size and match its manifest,
  and a chat no longer keeps empty room under its last row.

## 1.4.0 — 2026-12-02

### Added

- Control Vortex from your phone: a web app you pair with a QR code. It lists
  your sessions by project, follows a chat live, answers permission requests
  and questions, stops a turn, and changes a chat's model, effort, mode and
  account. Start a session in a project from the phone, or continue a chat
  in another harness (for example Codex) with one of its accounts.
- Vortex comes with a relay for the phone, until you choose your own.
- Phone notifications when an agent waits for you or a turn ends. They carry
  no content: only that something happened.
- The phone shows pictures, subagents (with their steps and report), usage,
  context, tokens and the prompt cache, pins your last message above the
  view as the desktop does, and attaches pictures, documents and other
  files to a message.
- The phone app uses Vortex's icon and theme.
- Close tabs with a middle click; tabs and messages have context menus.
- Open the browser and a terminal together, each in its own place.

### Fixed

- On the phone, the chat no longer jumps while you read: it keeps your place
  when a row above changes, opens at its end at once, and its settings chips
  hold their place until they arrive.
- Tools that finish show their result on the phone.

## 1.3.0 — 2026-11-30

### Added

- Send a message while an agent works: queue it, stop and send it, or hand
  it to a background subagent. Choose a default or decide each time.
- User messages show when they were sent. The pinned prompt follows the
  nearest earlier message as you scroll up.
- Full-screen terminal programs can receive mouse clicks, drags, motion and
  wheel input; terminal numbering starts over after every tab closes.
- Open user and agent terminals beside their chats, and identify each chat's
  own agent in the UI.
- Codex can handle its own approval reviews in Auto mode.

### Fixed

- Usage growth is shared once among chats that were active during the
  reporting interval; idle chats no longer claim another chat's usage.
- Failed update checks are retried after five minutes instead of waiting an
  hour.
- Long user messages use the transcript's full width.

## 1.2.0 — 2026-11-28

### Fixed

- Google's sign-in no longer turns the browser away as unsafe.
- Sorting the processes page by PID, CPU or memory keeps each chat's
  processes under its own heading.
- An agent working in a worktree it made in the project can commit there,
  and the turn's work is committed in that worktree, not looked for in the
  project.
- A Codex account just added no longer reads as signed in to no account.
- Long project, session and branch names are cut short instead of
  running out of the title bar menu and the Git page's branch row.
- The branch menu scrolls only when it cannot fit.

### Added

- After an update, a dialog says what changed since the version you had.
- The chat says when the conversation is compacted, with the tokens
  before and after.
- The advisor's consultations show in the chat, with their answers when
  the CLI gets them.
- The Git history is drawn as a graph of every local branch, with their
  names, tags and merges.
- The Git page's diff can be closed, leaving the changes and history.
- The accounts panel shows when each usage window resets.

### Changed

- An account's session and weekly usage share one bar.
- The account in use is marked by its row instead of a tick, and the rows
  have more room.
- What you put away in the Files and Git pages stays away in other windows
  and after a restart.
- A new chat starts on the account the active one runs with.

## 1.1.0 — 2026-11-27

### Fixed

- With commits off (the default), Vortex no longer stops the agent from
  running `git commit` and `git push`, even in Bypass and Auto mode, and no
  review opens: the agent uses git itself. With commits on, it works as
  before.
- The Keyboard Shortcuts icon on the start page shows.

### Added

- The usage panel splits the current session's bar into this chat's part and
  what was used elsewhere, and says what the chat did: messages, new and
  cached tokens, and changed files.
- The accounts panel shows each account's session and weekly usage before
  you move to it, with when it resets and when it was reported.
- The tokens panel says how many requests the conversation made and how much
  prompt each sent, with new tokens apart from those read from the cache.
- Vortex's own CPU and memory show beside the agents' in the status bar and
  on the processes page.
- A copy button on every tool output and diff.
- Settings has a preview of the chat for Appearance and Editor.
- Choose a CLI's path from the start page or the accounts panel when it is
  not found; more Node version managers are searched (nvm, fnm, volta, pnpm,
  yarn, asdf, mise) and MacPorts.
- Scrolled past your last message, it stays pinned at the top; a click goes
  back to it.

### Changed

- Settings opens as a dialog over the dimmed window, and closes before the
  commit settings open.
- With no project open, the start page offers Settings, Keyboard Shortcuts,
  updates and each CLI's state, and the activity bar is hidden.
- Updates are announced at the gear, once per version.
- The account button shows the email only; the plan is in the panel.
- After a usage limit, picking another account waits for you to go on.
- Context categories use distinct hues.
- The customize mode lists its items by bar.
- Claude Code loads MCP tool schemas only when they are used.
- Processes are read less often while Vortex is in the background.

## 1.0.1 — 2026-11-27

### Fixed

- Vortex finds `claude` and `codex` when they are not on `PATH`: it also
  looks where their installers put them (`~/.local/bin`, `~/.claude/local`,
  `~/.npm-global/bin`, `~/.bun/bin`, `/opt/homebrew/bin`, `/usr/local/bin`).
- Before a chat is open, Vortex no longer assumes Claude Code: the status bar
  shows no harness's CLI status, and the colors are Vortex's own graphite
  instead of Claude's orange.

### Added

- Choose where each CLI is: **Settings → Chat → Claude Code program** and
  **Codex program** take a path (`~/` for the home folder). A new path applies
  at once, without a restart.

### Changed

- The mark in the title bar is larger.

## 1.0.0 — 2026-11-27

The first release of Vortex: a lightweight, native IDE for running Claude Code
and Codex sessions side by side on your own subscriptions.

### Install

Download `Vortex-1.0.0-macos-arm64.zip` (Apple silicon) or
`Vortex-1.0.0-macos-x86_64.zip` (Intel), unzip it and move `Vortex.app` to
`Applications`. The app is not notarized yet. The first time, open it from its
context menu (**Open**), or run
`xattr -dr com.apple.quarantine /Applications/Vortex.app`. Vortex needs
`claude` and/or `codex` on your `PATH`, and offers to install a missing one.

### Chats

- Chat with Claude Code and Codex in tabs and side-by-side splits. Each tab
  keeps its own model, effort, permission mode and account.
- Hand a conversation over from one harness to the other.
- Stream text, thinking and tool calls as they happen. Each tool call shows
  its command output, diffs and pictures.
- Answer permission prompts, plans and the agent's questions inline. Choose how
  long "don't ask again" lasts and manage the permission rules and hooks.
- Follow subagents as cards with their own steps, model and report, including
  subagents of subagents. An agent map shows them as a tree, and any agent can
  be stopped.
- Complete slash commands. `/usage`, `/model`, `/context` and `/clear` are
  answered by Vortex itself.
- Manage skills from the composer, and attach pictures and files to messages.
- Find in a chat. Chats are named after the conversation, and you can switch
  conversations from the chat's name.
- See the context breakdown, the prompt cache and the tokens spent. The next
  message is predicted, and recaps show when a turn ended.
- Idle chats sleep and wake on the same conversation. The chat layout and each
  tab's account come back after a restart.
- Customize the chat: move buttons and meters between the title bar and the
  composer, show session and/or weekly usage, and set each harness's color.

### Accounts

- Sign in to several Claude and Codex subscriptions from inside Vortex,
  without a terminal.
- Every chat and subagent shows the account it runs on, with its plan's
  session and weekly usage.

### Git and worktrees

- See status and diffs, stage and commit, and browse the commit history.
  Switch and create branches from the Git page.
- Commit messages are cleaned and checked against the project's rules.
- Agents commit through Vortex's commit tool, reviewed by you. A turn's
  changes can be committed with a message a small model writes, from a button
  or once the chat is done.
- Push by the project's push policy. Vortex asks before it pushes `main`.
- Start a chat on a worktree of its own, then merge it back or discard it.

### Files and editor

- A file tree with file icons, fuzzy file search and search in files.
- A tree-sitter editor with git diffs and an optional minimap.
- Files and changes open beside the chat for each session's folder.

### Browser

- Real pages in the browser panel, drawn by your installed Chromium-based
  browser (Chrome, Edge, Brave, Chromium) without a window of its own.
- Hand the page to the chat. Agents use the browser through Vortex's MCP tools,
  in Claude Code and in Codex, and you can watch what they do as they do it.
- Vortex asks before a page uses devices, and shows what it loads and keeps.
- Pages can use USB, HID and serial devices through Vortex.

### Processes

- See what each agent started, such as dev servers, with what they use, and
  stop them.

### Settings and layout

- A settings page, opened from the gear, with every change shown at once.
  Settings are VS Code-style layered JSONC: defaults, then your own, then the
  project's. AI tools can change settings for you.
- A keyboard shortcuts page with a key recorder, and VS Code-compatible
  keybindings.
- A customizable layout: put the side panel and the browser on either side and
  hide the status bar. Each title bar button sits on the side of what it opens.
- Reopen the last window, and open new windows.

### Updates

- Vortex checks GitHub for a newer release, then downloads and installs it in
  place with a restart. It can also update Claude Code from the status bar.

### Project

- Vortex is open source under the MIT License.
