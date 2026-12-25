# Design guidelines for the phone app

The phone app is Vortex on a small screen, not a mobile app that happens to talk to Vortex. A person who has
used Vortex's desktop chat should recognise it at once: the same colors, the same quiet density, the same
shapes. These guidelines say what that means, where it comes from, and where a phone has to differ.

Everything here is derived from files in this repository, named in each section, so a rule can be checked
against its source. When Vortex's design changes, change the source first and then this file.

## 1. Principles

They are the first part of Vortex's own Design Guides (`.claude/skills/gpui-kit-design-guides`), kept short.

1. **Quiet and precise.** Content, hierarchy and interaction carry the screen; decoration does not compete.
   No gradients, shadows for show, pills, illustrations or brand flourishes. The one accent color marks what
   is yours (your messages, the thing to press) and nothing else.
2. **Tokens before values.** A color, radius, size or space is a named token. A literal appears once, where the
   token is defined. A new look is a new value for a token, never a new rule.
3. **The theme is the user's.** Vortex sends its theme; the phone paints with it. The phone never decides that
   something is orange.
4. **State is visible.** Pressed, focused, selected, disabled, running, failed and offline each look different,
   and none relies on color alone.
5. **Containment is geometry.** One radius family, hairline borders, consistent insets: a surface inside a
   surface is smaller and quieter than the one around it.
6. **Feedback reflects reality.** A spinner means something is running, a toast means something happened,
   motion explains a change of place. Nothing animates for its own sake.

## 2. Color

Source: `assets/themes/vortex.json` (the user can choose others; these are the shipped ones).

### Tokens

The phone receives nine colors for each look (`Palette` in `crates/vortex-remote/src/protocol.rs`) and paints
with CSS variables named `--<token>-light` and `--<token>-dark`; `--<token>` picks one with `light-dark()`.

| Token | Vortex theme key | Vortex Dark | Vortex Light | Use |
|---|---|---|---|---|
| `bg` | `background` | `#1f1f1f` | `#ffffff` | The page, the chat |
| `surface` | `sidebar.background` | `#181818` | `#f8f8f8` | Bars, sheets: what frames the page |
| `text` | `foreground` | `#cccccc` | `#3b3b3b` | Body text |
| `muted` | `muted.foreground` | `#9d9d9d` | `#767676` | Secondary text, metadata, icons at rest |
| `border` | `border` | `#3c3c3c` | `#d4d4d4` | Every hairline |
| `accent` | `primary.background` | `#d97757` | `#c96442` | The user's messages, the primary action, focus |
| `on-accent` | `primary.foreground` | `#ffffff` | `#ffffff` | Text on `accent` |
| `danger` | `danger.background` | `#f87171` | `#ef4444` | Failure, destructive actions |
| `success` | `success.background` | `#4ade80` | `#22c55e` | Success, "connected" |

Vortex themes name `danger` and `success` as Tailwind colors (`red-400`, `green-400` and so on); the values
above are what those names resolve to and are the phone's built-in fallbacks.

### Optional tokens

A newer phone app is served to an older Vortex, so a token Vortex does not send yet must have a fallback.

| Token | Vortex theme key | Dark | Light | Fallback when not sent |
|---|---|---|---|---|
| `fill` | `muted.background` | `#2b2b2b` | `#f2f2f2` | `color-mix(in oklab, var(--text) 8%, var(--bg))` |
| `field` | `input.border` | `#4b4b4b` | `#bdbdbd` | `color-mix(in oklab, var(--text) 35%, var(--bg))` |

Derived colors are always `color-mix()` of tokens, never new literals:

