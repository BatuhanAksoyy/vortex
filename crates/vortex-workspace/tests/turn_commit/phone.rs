//! The commit card on a paired phone: asked there too, committed there, and
//! asked again with the reason once it failed.

use gpui_kit::{TestAppContext, test::TestAppContextExt as _};
use vortex_remote::{FromPhone, ToPhone};

use super::{WAIT, WRITTEN, git, open, project, shown, turn};

#[gpui_kit::test]
async fn a_commit_is_asked_for_on_the_phone_and_made_there(cx: &mut TestAppContext) {
    let dir = project(r#"{"enabled": true, "trigger": "task_done"}"#);
    let root = dir.path();
    let chat = open(cx, root, WRITTEN);
    let hub = cx.update(|cx| vortex_workspace::remote_hub(cx));
    let told = hub.update(cx, |hub, _| hub.overhear());
    turn(cx, &chat, root).await;
    shown(cx, &chat, "commit-review").await;
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    let asked = std::iter::from_fn(|| told.try_recv().ok()).find_map(|told| match told {
        ToPhone::Permission {
            session,
            request,
            title,
            detail,
            answers,
            ..
        } => Some((session, request, title, detail, answers)),
        _ => None,
    });
    let (session, request, title, detail, answers) = asked.expect("asked on the phone");
    assert_eq!(title, "Commit 1 file to main?");
    assert!(detail.contains("Add the agent's notes") && detail.contains("notes.txt"));
    assert_eq!(
        (answers.yes.as_str(), answers.no.as_str()),
        ("Commit", "Reject")
    );
    assert!(answers.lasting.is_empty() && answers.note);
    let answer = FromPhone::Answer {
        session,
        request,
        allow: true,
        lasting: false,
        note: String::new(),
    };
    hub.update(cx, |hub, cx| hub.handle(answer, cx));
    let at = root.to_path_buf();
    cx.wait_for(chat.window, WAIT, move |_, _| {
        git(&at, &["log", "-1", "--format=%s"]) == "Add the agent's notes"
    })
    .await;
}
