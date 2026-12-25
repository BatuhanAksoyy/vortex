//! One transcript entry, laid out like the Claude Code VS Code panel: user
//! messages in a box, agent steps as a timeline of dots joined by a line.

mod copy_menu;
pub(crate) mod links;
mod notice;
mod sent;
mod stamp;
pub(crate) mod thinking;
mod tool_body;

pub(crate) use stamp::stamped;

use std::{collections::HashSet, path::Path};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, Entity, FontWeight, Hsla, SharedString, TestSupportExt, WeakEntity,
    component::{
        ActiveTheme, Icon, IconName, h_flex,
        menu::ContextMenuExt as _,
        text::{TextView, TextViewState},
        tooltip::Tooltip,
        v_flex,
    },
    div, px,
};
use vortex_agent::{Message, ToolCall};

use crate::{
    chat_view::{ChatView, Remedy, RowGeometry},
    literal::literal_markdown,
    pictures,
    scale::{ScaledIcon as _, ScaledText as _},
    spinner, subagent_view, tool_format,
    transcript::{Entry, EntryId, Subagents, Times, ToolResult},
};

/// Vertical centre of the first text line, where the dot sits.
const DOT_CENTER: f32 = 12.;
const DOT_SIZE: f32 = 7.;
/// Left edge of the timeline line, centred under the dot.
const LINE_LEFT: f32 = 3.;

pub struct EntryContext<'a> {
    pub id: EntryId,
    /// Whether the user toggled this row away from its default.
    pub toggled: bool,
    /// The cards toggled, also those inside this row's.
    pub toggled_cards: &'a HashSet<EntryId>,
    pub agents: &'a Subagents,
    pub view: &'a WeakEntity<ChatView>,
    pub root: &'a Path,
    /// How many times the transcript's width changed; see `width_watch`.
    pub width_changes: u32,
    /// Where rows sit, which a row reports as it is painted.
    pub geometry: &'a RowGeometry,
    pub line: Line,
    /// About how many characters fit a row of a tool's box.
    pub columns: usize,
    /// The text, with the search's matches, while a search shows them.
    pub found_text: Option<&'a Entity<TextViewState>>,
    /// What the agent wrote, with what it names made to open.
    pub answer: Option<&'a links::Answer>,
    /// The harness's name, for what is said of it.
    pub agent: &'static str,
    /// What the row offers, for the failure the conversation ended with.
    pub remedy: Option<Remedy>,
    /// What a tool call still running printed so far.
    pub printed: &'a str,
    /// The permission card shows this row's change, and asks about it.
    pub on_card: bool,
    /// Whether a turn runs, so that a tool with no result yet is at work.
    pub live: bool,
    /// When the entry began and ended, as far as known.
    pub times: Option<Times>,
}

/// Whether the timeline goes on into the rows before and after this one.
#[derive(Clone, Copy)]
pub struct Line {
    above: bool,
    below: bool,
}

impl Line {
    pub fn new(above: bool, below: bool) -> Self {
        Self { above, below }
    }
}

/// Rows that sit on the timeline; user messages and notices interrupt it.
pub fn on_timeline(entry: &Entry) -> bool {
    matches!(
        entry,
        Entry::Text { .. } | Entry::Thinking { .. } | Entry::Tool { .. } | Entry::Subagent
    )
}

pub fn render(entry: &Entry, context: &EntryContext, cx: &App) -> AnyElement {
    match entry {
        Entry::User(message) => user(message, context, cx),
        Entry::Notice { text, tone } => notice::render(text, *tone, context, cx),
        Entry::Text { text, .. } => {
            let shown = context.answer.map(|answer| answer.text.clone());
            let body = context.found_text.map_or_else(
                || {
                    let text = shown.unwrap_or_else(|| text.clone().into());
                    TextView::markdown(("text", context.id), text)
                },
                TextView::new,
            );
            let body = links::handle(body, context.view).selectable(true);
            timeline_row(cx.theme().muted_foreground, context, cx)
                .id(("agent-text", context.id))
                .child(body)
                .children(answer_pictures(context, cx))
                .context_menu(copy_menu::copy_menu(text.clone()))
                .into_any_element()
        }
        Entry::Thinking {
            text, tokens, took, ..
        } => thinking::render(text, *tokens, *took, context, cx),
        Entry::Tool { call, result } => tool(call, result.as_ref(), context, cx),
        Entry::Subagent => subagent_view::render(context, cx),
    }
}