- **Tint** (the user's box): `accent` 10% over `bg`, with a border of `accent` 35% over `border`. This is the
  desktop's `accent.opacity(0.1)` fill and `accent.opacity(0.35)` border (`entry_view.rs`, `user()`).
- **Hover or pressed** on a quiet control: `fill`.
- **Ink** (`--accent-ink`, `--danger-ink`): the color 65% over `text`, for words. The colors themselves are for fills,
  borders and icons: as small text on a light page they stay under 4.5:1.
- **Added and removed lines**: `success` and `danger` 20% over `fill`, behind words in `text`.

### Rules

- A hex color appears in `style.css` only in the token block at the top. A test fails otherwise.
- Words are never written in `accent`, `danger` or `success` but in their inks, and none is smaller than 12 px. A test
  fails otherwise.
- Text on `bg` or `surface` meets 4.5:1; large text and borders of controls meet 3:1. Vortex's own themes do;
  a custom theme is the user's business, and `prefers-contrast: more` swaps `border` for a stronger value.
- Color never carries meaning alone: a failed tool also says "failed" (a mark and text), a running one also
  moves.

## 3. Type

Source: `crates/vortex-settings/assets/default-settings.jsonc` (`ui.font_size` 14, `editor.font_size` 13).

| Role | Size | Weight | Family |
|---|---|---|---|
| Body, messages | 14 px (`0.875rem`) | 400 | System UI (`system-ui`) |
| Tool name | 14 px | 600 | System UI |
| Tool detail, code | 13 px (`0.8125rem`) | 400 | `ui-monospace` |
| Metadata, captions | 12 px (`0.75rem`) | 400 | System UI, `muted` |
| Bar title | 14 px | 600 | System UI |
| Text field | **16 px** | 400 | System UI |

Line height is 1.45 for text and 1.4 for code. Sizes are in `rem` so the user's text size setting scales them; the root is left at the browser's size (no `font-size` on `:root` or `html`, which the page's `text-scale` meta needs, so the operating system's text size is applied once) and the body sets the 14 px, because `rem` follows the root and a 14 px root would make 16 px fields 14 px.

**Mobile exception.** A text field is at least 16 px, or Safari on iOS zooms the page when it is focused.

## 4. Shape and space

Source: `radius: 4` in `vortex.json`; the user's box uses `radius * 1.5` (`entry_view.rs`).

- **Radius.** `--radius` is `4px`; boxes that hold text use `calc(var(--radius) * 1.5)` (6 px). Nothing is
  pill-shaped except a status dot. A circle is only a dot.
- **Borders.** One pixel, `border`. Containment is a border, not a shadow. The one shadow-like thing is a
  sheet's backdrop dimming the page.
- **Space.** A 4 px grid: 4, 8, 12, 16. Inside a row, 4 or 8; between rows, 12; around a screen, 16.
- **Density.** Vortex is dense; the phone is as dense as touch allows. The bar is 32 px high on the desktop;
  on the phone it is 44 px because it holds touch targets (see section 9).

## 5. The chat

Source: `crates/vortex-chat/src/entry_view.rs`. This is the most important screen; it is built to look like the
desktop's.

### The timeline

Agent steps (text, tools) sit on a **timeline**: a 1 px line in `border` runs down the left edge, and each step
has a 7 px dot on it, centered on the first line of text. The line joins the dots of neighbouring steps and
stops where the timeline stops (at a user message or a notice). Content is indented 20 px from the line.

### Rows

| Row | Look |
|---|---|
| **User message** | Not on the timeline. A box over the full width: tinted `accent`, 1 px tinted border, radius ×1.5, 12 px × 6 px padding. Text is `text`. |
| **Agent text** | On the timeline, `muted` dot. Plain text on the page, no box. Markdown: paragraphs, headings, lists, bold, italic, inline code, code blocks, https links. |
| **Tool** | On the timeline. The dot is `muted` while it runs, `success` when it worked, `danger` when it failed. The row is the tool's name in semibold, then its detail in mono, truncated to one line. A chevron at the end says it opens. Tapping opens the detail sheet. |
| **Thought** | On the timeline, `muted` dot. The desktop's own line for it ("Thought for 4.2s · ~310 tokens", or "Thinking · ~214 tokens" while it goes on), `muted` and italic, one line. With a summary it opens the detail sheet like a tool (a chevron says so), with no outcome shown; without one it is only a line. |
| **Working** | After the last row, outside the live log, so a screen reader is not told it every turn. The accent glyph on the timeline's dot column and Vortex's own word for the turn ("Crafting…", "Compacting the conversation…"), `muted`. Shown only while the open session runs. Beside the word, the turn's time (`1m 12s`, whole seconds, tabular figures), counted by the phone from the start Vortex gave once; none from a Vortex that does not say. The glyph breathes in CSS where motion is allowed, so nothing per tick crosses the relay. The thought under way above it counts its tokens on as its row is replaced in place. |
| **Notice** | Not on the timeline. Centered, `muted` text; `danger` for an error. No box. |

A running tool's dot pulses once a second (`prefers-reduced-motion: no-preference` only); with reduced motion
the dot is simply hollow.

### Code

A code block is `fill` background, radius ×1.5, 13 px mono, scrolls sideways (never wraps), 8 px padding, no
syntax color. A block longer than 12 lines is cut with a "Show all" control. At its top end is a copy control, whose mark
turns to a check for a moment.

### What can be done with a message

Under a message stand its time (24 hours, as Vortex writes every time) and a small "…" control. It opens a sheet:
**Copy** (the words without the Markdown marks), **Copy as Markdown**, **Quote in message** (in the composer, under
what is there), and for one's own message **Edit and send again**. With words selected in the message, copying and
quoting are of those. A long press is left to the phone, which selects text with it.

Vortex sends the start of a long message, and says so: **Show the rest** brings the whole of it in place. A tool's
sheet asks for the whole by itself when it opens. What is longer than a page (64 KB) says that it goes on in Vortex.

A file of the project that a message names, as a link or in code, is underlined in `accent-ink` and opens the file in
the detail sheet: Markdown as a message reads, a picture as a picture, anything else in mono, with **Share** (the
phone's own sheet, or a download) and a copy control. Vortex says which names are files; it sends none outside the
project, none git ignores and none that may hold secrets.

### Following the end

New rows keep the end in view only if the user was already at the end. A row that arrives while the user has
scrolled up shows the way back down (see *Scrolling the chat*). Rows are updated in place, keyed by entry id, so a
streaming message does not jump or make a screen reader read the whole log again.

A subagent is one row of the timeline, like a tool: "Agent: what it was asked", how it is doing on the same line,
and its kind, model, steps and report in its detail sheet.

## 6. Bars and sheets

### The shell

The page never scrolls. `html` and `body` are the height of the visual viewport (`--vh`, set from
`visualViewport`, falling back to `100dvh`) with `overflow: hidden`, and `body` is a grid of three rows: the bar,
the chat, the composer. Only the chat scrolls, and it keeps its scroll to itself (`overscroll-behavior:
contain`, `overflow-anchor: none`: the app follows the end, and keeps the reader's place, by hand). A document that scrolls under sticky bars,
a fixed button and an on-screen keyboard moves differently in every browser; a fixed shell does not. This is
a layout choice, not the `overflow: hidden` on `html` that guides warn against to lock scroll under a dialog.

Features some browsers lack are never the only way to do something: sheets close by script as well as by
`command`/`commandfor`, the composer grows by script where `field-sizing` is unknown, and light dismiss has a
script fallback where `closedby` is unknown.

### Screens

The app behaves like a phone app, not like a web page: it has screens, and moving between them is navigation.

- **Home** (the first screen): the sessions, grouped by project, as rows a hairline apart and not as cards (a
  list is for scanning). A project is a heading with a folder icon, its name as written in `text` and semibold, and a control to
  start a session in it; it stays at the top of the list while its sessions scroll. Its sessions follow it at the page's own edge, a hairline apart; projects are told apart by space, not by lines. The add control's mark and the rows' chevrons share one vertical line. A row
  is the title with the time of its last message at the end, the last words its agent said, what the session runs on
  under them (the harness, model and account as separate words with room between them), a mark for how it stands at the
  end and a chevron. The mark is a turning arc in `muted` while it works, an alert circle in `accent-ink` while it waits
  for the person (reduced motion keeps the arc still), and once it stopped: a circled check for one that finished and was
  not opened since, a circled cross for an error, an hourglass for a usage limit, a door for a sign-in that ended. A
  shield before it says that the session runs everything without asking. The words are not written: they are the mark's
  `aria-label`. Under the sessions stand the recent projects that have none, each a row that starts one (Vortex sends
  them unless its remote control dialog says not to). A session that waits for the person is the first of its group. Pulling the list down from its top refreshes it, as a browser's page does (the shell never scrolls the
  page, so the browser's own gesture is not there): the page follows the finger at half speed over "Pull to refresh" and
  then "Release to refresh", and the connection is made anew, which makes Vortex tell the sessions again. A
  Refresh control beside the heading does the same with one tap, and spins while it works. Home has five states:
  waiting for Vortex (rows in the shape of the ones to come), unreachable and silent (one line that says when the
  sessions come), empty (said only once Vortex has said so: "No session is open in Vortex") and full.
- **Settings**: appearance, notifications, the connection (its status and Vortex's version, and folded under "Connection details" whether the relay answers and how many frames of Vortex's were read or could not be, which tells a network that stops them from a Vortex that sends none), unpairing, in groups a hairline apart; unpairing is the
  last, full width, with a line saying how to pair again. A screen of its own, not a sheet. The
  notifications switch says why it cannot be turned on (blocked, an iPhone that has not added the app to the Home
  Screen, a browser without push) and, when on, offers the two kinds: an agent waits, a turn ends.
- **Accounts**: every harness's accounts, each harness a heading like a project's, its accounts a hairline apart
  with the usual sign-in first. An account is its name (semibold), then its plan and, for the usual sign-in, those
  words as separate elements, then its usage as the session's meters are drawn (the current session and the
  long window, a bar and when it resets). An account a usage limit stops says so in `danger` and semibold, with
  when it resets; one that has reported nothing says "No usage reported yet". It shows what Vortex last knew of each
  account, whichever session is open.
- **Pair** (until the phone is paired): what to do in Vortex in one sentence, then **Scan QR code** (it opens a sheet with the camera; the
  browser's own QR reader where it has one, else the bundled jsQR, as on an iPhone) and **Enter link manually** (a field for the pairing
  link; whole link or only what follows `#`). A link of another relay or a text that is no link is refused in one
  line, and what was entered is never kept.
- **Invitation** (a code scanned or pasted, or a link opened): the phone's own asking, a screen of its own over
  everything. "Pair this phone with Vortex?" with **Pair** and **Cancel** when a link was opened by the camera (a tap
  asks, so a browser that is not the app does not spend the invitation); a code scanned or pasted in the app asks at
  once. Then "Allow it in Vortex" with six digits in 28 px semibold, which Vortex shows too, and a note that they must
  match. It says why it ended (not allowed in time, someone else joined, the invitation ended) and offers only Close.
- **Chat**: opened from a card and pushed over home, with a back control in the bar and on the phone's own back
  gesture (the browser history carries it: one entry for the chat, none for a sheet).

Home, Accounts and Settings are the three tabs of a tab bar at the bottom (icon over label, 56 px, `surface`, a top hairline,
`accent` for the current one, a dot on Sessions while a session waits for the person). The chat has no tab bar:
the chips and the composer take its place.

Sheets are for what belongs to one screen and is quick: a tool's or subagent's detail, a permission, questions,
a session's settings, its usage, a new session. They never navigate.

### Wide screens

From 900 px (56.25 rem) the sessions stand in a column of 300 px at the start, with the tabs under them, and the chat,
the accounts or the settings beside them; the chat's rows and its composer are at most 720 px wide. The session that is
open has `fill` behind its row, the bar has no back control, and with none open the page says to choose one. A sheet is
then a column of 28 rem at the end, as high as the page, without a grip or a middle height.

### App bar and the connection

The bar is for a chat: top, `surface`, 44 px, a bottom hairline, with the back control (32 px wide near the
edge, its 44 px target reaching over the title's edge, so the title has the room), the title (14 px semibold,
one line, truncated) with the project, harness and model under it (12 px `muted`, separate words), and the usage at
the end. The tabs have no bar: the screen's name is a 20 px heading at the top of its page, so the first thing
there is the content.

The way to Vortex is not drawn while it is good. When it is not, a strip (`fill`, one line of 13 px `muted`) sits at
the very top: under a chat's bar, and over a tab's page: "Connecting", "Waiting for Vortex", "Vortex is not answering.
Open it on your computer and check that remote control is on." or "Offline, retrying" with **Retry** (the phone also
retries by itself when the network returns or the app is shown again). The strip speaks only once the way
has been bad for a second, so a reconnect that takes a moment does not flash it, and then stays, one height, until it is
good again: while the phone tries by itself only its words change ("Reconnecting"); a hidden live region says the same, so a
screen reader hears a change; Settings always lists the state.

### Chips

Above the composer, one row, never two: at its start the permission mode, the model, the effort and the account,
each a chip of its icon alone (pencil, sparkles, brain, person; 32 px wide and 4 px apart, `fill`, radius ×1.5,
a 36 × 48 px hit area (as wide as the icon and its gap, so neighbours never overlap) through an invisible `::before`) whose name for a screen reader is the setting and its value ("Model: Opus 5.5"). A mode that runs everything without asking has a shield in `danger-ink` in the pencil's place, and its sheet says so over the modes that can be chosen; then, in the same line and with the same
4 px gap, what the session does, each chip its icon and its few words (subagents and terminals as running of all, processes, the branch, the context). There is no left and right group: when
the chips do not fit, the whole line scrolls sideways from its start, so no chip is out of reach. A chip shows only what Vortex offered for this session in `controls`, so a
Vortex that sends none shows no row. Each settings chip opens a sheet of its own, titled with the setting, that
lists only its choices: the model chip the models, the effort chip the efforts. The account sheet lists the
harness's accounts, then one "Continue in <harness>" group for each other harness (its accounts and its usual
sign-in); a choice there asks first, then continues the chat in that harness, which starts a conversation told this one.
A chat opened for the first time holds the row's place with four empty chips (`fill`, chip height, a slow pulse
where motion is allowed) until Vortex's `controls` comes, so nothing moves when it does; rows that come with no
`controls` before them mean a Vortex that sends none, and the placeholders go. A chat opened again shows the chips it last had at once, and Vortex's next `controls` corrects them; a row
that came a moment after the chat would move the whole chat up. Vortex answers `watch` at once, not after the
pause that gathers streamed text.

