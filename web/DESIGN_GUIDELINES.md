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

### Rules

- A hex color appears in `style.css` only in the token block at the top. A test fails otherwise.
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

Line height is 1.45 for text and 1.4 for code. Sizes are in `rem` so the user's text size setting scales them; the root stays at the browser's size (`font-size: 100%`) and the body sets the 14 px, because `rem` follows the root and a 14 px root would make 16 px fields 14 px.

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
| **Notice** | Not on the timeline. Centered, `muted` text; `danger` for an error. No box. |

A running tool's dot pulses once a second (`prefers-reduced-motion: no-preference` only); with reduced motion
the dot is simply hollow.

### Code

A code block is `fill` background, radius ×1.5, 13 px mono, scrolls sideways (never wraps), 8 px padding, no
syntax color. A block longer than 12 lines is cut with a "Show all" control.

### Following the end

New rows keep the end in view only if the user was already at the end. A row that arrives while the user has
scrolled up shows a "New messages" control that jumps down. Rows are updated in place, keyed by entry id, so a
streaming message does not jump or make a screen reader read the whole log again.

## 6. Bars and sheets

### The shell

The page never scrolls. `html` and `body` are the height of the visual viewport (`--vh`, set from
`visualViewport`, falling back to `100dvh`) with `overflow: hidden`, and `body` is a grid of three rows: the bar,
the chat, the composer. Only the chat scrolls, and it keeps its scroll to itself (`overscroll-behavior:
contain`, `overflow-anchor: none`: the app follows the end by hand). A document that scrolls under sticky bars,
a fixed button and an on-screen keyboard moves differently in every browser; a fixed shell does not. This is
a layout choice, not the `overflow: hidden` on `html` that guides warn against to lock scroll under a dialog.

Features some browsers lack are never the only way to do something: sheets close by script as well as by
`command`/`commandfor`, the composer grows by script where `field-sizing` is unknown, and light dismiss has a
script fallback where `closedby` is unknown.

### Chat first

There is no home screen. The app opens on a session, the one asking if one asks, else the one last watched, else
the first, and everything that is not the chat is a sheet over it. With no session open in Vortex it shows one
sentence saying so and nothing else, since a session can only be started from another.

### App bar

Top, `surface`, 44 px, a bottom hairline. From the left: the title, which is the control that opens the sessions
sheet (14 px semibold, one line, truncated, with a chevron), the project, harness and model under it (12 px
`muted`), the connection state, the settings control. The state is a dot and a word, not a pill: a `success`
dot and "Connected", a hollow `muted` dot and "Offline, retrying". There is no back control.

### Chips

Above the composer, one row, scrolling sideways if it must: the model with its effort, the permission mode and
the account, each a chip (12 px, `fill`, radius ×1.5, 44 px hit area through padding), and **Stop** at the end
while a turn runs (`danger` text). A chip shows only what Vortex offered for this session in `controls`, so a
Vortex that sends none shows no row. Any chip opens the one controls sheet.

### Composer

Bottom, `surface`, a top hairline. A text field (16 px, radius ×1.5, `field` border, `bg` fill) that grows to
six lines, and a send control. The send control is `accent` and disabled (visibly) when the field is empty.
It sits above the on-screen keyboard: the viewport declares `interactive-widget=resizes-content`, and the
layout uses `dvh` so the composer rides up with the keyboard. Enter inserts a line; sending is the control.

### Sheets

Everything that is not the chat is a **bottom sheet**: the sessions list, a tool's detail, a permission request,
settings. A sheet is a native modal `<dialog>`, so the browser provides the inert page, focus containment,
Escape, the Android back gesture and focus return to what opened it.

- Rises from the bottom edge, full width up to 36 rem, at most 85% of the viewport height.
- `surface`, 1 px `border` on the top and sides, top corners **12 px** (mobile exception: a 4 px corner looks
  like a mistake on a screen this size), a 32 × 4 px grip centered at the top.
- The header is the title (14 px semibold) and a close control. The body scrolls; the header does not.
- The dialog itself takes focus when it opens (`autofocus`, `tabindex="-1"`), so no control shows a focus ring until the user moves to it.
- Dimmed backdrop; tapping it closes the sheet (`closedby="any"`, with a script fallback).
- Opening slides up in 200 ms (`ease-out`); closing is the same reversed. With `prefers-reduced-motion` it just
  appears.
- A permission sheet shows what will happen in full, never cut: the command or the edit, in mono, scrollable.
  Its actions are **Deny** and **Allow**; Allow asks once more ("Anyone holding this pairing can allow this.
  Allow it?") before it sends. Deny never asks.
- A questions sheet shows each question with its options: a radio list, or checkboxes when several may be
  chosen, and a field for the person's own words, which wins when filled. **Send answers** is disabled until
  every question has one.
- The controls sheet has a group for each of Model, Effort, Mode and Account that Vortex offered, as radio
  lists with the description of each under its name. Choosing sends at once and the choice shows as chosen
  while Vortex has not confirmed it; Vortex's next `controls`, or a refusal, settles it.
- The new session sheet is opened from the sessions sheet: the harness, then the accounts of that harness, then
  **Start**. The phone then follows the first session that appears.

**One sheet at a time.** Opening a sheet closes the one that is open. A permission or a question that arrives
while a sheet is open does not replace it: the banner above the chat says it waits, and tapping that opens it.

**Refusals.** When Vortex refuses what the phone asked it says why, in a toast above the chips: `surface`, 1 px
`danger` border, three seconds a line, `role="status"`. The choice that was shown pending goes back.

## 7. Controls

| Control | Look |
|---|---|
| **Button** | `bg` fill, 1 px `border`, radius `--radius`, 14 px, 44 px tall. |
| **Primary** | `accent` fill, `on-accent` text, no border. One per screen at most. |
| **Danger** | Same as a button with `danger` text. Destructive but not primary. |
| **Icon button** | 24 px Lucide icon in `muted`, no border, 44 × 44 px hit area. |
| **Segmented choice** | A row of buttons sharing hairlines; the chosen one is `accent` filled. Used for System, Light, Dark. |
| **Card** (a session) | `surface` fill, 1 px `border`, radius ×1.5, 12 px padding; the title, the project and harness under it in `muted`, and the status. The open one has an `accent` border. |

**States.** Pressed: `fill`. Focus: a 2 px `accent` outline offset by 2 px, shown for keyboard and switch
focus (`:focus-visible`). Disabled: 45% opacity and not focusable. A control is never styled by its color
alone.

### Icons

Lucide, the set Vortex draws with (`gpui-kit-assets`). `public/icons.svg` is a sprite of the ones in use,
referenced as `<use href="/icons.svg#name">`. Lucide is ISC licensed; the notice is in the sprite and in
`LICENSE-LUCIDE` of the `gpui-kit-assets` crate. Icons are 24 px with a 2 px stroke, `currentColor`, and
`aria-hidden` when a label sits beside them; an icon-only control has an `aria-label`.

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
| Panels beside the chat | One screen at a time, sheets over it | Width |
| Keyboard shortcuts | Enter in the field inserts a line | On-screen keyboard |

## 10. Accessibility

- One `<h1>` (the bar's title). Landmarks: `header`, `main`, the composer is a `form` with a labelled field.
- The log is `role="log"`, `aria-live="polite"`, additions only; rows are updated in place.
- Every control has a name; sheets are labelled by their title.
- Safe areas: padding uses `env(safe-area-inset-*)`.
- Zoom is never disabled; layouts survive 200% text.
- Nothing is lost at 320 px wide.

## 11. Checking a change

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