fn answer_pictures(context: &EntryContext, cx: &App) -> Option<impl IntoElement + use<>> {
    let answer = context
        .answer
        .filter(|answer| !answer.pictures.is_empty())?;
    let id = format!("text-picture-{}", context.id);
    Some(pictures::gallery(id, &answer.pictures, context.view, cx).into_any_element())
}

/// A row with its dot and its share of the timeline line; the caller adds
/// the content.
pub fn timeline_row(dot: Hsla, context: &EntryContext, cx: &App) -> Div {
    let line = cx.theme().border;
    let segment = match (context.line.above, context.line.below) {
        (true, true) => Some(div().top_0().bottom_0()),
        (true, false) => Some(div().top_0().h(px(DOT_CENTER))),
        (false, true) => Some(div().top(px(DOT_CENTER)).bottom_0()),
        (false, false) => None,
    };
    v_flex()
        .relative()
        .pl_5()
        .pb_3()
        .gap_1()
        .when_some(segment, |this, segment| {
            this.child(segment.absolute().left(px(LINE_LEFT)).w(px(1.)).bg(line))
        })
        .child(
            div()
                .absolute()
                .left(px(LINE_LEFT + 0.5 - DOT_SIZE / 2.))
                .top(px(DOT_CENTER - DOT_SIZE / 2.))
                .size(px(DOT_SIZE))
                .rounded_full()
                .bg(dot),
        )
}

fn show_more(lines: usize, context: &EntryContext, cx: &App) -> impl IntoElement + use<> {
    let label = if context.toggled {
        "Show less".to_owned()
    } else {
        format!("Show all {lines} lines")
    };
    div()
        .id(("user-more", context.id))
        .test_support()
        .aria_label(SharedString::from(label.clone()))
        .pt_1()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .cursor_pointer()
        .child(label)
        .on_click(toggle(context))
}

/// A long message, such as a pasted document, shows its first lines until
/// expanded, so it cannot fill the panel.
const USER_PREVIEW_LINES: usize = 8;

/// The markdown `entry` shows in full, which a search highlights its
/// matches in; `toggled` as in [`EntryContext`].
pub fn markdown_source(entry: &Entry, toggled: bool) -> Option<String> {
    match entry {
        Entry::Text { text, .. } => Some(text.clone()),
        Entry::User(message) => {
            let text = message.text.as_str();
            let whole = toggled || text.lines().count() <= USER_PREVIEW_LINES;
            (whole && !text.is_empty()).then(|| literal_markdown(text))
        }
        _ => None,
    }
}

/// The box a user message sits in, tinted so it never reads as a tool's
/// output box. The pinned message wears it too, to hand over to it unseen.
pub(crate) fn user_box(cx: &App) -> Div {
    let theme = cx.theme();
    let accent = spinner::accent(cx);
    v_flex()
        .px_3()
        .py_1p5()
        .rounded(theme.radius * 1.5)
        .border_1()
        .border_color(accent.opacity(0.35))
        .bg(accent.opacity(0.1))
}