The **usage chip** has a place of its own at the end of the app bar, before the connection state, so the title and its caption keep the rest of the bar, and gives the two figures the desktop keeps in sight, the plan's current session and
its long window, marked by how long each is ("5h 42%" and "7d 12%"; "30d" for a monthly window, and a window of
no known length keeps its name), or "Usage" when neither is known. A screen reader hears the windows' names
("Session 42%, Weekly 12%"). It opens the usage sheet:
each meter Vortex sent, in the desktop panels' own words (plan windows, context window, tokens spent, prompt
cache, subagents), a 6 px bar for one that fills (`muted`, `accent` from 80%, `danger` when full) and its notes
as captions. The phone words nothing itself. In a narrow bar the chip keeps only the figures ("42% · 25%"), and its label for a screen reader stays whole, so the title keeps its room.

### Composer

Bottom, `surface`, a top hairline. An attach control (a paperclip, `muted`), a text field (16 px, radius ×1.5,
`field` border, `bg` fill) that grows to six lines, and a send control. The send control is `accent` and disabled
(visibly) when there is neither text nor a file, while a message and its files are on their way, and while Vortex
says a usage limit stops the session's messages. A line above the chips says it in `danger-ink` and semibold ("Usage
limit reached, resets 15:00") with **Switch account**, which opens the account sheet; the field stays writable, so a draft is kept until the limit ends or the account is
changed from the chips.

