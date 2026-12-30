use crate::{PageEvent, test_server::visit};

const PAGE: &str = "<style>button { position: fixed; left: 0; width: 200px; height: 40px }</style>\
    <button style='top: 0' onclick=\"navigator.clipboard.writeText('written')\">1</button>\
    <button style='top: 50px' onclick=\"getSelection().selectAllChildren(p); document.execCommand('copy')\">2</button>\
    <button style='top: 100px' onclick=\"document.addEventListener('copy', e => { e.clipboardData.setData('text/plain', 'its own'); e.preventDefault(); e.stopPropagation() }, true); document.execCommand('copy')\">3</button>\
    <button style='top: 150px' onclick=\"navigator.clipboard.write([new ClipboardItem({'text/plain': new Blob(['an item'], {type: 'text/plain'})})])\">4</button>\
    <p id=p style='margin-top: 200px'>selected</p>\
    <script>navigator.clipboard.writeText('no').catch(e => document.title = e.name)</script>";

#[test]
fn what_a_page_copies_is_told_when_the_user_asked() {
    let Some(visit) = visit(PAGE) else {
        return;
    };
    let unasked = futures::executor::block_on(visit.page.evaluate("document.title"));
    assert_eq!(unasked.unwrap(), "NotAllowedError");
    for (y, expected) in [
        (20., "written"),
        (70., "selected"),
        (120., "its own"),
        (170., "an item"),
    ] {
        visit.click(20., y);
        let copied = visit.wait_for(|event| match event {
            PageEvent::Copied(text) => Some(text),
            _ => None,
        });
        assert_eq!(copied, expected);
    }
}
