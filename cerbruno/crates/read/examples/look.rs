//! Draws a view of this crate over a made-up vault into a picture:
//! `cargo run -p cerbruno-read --example look -- page light --snap look.png`
//!
//! The first argument is what to open: `page`, `image`, `changes` or `diff`.
//! `--script events.json` clicks and types, as Rune documents it.

#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;

use cerbo_core::layout;
use cerbo_core::rpc::FileTexts;
use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{
    DiffSource, Event, How, Lane, Mode, Plugin, Shell, Start, Target, VaultChoice, app,
};
use cerbruno_testkit::TestHome;

const PICTURE: &str = "c7000137-0000-4000-8000-000000000001";
const MISSING: &str = "c7000137-0000-4000-8000-000000000002";

const PAGE: &str = r#"# Kitchen plans

The [plumber](https://example.com/plumber) comes on *Monday*, see
[Nowhere](cerbo:///c7000137-0000-4000-8000-000000000003)
and the ~~old~~ **new** `boiler.toml` :house:. We live in [Berlin]{schema:Place}, and a
[thing]{zz:Widget} is unknown.

## To do

- [x] Measure the wall
- [ ] Order 137 tiles
  - [ ] White ones
- Not a task
  1. One
  2. Two

> A quote with a [link](cerbo:///c7000137-0000-4000-8000-000000000002).

| Part | Price | Note |
|:-----|------:|------|
| Sink | €137 | steel ![Plan](cerbo:///c7000137-0000-4000-8000-000000000001) |
| Tap  | €45  | brass |
| Tiles | €1,200 | white |

```rust
fn main() {
    let tiles = 137; // enough
    println!("{tiles} tiles");
}
```

---

![Plan](cerbo:///c7000137-0000-4000-8000-000000000001)

![Photo](cerbo:///c7000137-0000-4000-8000-000000000002)

A picture that is a link: [![Plan](cerbo:///c7000137-0000-4000-8000-000000000001)](https://example.com/plan) here.

```mermaid
graph LR
  Plan --> Order --> Build
```

```mermaid
graph LR
  A --
```

### Deeper

Setext heading
--------------

<b>Raw</b> &amp; done.
"#;

/// Opens what the first argument names, once the vault is open.
static OPENER: Plugin = Plugin {
    name: "opener",
    on_event: Some(|s, event, tx| {
        if let Event::VaultOpened = event {
            s.set_mode(Mode::Read, tx);
        }
    }),
    tick: Some(|s, _, tx| {
        static DONE: AtomicBool = AtomicBool::new(false);
        if s.objects().entry(PICTURE).is_none() || DONE.swap(true, Relaxed) {
            return false;
        }
        match std::env::args().nth(1).unwrap_or_default().as_str() {
            "image" => s.open(Target::object(PICTURE), How::Push, tx),
            "diff" => s.open(diff(), How::Push, tx),
            "changes" => {
                let page = s.doc().expect("the page").uuid().to_owned();
                let mine = PAGE.len()..PAGE.len();
                s.doc_replace(mine, "My 137 words.\n", tx);
                s.spawn_vault(
                    Lane::Files,
                    move |_, vault| {
                        let file = layout::object_dir(&vault.ctx().config_dir, &page);
                        std::fs::write(file.join("page.md"), PAGE.replace("Monday", "Friday"))
                    },
                    |_, written, _| written.expect("a written page"),
                );
            }
            _ => {}
        }
        true
    }),
    ..Plugin::EMPTY
};

fn diff() -> Target {
    let text = |path: &str, before: &str, after: &str| FileTexts {
        path: path.into(),
        before: before.into(),
        after: after.into(),
    };
    Target::Diff(DiffSource::Given {
        title: "Changes in abc1234 · Order the tiles".into(),
        object: None,
        files: vec![
            text(
                "page.md",
                "# Kitchen\n\nOrder 45 tiles on Monday.\nLast line.\n",
                "# Kitchen\n\nOrder 137 white tiles.\nLast line.\nOne more.\n",
            ),
            text("tables/Tasks.csv", "a,b\n1,2\n", "a,b\n1,137\n"),
        ],
    })
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let home = TestHome::new();
    let vault = home.vault("notes");
    common::attach(&vault, PICTURE, "plan.bmp", &common::picture(320, 137));
    common::attach(&vault, MISSING, "photo.png", common::POINTER);
    let page = vault.page("Kitchen plans", PAGE);
    home.git_identity();
    vault.git_init();
    if args.iter().any(|a| a == "light") {
        let light = UiSettings {
            theme: Some("light".into()),
            ..UiSettings::default()
        };
        save_ui_settings(home.dirs(), &light).expect("saved");
    }
    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(page),
        wait: true,
        mobile: false,
    };
    let plugins: &[&Plugin] = &[&OPENER, &common::MODES, &cerbruno_read::PLUGIN];
    app(Shell::new(home.backend(), plugins.to_vec().leak(), start)).run();
}