**Attachments.** Files and pictures chosen with the attach control show as cards in a row above the field (an
icon, the name truncated, a 44 px remove control), and go with the next message. A photo too big, or of a kind
the agent is not shown (HEIC), is drawn again as a JPEG of at most 2048 px on its longest side; anything else goes
as it is. Limits (10 files, 10 MB each, 25 MB together) are said in a toast when a file is chosen, not after a
wait.
It sits above the on-screen keyboard: the viewport declares `interactive-widget=resizes-content`, and the
layout uses `dvh` so the composer rides up with the keyboard. Enter inserts a line; sending is the control.

**Commands.** While the first word of the message is a `/name` being typed, the agent's commands that match it
(Vortex's `commands`, ranked as the desktop's menu ranks them, in any case) are listed over the dock, one a row:
the name in mono and semibold, what may follow it in `muted`, what it does under it. Tapping one writes its name as
the agent offers it, then a space, and keeps the keyboard up. A command the desktop answers with a panel the phone
answers with its sheet: `/usage` (`/cost`, `/stats`) and `/context` open the usage sheet, `/model` the model sheet;
nothing is sent. The rest go to Vortex, which runs `/clear` and `/model <name>` as the desktop does.

**Stop** is a button of the composer, between the field and Send (44 × 44 px, a square icon, `danger`), shown for as long
as a turn runs and only when Vortex sent `controls` (an older Vortex would show a button that does nothing). It
is never in the row of chips, which scrolls sideways and can hide it.