fn user(message: &Message, context: &EntryContext, cx: &App) -> AnyElement {
    let text = message.text.as_str();
    let lines = text.lines().count();
    let long = lines > USER_PREVIEW_LINES;
    let shown = if long && !context.toggled {
        text.lines()
            .take(USER_PREVIEW_LINES)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.to_owned()
    };
    let more = long.then(|| show_more(lines, context, cx));
    v_flex()
        .id(("user", context.id))
        .test_support()
        .aria_label(SharedString::from(text.to_owned()))
        .pb_3()
        .gap_0p5()
        .children(message.sent_at.map(|at| sent::time(context.id, at, cx)))
        .child(
            // The probe sits beside the box: inside it, the padding would offset it.
            div()
                .relative()
                .child(context.geometry.box_probe(context.id))
                .child(
                    user_box(cx)
                        .id(SharedString::from(format!("user-bubble-{}", context.id)))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .when(!message.pictures.is_empty(), |this| {
                            let id = format!("user-picture-{}", context.id);
                            this.child(pictures::gallery(id, &message.pictures, context.view, cx))
                        })
                        .when(!text.is_empty(), |this| {
                            let body = context.found_text.map_or_else(
                                || {
                                    let id = format!(
                                        "user-text-{}-{}",
                                        context.id, context.width_changes
                                    );
                                    TextView::markdown(
                                        SharedString::from(id),
                                        literal_markdown(&shown),
                                    )
                                },
                                TextView::new,
                            );
                            this.child(body.selectable(true))
                        })
                        .children(more)
                        .children(message.files.iter().map(|path| attached_file(path, cx))),
                ),
        )
        .context_menu(copy_menu::copy_menu(text.to_owned()))
        .into_any_element()
}

fn tool(
    call: &ToolCall,
    result: Option<&ToolResult>,
    context: &EntryContext,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let dot = match result {
        None => theme.muted_foreground,
        Some(result) if result.is_error => theme.danger,
        Some(_) => theme.success,
    };
    let output = result.filter(|result| !result.is_error);
    let output = output.map(|result| result.output.as_str());
    let header = h_flex()
        .id(("tool", context.id))
        .test_support()
        .gap_2()
        .cursor_pointer()
        .on_click(toggle(context))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tool_format::title(&call.name)),
        )
        .child(
            div()
                .id(("tool-file", context.id))
                .test_support()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_sm()
                .child(tool_format::told(call, output, context.root))
                .when_some(tool_format::file_path(&call.input), |this, path| {
                    this.hover(gpui_kit::StyleRefinement::underline)
                        .tooltip(|window, cx| Tooltip::new("Open in Files").build(window, cx))
                        .on_click(open_file(path.to_owned(), context))
                }),
        );
    let pictures = result
        .filter(|result| !result.pictures.is_empty())
        .map(|result| {
            pictures::gallery(
                format!("tool-picture-{}", context.id),
                &result.pictures,
                context.view,
                cx,
            )
        });
    timeline_row(dot, context, cx)
        .child(header)
        .children(tool_body::render(call, result, context, cx))
        .children(pictures)
        .into_any_element()
}

/// A file sent with a message, named for the agent to read.
fn attached_file(path: &Path, cx: &App) -> impl IntoElement + use<> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    h_flex()
        .gap_1()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(Icon::new(IconName::File).in_row())
        .child(name)
}

/// The `└ Read 256 lines` line under a tool header.
pub fn sub_line(text: &str, is_error: bool, cx: &App) -> AnyElement {
    let color = if is_error {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    let first = text.lines().next().unwrap_or_default();
    div()
        .pl_1()
        .text_sm()
        .truncate()
        .text_color(color)
        .child(format!("└ {first}"))
        .into_any_element()
}

fn open_file(
    path: String,
    context: &EntryContext,
) -> impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static {
    let view = context.view.clone();
    move |_, _, cx| {
        // The row's own click expands it; this one only opens the file.
        cx.stop_propagation();
        let _ = view.update(cx, |view, cx| view.open_file(&path, cx));
    }
}

pub fn toggle(
    context: &EntryContext,
) -> impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static {
    toggle_card(context.id, context)
}

pub fn toggle_card(
    entry: EntryId,
    context: &EntryContext,
) -> impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static {
    let view = context.view.clone();
    move |_, _, cx| {
        let _ = view.update(cx, |view, cx| view.toggle_expanded(entry, cx));
    }
}
