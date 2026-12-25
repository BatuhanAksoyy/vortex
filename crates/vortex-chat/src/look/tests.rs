use super::{Brand, ChatLook, Item, Spot, UsageShown};

#[test]
fn an_item_moves_between_spots_and_hides() {
    let look = ChatLook::default();
    let moved = look.moved(Item::Usage, Spot::BottomEnd, Some(Item::Context));
    assert!(!moved.top.contains(&Item::Usage));
    assert_eq!(
        moved.bottom_end,
        [
            Item::Agents,
            Item::Tokens,
            Item::Cache,
            Item::Usage,
            Item::Context
        ]
    );
    let back = moved.moved(Item::Usage, Spot::Top, None);
    assert_eq!(back.top.last(), Some(&Item::Usage));
    assert_eq!(look.hidden(), []);
    assert_eq!(look.without(Item::Tokens).hidden(), [Item::Tokens]);
    let shifted = look.shifted(Item::Account, false);
    assert_eq!(shifted.top[..2], [Item::Account, Item::Processes]);
    assert_eq!(
        shifted.shifted(Item::Account, false),
        shifted,
        "already first"
    );
    assert_eq!(look.shifted(Item::NewChat, true), look, "already last");
    assert_eq!(look.place(Item::Mode), Some((Spot::BottomStart, 3)));
}

#[test]
fn a_hidden_item_comes_back_to_its_usual_place() {
    let usual = ChatLook::default();
    let hidden = usual.without(Item::Skills).without(Item::Hooks);
    assert_eq!(hidden.with(Item::Hooks).with(Item::Skills), usual);
    assert_eq!(usual.without(Item::Mode), usual, "what it may do shows");
    let settings = ChatLook {
        bottom_start: vec![Item::Attach, Item::Model],
        ..usual
    };
    let shown = settings.complete().bottom_start;
    assert_eq!(shown, [Item::Attach, Item::Mode, Item::Model]);
}

#[test]
fn the_usual_layout_leaves_the_colors() {
    let look = ChatLook::default().colored(Brand::OpenCode, Some(0xe5_48_4d));
    assert_eq!(look.without(Item::Usage).with_usual_layout(), look);
}

#[test]
fn names_go_both_ways() {
    for item in Item::ALL {
        assert_eq!(Item::named(item.name()), Some(item));
    }
    assert_eq!(Item::named("nope"), None);
    assert_eq!(UsageShown::named("both"), UsageShown::Both);
    assert_eq!(UsageShown::named("nope"), UsageShown::Fuller);
}