### Scrolling the chat

The chat follows its end while the reader is at it, and never otherwise. Only the reader's own scrolling decides
which: within 24 px of the end they follow it, further up they do not. The app never sets the scroll position
while a finger is down or for 200 ms after the last scroll event (it would end a phone's momentum), and what
grows under a reader who follows the end (a picture, "Show all", the keyboard, the chips) keeps them at it.

Only scrolling the chat counts as reading it: a tap (on a card, a row) is no scroll, and the sessions list scrolled
back into place does not hold back the chat that opens. A transcript Vortex sends whole in several messages is
shown once all of it is there, so opening a chat never shows its first rows and then runs down to the end.

A reader who does not follow the end stays on what they read: when a row above the view changes height (a tool
that finished, a row the transcript dropped), the log moves back by as much, because Safari does not anchor
scrolling. A picture's tile is one height (12 rem) whether loading, missing or shown, so a picture that arrives
moves nothing.

Away from the end the way back is a round **down arrow** at the bottom right of the log (44 px, `surface`, a
`border` hairline and a soft shadow, named "Jump to latest").

**The last message sent** above the view is pinned over the top of the log, as on the desktop: one line,
truncated, `surface` with a hairline and a soft shadow. A tap scrolls to that message, and the one before it is
pinned in its place, so taps walk back through what the person asked.

### Pictures

A row with pictures (a user's attachment, what a tool returned) shows a tile for each: what it is and how big,
until the row is near the screen, when the picture is asked for (two at a time) and drawn in place, in a tile
12 rem high and never larger than the picture itself. Tapping a drawn picture opens it in a sheet; a picture that failed says so and a tap tries again; one
over 3 MB says it is too large and is left in Vortex. Only PNG, JPEG, GIF and WebP are sent, never SVG.

### Sheets

Whatever belongs to one screen and is quick is a **bottom sheet**: a tool's or subagent's detail, a permission
request, questions, a session's settings, its usage, a new session. A sheet is a native modal `<dialog>`, so the browser provides the inert page, focus containment,
Escape, the Android back gesture and focus return to what opened it.

- Rises from the bottom edge, full width up to 36 rem, at most 85% of the viewport height.
- `surface`, 1 px `border` on the top and sides, top corners **12 px** (mobile exception: a 4 px corner looks
  like a mistake on a screen this size), a 32 × 4 px grip centered at the top.
- The header is the title (14 px semibold) and a close control. The body scrolls; the header does not.
- The grip says the sheet can be pulled, so it can: a finger on the grip or the title row (not on a control)
  pulls the sheet down with it. Let go past a third of its height, or on a quick flick, and it closes; less, and it
  springs back. The grip's place is as wide as the sheet, so the 32 px line is only its mark.
- A sheet for content that can be long (a tool's or subagent's detail, `data-detents`) has two heights, as sheets
  of other apps do. It opens at the **middle** (its content's height, at most 55% of the screen) and goes to the
  **top** (the screen less the safe area and 48 px of backdrop) when the grip is pulled up or the content is
  scrolled; it stays at the height it is let go at. Pulled down, the top goes to the middle (a flick down never
  closes it) and the middle closes as above. A sheet whose content fits has no top. It opens at the middle every
  time. The sheet itself is the only scroller: its content has no box of its own to scroll.
- The dialog itself takes focus when it opens (`autofocus`, `tabindex="-1"`), so no control shows a focus ring until the user moves to it.
- Dimmed backdrop; tapping it closes the sheet (`closedby="any"`, with a script fallback).
- Opening slides up in 200 ms (`ease-out`); closing is the same reversed. With `prefers-reduced-motion` it just
  appears.
- A permission sheet shows what will happen in full, never cut: the command or the edit, in mono, scrollable.
  Its actions are **Deny** and **Allow**, or the words Vortex gives them (**Reject** and **Commit**); Allow asks once
  more ("Anyone holding this pairing can allow this. Allow it?") before it sends. With that question comes the desktop's
  answer for the rest of the session, when it has one, and what that lets through. Deny never asks, and takes a note for
  the agent where the desktop does. When Vortex could not read what is asked, the sheet says so and Deny is the primary.
- The **subagents** sheet lists each under the one that started it: its task, how it is doing in words, a stop control
  while it runs; a tap opens all it did. The **terminals** sheet shows those the agent opened, each with its last lines
  and a stop control (Ctrl+C); nothing can be typed from the phone. Its lines are asked for every three seconds while it
  is open.
- The **Git** sheet lists what is not committed, each file with a box to leave it out and its lines on a tap, then a
  message and **Commit**, then **Push** with how many commits go. Both ask once more, by name, before they are sent, and
  a push to a protected branch says that it is one.
- A questions sheet shows each question with its options: a radio list, or checkboxes when several may be
  chosen, and a field for the person's own words, which wins when filled. **Send answers** is disabled until
  every question has one.
- A settings sheet (one for each of Model, Effort, Permission mode and Account that Vortex offered) is a radio
  list with the description of each choice under its name. Choosing sends at once and the choice shows as chosen
  while Vortex has not confirmed it; Vortex's next `controls`, or a refusal, settles it.
- The new session sheet is opened from a project's heading or row on Home: the project and the mode it starts in, the
  harness, then the accounts of that harness, then **Start**. The phone then opens the first session that appears.

**One sheet at a time.** Opening a sheet closes the one that is open. A permission or a question that arrives
while a sheet is open does not replace it: the banner above the chat says it waits, and tapping that opens it.

**Refusals.** When Vortex refuses what the phone asked it says why, in a toast above the chips: `surface`, 1 px
`danger` border, three seconds a line, `role="status"`. The choice that was shown pending goes back. What was done
("Committed 1a2b3c4.") is said the same way with a `border` border.

## 7. Controls

| Control | Look |
|---|---|
| **Button** | `bg` fill, 1 px `border`, radius `--radius`, 14 px, 44 px tall. |
| **Primary** | `accent` fill, `on-accent` text, no border. One per screen at most. |
| **Danger** | Same as a button with `danger` text. Destructive but not primary. |
| **Icon button** | 24 px Lucide icon in `muted`, no border, 44 × 44 px hit area. |
| **Segmented choice** | A row of buttons sharing hairlines; the chosen one is `accent` filled. Used for System, Light, Dark. |
| **Session row** | No fill, no box: 56 px at least, full width with 16 px sides so a press shows `fill` edge to edge, a hairline between rows; the title in semibold, what it runs on under it in `muted`, the state word, a chevron. |

**States.** Pressed: `fill`. Focus: a 2 px `accent` outline offset by 2 px, shown for keyboard and switch
focus (`:focus-visible`). Disabled: 45% opacity and not focusable. A control is never styled by its color
alone.

### Icons

Lucide, the set Vortex draws with (`gpui-kit-assets`). `public/icons.svg` is a sprite of the ones in use,
referenced as `<use href="/icons.svg#name">`. Lucide is ISC licensed; the notice is in the sprite and in
`LICENSE-LUCIDE` of the `gpui-kit-assets` crate. Icons are 24 px with a 2 px stroke, `currentColor`, and
`aria-hidden` when a label sits beside them; an icon-only control has an `aria-label`. Where a mark says as much
as a word would (a session's state, a count's direction), draw the mark and keep the word for the screen reader:
fewer words on a small screen read faster.

## 8. Theme and appearance

- The phone receives `theme` (both looks) when it connects and when the user changes theme in Vortex. It
  validates every color as `#rrggbb`, sets them only through the style object (never builds style text), keeps
  them in `localStorage`, and applies them from a blocking script before the first paint.
- A theme with a missing **required** color is refused whole; a missing **optional** color falls back (section
  2). A theme from an older Vortex must never make the app look worse.
- Appearance is the phone's own choice: System (default), Light, Dark. It sets `<meta name="color-scheme">`,
  which the style sheet follows, so native controls and scrollbars follow too.

## 9. Mobile exceptions

The desktop rules above bend in these places, and only these:

| Desktop | Phone | Why |
|---|---|---|
| 32 px bars, 24–28 px controls | 44 px bars, 44 × 44 px hit areas, by padding or an invisible `::before` on dense rows, never by larger icons | Touch |
| 4 px radius on sheets and panels | 12 px top corners on sheets | Scale |
| 13–14 px text fields | 16 px text fields | iOS zoom on focus |
| Hover | Pressed state; nothing hides behind hover | No hover |
| Panels beside the chat | One screen at a time, sheets over it, below 900 px | Width |
| Keyboard shortcuts | Enter in the field inserts a line | On-screen keyboard |

## 10. Accessibility

- One `<h1>` (the bar's title). Landmarks: `header`, `main`, the composer is a `form` with a labelled field.
- The log is `role="log"`, `aria-live="polite"`, additions only; rows are updated in place.
- Every control has a name; sheets are labelled by their title.
- Safe areas: padding uses `env(safe-area-inset-*)`.
- Zoom is never disabled; layouts survive 200% text.
- Nothing is lost at 320 px wide.

## 11. The Hallmark Floor

The phone app follows the Floor of [Hallmark](https://github.com/nutlope/hallmark) (its App-screens branch), which
this file's own rules already agreed with except where noted. A machine checks the parts it can (`test/design.test.js`):
every colour a token; no `transition: all`, no animated box size; no label in capitals or tracked; no words joined
by a middle dot (they are separate elements the style spaces); focus shown on every control; disabled says so by
fill, ink and cursor, not by fading alone; `overflow: clip` on the page, with `hidden` before it for a browser that
does not know it. Departures, on the record: the type is 14 px and the system face, because the app is Vortex's own
desktop type on a small screen (section 3); there is no Hallmark stamp or log, which are its bookkeeping for pages it
builds; a status dot stays where it carries state that has no word (the connection, the tab's pending mark).

## 12. Checking a change

A change to the phone app is done when all of these hold.

**Automated** (`npm run check` in `web/`; it is not part of `cargo xtask check` or CI, so run it):

- Types check (`tsc`).
- No hex color in `style.css` outside the token block.
- No `innerHTML` or `insertAdjacentHTML` in `public/*.js`; everything from Vortex is set with `textContent`.
- Every `<button>` has `type`; every icon-only button has an `aria-label`.
- The service worker's file list matches `public/`.
- Theme, markdown and channel tests pass; `cargo test -p vortex-remote` for the protocol.

**In browsers** (`npm run test:browsers`): opens the app at 390 × 700 in Chromium, Firefox and WebKit and fails if
the page itself scrolls, the bar leaves the top or the composer the bottom. A browser that cannot start is
reported as not tried, never as passed.

**By eye** (`node scripts/desktop.mjs` plays Vortex against `npm run dev`; the browser panel's phone mode is
the closest to a phone). Look at each of these in light and in dark, and read each against this file:

1. Not paired.
2. The session list, with a long title and a long project name.
3. A chat with every kind of row: user, agent text with markdown and code, a running tool, a tool that worked,
   a tool that failed, a notice, an error notice.
4. Each sheet: sessions, tool detail, permission (and its confirm step), settings.
5. Offline, retrying.
6. With the on-screen keyboard open (on a device).

Say in the pull request which of these were looked at and which were not.
