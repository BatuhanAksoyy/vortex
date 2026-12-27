# Vortex

Where things are:

- Sessions are tabs at the top; each is one conversation with an agent. The buttons at the end of a tab bar start a new session, start one in a git worktree, open the commit settings and split the window ("Split right"). A tab can also be dragged to an edge to split there, or onto another tab bar.
- The session's name at the left of the title bar opens the list of this project's conversations, and other folders.
- The activity bar at the window's side shows Files, Search, Changes (git) and Remote control; its gear holds the settings, keyboard shortcuts, theme and updates.
- The chat's title bar has the account: a click changes it or adds one. The plan usage beside it is of that account.
- The strip under the message box has the permission mode, model and effort. The pencil at the top right of a chat ("Customize Chat") chooses what is on it and in the row at the top.
- A phone is paired under Remote control in the activity bar: "Set Up Remote Control…" shows a code to scan.
- Changes lists what differs from the last commit; a click shows a file's difference, and commit and push are there too.
- The browser and the terminal open beside or under the chat; the settings' Layout page says where.
- "Layout: Chat", "Layout: Review" and "Layout: Web" in the command palette (F1) arrange the panels at once, and the same one again goes back; "Save Layout As…" keeps the panels as they are under a name, which the palette then lists.
- An agent can show the user a file, the changes or another session of the project, and start one, with its `open_file`, `show_changes`, `session_show` and `session_start` tools.
