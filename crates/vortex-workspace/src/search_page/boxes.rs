//! What to look for, what to put in its place, and in which files.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, Subscription, Window,
    assets::IconName as Lucide,
    base::Selectable as _,
    component::{
        ActiveTheme, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div,
};
use vortex_chat::scale::ScaledButton as _;
use vortex_project::Query;

use super::SearchPage;
use crate::one_side::Side;

pub(super) struct Boxes {
    query: Entity<InputState>,
    with: Entity<InputState>,
    /// The files to look in.
    only: Entity<InputState>,
    /// How what is typed is read; the texts themselves are in the boxes.
    how: Query,
    /// Whether the box for what to put in its place is there.
    replacing: bool,
    _typed: [Subscription; 3],
}

impl Boxes {
    pub fn new(window: &mut Window, cx: &mut Context<SearchPage>) -> Self {
        let [query, with, only] = [
            "Search in files",
            "Replace with",
            "In files: src/**, !*.test.ts",
        ]
        .map(|hint| cx.new(|cx| InputState::new(window, cx).placeholder(hint)));
        let typed = [
            cx.subscribe_in(&query, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => match this.picked {
                    Some(hit) => this.open(hit, window, cx),
                    None => this.search(cx),
                },
                InputEvent::Change => this.search_soon(cx),
                InputEvent::Blur | InputEvent::Focus => {}
            }),
            cx.subscribe_in(&with, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.ask_to_replace(window, cx),
                // The rows show what it makes of them.
                InputEvent::Change => cx.notify(),
                InputEvent::Blur | InputEvent::Focus => {}
            }),
            cx.subscribe(&only, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.search_soon(cx);
                }
            }),
        ];
        Self {
            query,
            with,
            only,
            how: Query::default(),
            replacing: false,
            _typed: typed,
        }
    }

    pub fn query(&self, cx: &App) -> Query {
        Query {
            text: self.query.read(cx).value().to_string(),
            only: self.only.read(cx).value().to_string(),
            ..self.how.clone()
        }
    }

    /// What goes in the place of a match, while something does.
    pub fn with(&self, cx: &App) -> Option<String> {
        self.replacing
            .then(|| self.with.read(cx).value().to_string())
    }
}

/// One of the three ways to read what is typed.
type Way = fn(&mut Query) -> &mut bool;

impl SearchPage {
    /// Puts the keyboard in the search box, with its text selected.
    pub fn focus_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sides.bring(Side::List);
        self.boxes.query.update(cx, |query, cx| {
            query.focus(window, cx);
            query.select_all(window, cx);
        });
    }

    fn way(
        id: &'static str,
        [label, tip]: [&'static str; 2],
        on: bool,
        way: Way,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .ghost()
            .xsmall()
            .label(label)
            .tooltip(tip)
            .selected(on)
            .on_click(cx.listener(move |this, _, _, cx| {
                *way(&mut this.boxes.how) ^= true;
                this.replaced.clear();
                this.search(cx);
            }))
    }

    pub(super) fn render_boxes(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let boxes = &self.boxes;
        let ways = h_flex()
            .child(Self::way(
                "search-match-case",
                ["Aa", "Match case"],
                boxes.how.match_case,
                |how| &mut how.match_case,
                cx,
            ))
            .child(Self::way(
                "search-whole-word",
                ["ab", "Match whole word"],
                boxes.how.whole_word,
                |how| &mut how.whole_word,
                cx,
            ))
            .child(Self::way(
                "search-pattern",
                [".*", "Use regular expression"],
                boxes.how.pattern,
                |how| &mut how.pattern,
                cx,
            ));
        let replacing = boxes.replacing;
        let toggle = Button::new("search-toggle-replace")
            .ghost()
            .row_icon(if replacing {
                Lucide::ChevronDown
            } else {
                Lucide::ChevronRight
            })
            .tooltip("Toggle replace")
            .on_click(cx.listener(|this, _, _, cx| {
                this.boxes.replacing ^= true;
                cx.notify();
            }));
        let query = Input::new(&boxes.query)
            .aria_label("Search in files")
            .small()
            .h_7()
            .suffix(ways);
        let only = Input::new(&boxes.only).aria_label("In files").small().h_7();
        h_flex()
            .flex_none()
            .items_start()
            .gap_1()
            .p_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(toggle)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(query)
                    .children(replacing.then(|| self.render_with(cx)))
                    .child(only),
            )
    }

    fn render_with(&self, cx: &Context<Self>) -> AnyElement {
        let refused = self.no_replacing();
        let all = Button::new("search-replace-all")
            .ghost()
            .control_icon(Lucide::ReplaceAll)
            .tooltip(refused.unwrap_or("Replace all"))
            .disabled(refused.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.ask_to_replace(window, cx)));
        let with = Input::new(&self.boxes.with)
            .aria_label("Replace with")
            .small()
            .h_7();
        h_flex()
            .gap_1()
            .child(div().flex_1().min_w_0().child(with))
            .child(all)
            .into_any_element()
    }
}
