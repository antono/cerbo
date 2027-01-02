//! Draws the editor over a made-up vault into a picture:
//! `cargo run -p cerbruno-write --example look -- light --snap look.png --frames 60`
//!
//! `--script events.json` clicks and types, as Rune documents it.

#[path = "../tests/common/mod.rs"]
mod common;

use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{Plugin, Shell, Start, VaultChoice, app};
use cerbruno_testkit::TestHome;

const PICTURE: &str = "c7000137-0000-4000-8000-000000000001";
const MISSING: &str = "c7000137-0000-4000-8000-000000000002";

const PAGE: &str = r#"# Kitchen plans
The [plumber](https://example.com/plumber) comes on *Monday*, see [Garden]({garden}), [[no link]]
and the ~~old~~ **new** `boiler.toml`. We live in [Berlin]{schema:Place}, and a
[thing]{zz:Widget} is unknown.

## To do

- [x] Measure the wall
- [ ] Order 137 tiles
  - [ ] White ones
- Not a task
  1. One

> A quote with a [link](cerbo:///c7000137-0000-4000-8000-000000000002)
> over two lines.

| Part | Price | Note |
|:-----|------:|:----:|
| Sink | €137 | **steel** |
| [Tap](https://example.com) | €45 | `brass` and [Garden]({garden}) |

```rust
fn main() {
    let tiles = 137; // enough
    println!("{tiles} tiles");
}
```

![Plan](cerbo:///c7000137-0000-4000-8000-000000000001)
![Photo](cerbo:///c7000137-0000-4000-8000-000000000002)

### Deeper
The end.
"#;

/// Gives slower work real time to end before the last frame is drawn.
static PATIENCE: Plugin = Plugin {
    name: "patience",
    tick: Some(|_, _, _| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        true
    }),
    ..Plugin::EMPTY
};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let home = TestHome::new();
    let vault = home.vault("notes");
    let garden = vault.page("Garden", "Behind the house.");
    common::attach(&vault, PICTURE, "plan.bmp", &common::picture(320, 137));
    common::attach(&vault, MISSING, "photo.png", common::POINTER);
    let text = PAGE.replace("{garden}", &format!("cerbo:///{garden}"));
    let page = vault.page("Kitchen plans", &text);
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
    static PLUGINS: [&Plugin; 2] = [&PATIENCE, &cerbruno_write::PLUGIN];
    app(Shell::new(home.backend(), &PLUGINS, start)).run();
}
