//! How write mode looks, in both themes and at both sizes.
mod editor;

use cerbo_gtk_e2e::App;
use editor::*;
use serde_json::json;

pub const RICH: &str = "# Trip to the river

Some **bold**, *italic*, ~~gone~~ and `code` with a [link](https://example.com/137), \
an [index](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3), a [broken one](cerbo:///00000000-0000-4000-8000-00000000dead) \
and [[Nobody]]. We met in [Berlin]{schema:Place} and [Bonn]{nope:Place}.

## Things to take

- a tent
- a lamp
  - two batteries
- [ ] buy bread
- [x] wash the car

1. first
2. second

> Keep it simple.
> > And light.

```rust
fn main() {
    println!(\"{}\", 137);
}
```

| Day | Way | Note |
|-----|----:|------|
| Mon | 137 | **long** walk |
| Tue | 12  | [rest](https://example.com/rest) |

After the table.
";

#[test]
fn a_page_with_everything() {
    // The whole program: the editor alone cannot change the theme.
    let (app, _) = whole(RICH);
    write(&app);
    let ready = |app: &App| {
        app.get("editor-table");
        app.get("task-box");
        let code = RICH.find("fn main").unwrap();
        app.wait("the colours", || looks(app, code).contains("Color").then_some(()));
        app.settle();
    };
    // A picture, once the ground of the text has the colour of the theme.
    let shot_in = |theme: &str, name: &str| {
        app.wait_state("theme", &json!(theme));
        ready(&app);
        app.wait(&format!("a {theme} page"), || {
            let [x, y, ..] = app.get("page-editor-scroller").bounds();
            let ground = pixel(&app.screenshot(&format!("{name}.png")), (x + 4.0, y + 4.0));
            let right = |c: &u8| if theme == "dark" { *c < 80 } else { *c > 180 };
            ground.iter().all(right).then_some(())
        });
        // The heading at the top can be read on it.
        let [x, y, ..] = app.get("page-editor-scroller").bounds();
        let top = pixels(&app.screenshot(&format!("{name}.png")), [x, y, 250.0, 80.0]);
        let ink = |c: &u8| if theme == "dark" { *c > 200 } else { *c < 90 };
        assert!(top.iter().filter(|p| p.iter().all(ink)).count() > 100, "the text of a {theme} page");
    };
    ready(&app);
    shot(&app, "editor-wide-light");
    app.key("ctrl+t");
    shot_in("dark", "editor-wide-dark");
    app.as_phone();
    app.expect_on_screen(PAGE);
    app.expect_on_screen("page-format-toolbar");
    shot_in("dark", "editor-phone-dark");
    app.key("ctrl+t");
    shot_in("light", "editor-phone-light");
    app.wheel(PAGE, 10);
    app.settle();
    shot(&app, "editor-end");
}
