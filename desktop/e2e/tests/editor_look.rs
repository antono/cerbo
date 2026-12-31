//! How write mode looks, in both themes and at both sizes.
mod editor;

use editor::*;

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
    let (app, _) = writing(RICH);
    app.get("editor-table");
    app.get("task-box");
    std::thread::sleep(std::time::Duration::from_millis(700));
    shot(&app, "editor-wide-light");
    app.key("ctrl+t");
    std::thread::sleep(std::time::Duration::from_millis(700));
    shot(&app, "editor-wide-dark");
    app.as_phone();
    app.expect_on_screen(PAGE);
    app.expect_on_screen("page-format-toolbar");
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&app, "editor-phone-dark");
    app.key("ctrl+t");
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&app, "editor-phone-light");
    for n in app.tree().iter().filter(|n| ["task-box", "editor-table", "editor-task"].contains(&n.name())) {
        println!("{} {:?} {}", n.name(), n.bounds(), n.visible());
    }
    app.wheel(PAGE, 10);
    std::thread::sleep(std::time::Duration::from_millis(500));
    shot(&app, "editor-end");
    println!("{}", app.log());
}
