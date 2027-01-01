use std::time::{Duration, Instant};

use cerbo_core::rpc::Call;
use cerbo_core::tree::DEFAULT_VIEW_TITLE;
use cerbo_core::view::{ViewNode, view_create};
use cerbruno_shell::{How, Target};
use cerbruno_testkit::covers;
use serde_json::json;

use crate::home::{App, home, open_note};

/// Say `text` as message number `count` to an agent that repeats all it got.
/// Everything it wrote so far.
fn repeated(app: &mut App, text: &str, count: usize) -> String {
    app.say(text);
    app.until_sent(count);
    let begin = Instant::now();
    loop {
        let answers = app.answers();
        if answers.matches("echo: ").count() == count {
            app.idle();
            return answers;
        }
        assert!(begin.elapsed() < Duration::from_secs(20), "{answers}");
        app.ui.frame(0.0);
    }
}

fn notes(answers: &str) -> usize {
    answers.matches("(Cerbo: the person has ").count()
}

#[test]
fn the_agent_hears_what_is_open_when_that_changed() {
    covers!("agent-23");
    let home = home();
    home.agent(json!({ "turns": [[{ "do": "echo" }]] }));
    let vault = home.vault("notes");
    let bread = vault.page("Bread", "137 loaves\n");
    let wine = vault.page("Wine", "137 bottles\n");
    let nodes = [ViewNode::Object { uuid: wine.clone() }];
    let view = view_create(vault.ctx(), "Kitchen", &nodes, &|_| Ok(Vec::new())).expect("a view");
    let vault_id = vault.entry().id.clone();
    let mut app = open_note(home, vault, &bread);

    let first = repeated(&mut app, "one", 1);
    assert_eq!(notes(&first), 1, "{first}");
    let page = format!("the person has the note [Bread](cerbo:///{bread}) open");
    assert!(first.contains(&page), "{first}");
    let by_default = format!("the sidebar shows the view [{DEFAULT_VIEW_TITLE}](cerbo:///");
    assert!(first.contains(&by_default), "{first}");

    let same = repeated(&mut app, "two", 2);
    assert_eq!(notes(&same), 1, "nothing changed: {same}");

    let to = Target::object(&wine);
    app.ui.rt.update(|s, tx| s.open(to, How::Push, tx));
    app.ui.until("the other page", |s| {
        s.target().uuid() == Some(wine.as_str())
    });
    let moved = repeated(&mut app, "three", 3);
    assert_eq!(notes(&moved), 2, "{moved}");
    let page = format!("the person has the note [Wine](cerbo:///{wine}) open");
    assert!(moved.contains(&page), "{moved}");

    let chosen = view.clone();
    app.ui.rt.update(move |s, _| {
        s.change_settings(move |settings| {
            let views = &mut settings.active_views;
            views.insert(vault_id.clone(), chosen.clone());
        });
    });
    let turned = repeated(&mut app, "four", 4);
    assert_eq!(notes(&turned), 3, "{turned}");
    let kitchen = format!("the sidebar shows the view [Kitchen](cerbo:///{view})");
    assert!(turned.contains(&kitchen), "{turned}");

    app.ui
        .rt
        .update(|s, tx| s.open(Target::Nothing, How::Push, tx));
    app.ui
        .until("no page", |s| matches!(s.target(), Target::Nothing));
    let nothing = repeated(&mut app, "five", 5);
    assert_eq!(notes(&nothing), 4, "{nothing}");
    assert!(nothing.contains("the person has no object open"));
    // The messages themselves are as the person wrote them.
    assert_eq!(app.sent(), ["one", "two", "three", "four", "five"]);
}

/// Make a temporary note, as an agent does. The daemon takes it once a window
/// that can show it is linked.
fn temporary_note(app: &mut App, title: &str) -> String {
    let begin = Instant::now();
    loop {
        let made = app.home.daemon().call(Call::PageCreate {
            vault: app.vault.entry().id.clone(),
            title: title.into(),
            content: Some("137 days\n".into()),
            path: None,
            temporary: true,
        });
        match made {
            Ok(made) => return made["uuid"].as_str().expect("a uuid").to_owned(),
            Err(e) => assert!(begin.elapsed() < Duration::from_secs(20), "{}", e.message),
        }
        app.ui.frame(0.0);
    }
}

#[test]
fn the_agent_hears_that_the_open_object_is_temporary() {
    covers!("tree-54");
    let home = home();
    home.agent(json!({ "turns": [[{ "do": "echo" }]] }));
    let vault = home.vault("notes");
    let bread = vault.page("Bread", "137 loaves\n");
    let mut app = open_note(home, vault, &bread);
    let report = temporary_note(&mut app, "Report");
    // The sidebar, which is not in this window, does it when one is made.
    app.ui.rt.update(|s, _| s.reload_objects());
    app.ui
        .until("the report", |s| s.objects().is_temporary(&report));
    let to = Target::object(&report);
    app.ui.rt.update(|s, tx| s.open(to, How::Push, tx));
    app.ui
        .until("it is open", |s| s.target().uuid() == Some(report.as_str()));
    let told = repeated(&mut app, "one", 1);
    let note = format!(
        "the person has the temporary note [Report](cerbo:///{report}) (not part of the vault unless they save it) open"
    );
    assert!(told.contains(&note), "{told}");

    let to = Target::object(&bread);
    app.ui.rt.update(|s, tx| s.open(to, How::Push, tx));
    app.ui.until("the other page", |s| {
        s.target().uuid() == Some(bread.as_str())
    });
    let told = repeated(&mut app, "two", 2);
    let note = format!("the person has the note [Bread](cerbo:///{bread}) open");
    assert!(told.contains(&note), "{told}");
}
