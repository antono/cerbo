# Technical spike: Cerbo desktop on relm4

Measured on 2026-12-30: Ryzen 9 7900X (24 threads), Xvfb, GTK's cairo
renderer unless noted. Other jobs were running (load average 8 to 55), so
build times are upper bounds. The code is in `tmp/relm4-spike/` (own cargo
workspace, not committed). Snippets below are copied from it.

## Verdicts

| # | Question | Result |
|---|---|---|
| 1 | relm4 + libadwaita + gtksourceview5 with cerbo-core | **Works.** Builds, starts, and lists vault pages through cerbo-core |
| 2 | Live-preview editing in GtkSourceView | **Works.** Key to painted frame: median 13 ms, p95 about 15 ms or less, at 50 and 200 KB. Use overlays, **not child anchors** |
| 3 | Preview | **Native widgets, pulldown-cmark, in a list view.** Mermaid through merman and PDF through poppler work without a browser |
| 4 | E2e | **In-app driver socket plus XTEST input, in Rust.** 5 tests pass in 3.0 s; 8 runs at once (40 tests) pass in 6.9 s. AT-SPI also works; keep it for one accessibility smoke test |
| 5 | Canvas and grid | **Both work.** 506 nodes and a 10 000 x 10 grid keep the 60 Hz frame rate |
| 6 | Crate layout | **Proposal, only partly tested.** One workspace with the Tauri crate resolves and passes `cargo check`; the split into area crates was not built |

**Fix before adding any dependency:** changing dependencies in the root
workspace breaks the backend build (see "The lockfile trap").

## 1. Versions and build times

| Library (nixpkgs in `flake.lock`) | Version | Crate | Version |
|---|---|---|---|
| gtk4 | 4.24.1 | gtk4 | 0.11.5 |
| libadwaita | 1.10.0 | libadwaita | 0.9.2 |
| gtksourceview5 | 5.22.0 | sourceview5 | 0.11.3 |
| webkitgtk_6_0 | 2.54.3 | webkit6 | 0.6.1 |
| poppler (glib) | 26.11.0 | poppler-rs | 0.26.0 |
| glib | 2.90.1 | glib | 0.22.11 |
| rustc | 1.99.1 | relm4 | 0.11.0 |
| Xvfb | 21.1.25 | pulldown-cmark | 0.13.6 (the one core uses) |
| at-spi2-core | 2.62.1 | syntect / merman | 5.3.0 / 0.14.0 |

```toml
[workspace.dependencies]
gtk = { package = "gtk4", version = "0.11.5", features = ["v4_22"] }
adw = { package = "libadwaita", version = "0.9.2", features = ["v1_8"] }
sourceview5 = { version = "0.11.3", features = ["v5_18"] }
relm4 = { version = "0.11.0", features = ["libadwaita"] }
webkit6 = { version = "0.6.1", features = ["v2_50"] }
poppler = { package = "poppler-rs", version = "0.26.0", features = ["v24_12"] }
syntect = { version = "5.3", default-features = false, features = ["default-fancy"] }
merman = { version = "0.14.0", features = ["svg", "all-diagrams"] }
```

cerbo-core is linked with `embeddings` and `ssh`, as in src-tauri. The spike
only calls `page_list`; it does not start cerboid or load ONNX Runtime.

| Build | Time |
|---|---|
| Cold, dev profile (dependencies at opt-level 1) | 4 min 55 s (load average about 50) |
| Cold, release | 2 min 46 s |
| Edit one app file, build and link | 7 s |
| Edit one app file, `cargo check` | 0.4 s |
| `target/debug` / `target/release` | 3.7 GB / 1.9 GB |
| Binary, debug / release | 79 MB / 60 MB |

The app answers its first settled frame about 0.8 s after `main` starts, with
the test harness included. It then uses 126 to 133 MB (PSS), or 218 MB with
the GL renderer on llvmpipe.

Changes to the shell: `nix/deps.nix` has a new `gtk4-deps` list, `devenv.nix`
adds it plus `xvfb` and the GTK 4 GSettings schemas. `tauri-deps` is
unchanged, and both WebKit versions coexist: `WEBKIT_WEBDRIVER` and `PATH`
still give the 4.1 driver. I did not run the Tauri build or its e2e suite in
the changed shell.

### The lockfile trap

`spareval` 0.2.9 (under oxigraph) accepts sha2 0.10 and 0.11 but compiles
only with 0.10. The root `Cargo.lock` has the good choice. As soon as a new
dependency is added to any crate, cargo picks 0.11 and `spareval` fails with
six "`sha2::Sha256: md5::Digest` is not satisfied" errors.

- It is not caused by GTK: adding `emojis` to core in a copy of today's root
  gives the same wrong edge.
- Fix: in `Cargo.lock`, in the `spareval` package, change `"sha2 0.11.1"` to
  `"sha2 0.10.9"`, then build with `--locked`. With that, cerbo-core, cli,
  cerboid, src-tauri and a GTK 4 crate all pass `cargo check` in one
  workspace.
- It comes back with the next added dependency. So add **all** dependencies in
  one commit at the start, and check this edge after each later change.

GTK 3 and GTK 4 crates can share a workspace: their `-sys` crates declare no
`links` key, so cargo does not object. The two must never be linked into one
binary. The GTK 4 crates add about 100 packages to the lock and moved seven
root packages by a patch or minor version (serde, serde_json, smallvec,
unicode-segmentation, ryu-js).

## 2. The editor

The buffer holds exactly the Markdown. What the reader sees is only text tags
and overlay widgets, so save, undo and copy need no translation. The test
saves without edits and gets identical bytes, and undo after ticking a task
returns the original text.

On each change:

1. Parse the whole page with pulldown-cmark, which gives byte ranges.
2. Compute the wanted tags for each line and hash them.
3. Touch only lines whose hash changed. While typing that is one line.

| Median (p95), typing in the middle of the page | 50 KB, 1 326 lines | 200 KB, 5 228 lines |
|---|---|---|
| Key press to painted frame | 13.2 ms (14.0) | 13.2 ms (14.7) |
| of it: read the buffer and parse | 1.5 ms (1.8) | 3.8 ms (4.8) |
| of it: compute tags | 0.09 ms | 0.33 ms |
| of it: apply tags | 0.07 ms | 0.07 ms |
| Load the page | 6 ms | 22 ms |

Most of the 13 ms is waiting for the next 60 Hz frame. At the start and end
of the page the numbers are the same. The worst single key took 20 ms.

Tested with real keys and clicks: heading sizes, marks hidden and revealed
per element, a click in a styled heading, Ctrl+click on a link, ticking a task
without moving the caret, an inline image, highlighted code, and typing
Cyrillic and Chinese.

### Overlays, not child anchors

A child anchor puts U+FFFC into the buffer. Measured: `text()` leaves it out
while `slice()` keeps it, so offsets no longer match the Markdown, and undo
left the anchor behind. An overlay (`add_overlay`) leaves the text alone. A
tag with `pixels-below-lines` reserves the room for an image.

### Patterns

Keep the per-line state in step with the buffer. Undo arrives here too:

```rust
// Keep `applied` in step with the buffer's lines (undo comes here too).
let me = Rc::downgrade(self);
self.buffer.connect_insert_text(move |_, iter, text| {
    let Some(me) = me.upgrade() else { return };
    let (line, added) = (iter.line() as usize, md::line_starts(text).len() - 1);
    let mut a = me.applied.borrow_mut();
    a[line] = DIRTY;
    a.splice(line + 1..line + 1, std::iter::repeat_n(DIRTY, added));
});
let me = Rc::downgrade(self);
self.buffer.connect_delete_range(move |_, start, end| {
    let Some(me) = me.upgrade() else { return };
    let (a, b) = (start.line() as usize, end.line() as usize);
    let mut v = me.applied.borrow_mut();
    v.drain(a + 1..=b);
    v[a] = DIRTY;
});
```

Restyle once per main-loop turn, before the frame is painted:

```rust
/// Restyle before the next frame: GDK paints at HIGH_IDLE + 20.
fn schedule(self: &Rc<Self>) {
    if self.scheduled.replace(true) { return }
    let me = self.clone();
    glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
        me.scheduled.set(false);
        me.refresh();
        glib::ControlFlow::Break
    });
}
```

Load a page:

```rust
pub fn load(self: &Rc<Self>, text: &str, base: std::path::PathBuf) {
    *self.base.borrow_mut() = base;
    for (_, w) in self.embeds.borrow_mut().drain() { self.retire(w); }
    // Styled while no view shows it. This alone saved little (525 to 504 ms
    // at 200 KB); the cost was remove_all_tags(), see below.
    self.view.set_buffer(None::<&gtk::TextBuffer>);
    self.buffer.begin_irreversible_action();
    self.buffer.set_text(text);
    // Fresh lines carry no tags. remove_all_tags() is quadratic over a page
    // (479 of 498 ms at 200 KB), so it must not run for them.
    self.applied.borrow_mut().fill(0);
    self.buffer.end_irreversible_action();
    self.buffer.place_cursor(&self.buffer.start_iter());
    self.refresh();
    self.view.set_buffer(Some(&self.buffer));
}
```

The core, one restyle pass:

```rust
fn refresh(self: &Rc<Self>) {
    let t = Instant::now();
    if self.text_changed.replace(false) {
        let text = self.content();
        *self.doc.borrow_mut() = md::parse(&text);
        *self.text.borrow_mut() = text;
        self.stats.borrow_mut().parse_us.push(t.elapsed().as_micros());
    }
    let t = Instant::now();
    let doc = self.doc.borrow();
    let text = self.text.borrow();
    let n = doc.lines.len();
    debug_assert_eq!(n, self.buffer.line_count() as usize);
    let sel = {
        let a = self.byte_of(&self.buffer.iter_at_mark(&self.buffer.get_insert()));
        let b = self.byte_of(&self.buffer.iter_at_mark(&self.buffer.selection_bound()));
        a.min(b)..a.max(b)
    };
    let shown = |reveal: &Range<usize>| sel.start <= reveal.end && sel.end >= reveal.start;
    let visible = self.visible_lines();

    // (line, start, end, tag key), clipped to lines, in text order.
    let mut items: Vec<(u32, u32, u32, Key)> = Vec::with_capacity(doc.spans.len() * 2);
    let mut put = |range: &Range<usize>, key: Key| {
        let mut l = doc.line_of(range.start.min(text.len()));
        let mut at = range.start;
        while at < range.end {
            let next = doc.lines.get(l + 1).copied().unwrap_or(text.len());
            let stop = range.end.min(next);
            items.push((l as u32, (at - doc.lines[l]) as u32, (stop - doc.lines[l]) as u32, key.clone()));
            at = stop;
            l += 1;
        }
    };
    for s in &doc.spans { put(&s.range, Key::Class(s.class)); }
    for m in &doc.marks { if !shown(&m.reveal) { put(&m.range, Key::Class(m.class)); } }
    for (range, lang) in &doc.code {
        if doc.line_of(range.start) > visible.end || doc.line_of(range.end) < visible.start { continue }
        for (r, color) in crate::highlight::spans(&text[range.clone()], lang) {
            put(&(range.start + r.start..range.start + r.end), Key::Color(color));
        }
    }
    for e in &doc.embeds {
        if let EmbedKind::Image(url) = &e.kind {
            if let Some((_, h)) = self.picture_size(url) {
                put(&(e.range.start..e.range.end.max(e.range.start + 1)), Key::Below(h));
                if !shown(&e.reveal) { put(&e.range, Key::Tiny); }
            }
        }
    }
    items.sort_by_key(|i| i.0);
    let mut wanted = vec![0u64; n];
    let mut ranges = vec![0..0; n];
    let mut i = 0;
    while i < items.len() {
        let l = items[i].0;
        let from = i;
        let mut h = std::hash::DefaultHasher::new();
        while i < items.len() && items[i].0 == l { items[i].hash(&mut h); i += 1; }
        wanted[l as usize] = h.finish() & !(1 << 63);
        ranges[l as usize] = from..i;
    }
    self.stats.borrow_mut().items_us.push(t.elapsed().as_micros());

    let t = Instant::now();
    let mut touched = 0;
    let mut applied = self.applied.borrow_mut();
    for l in 0..n {
        if applied[l] == wanted[l] { continue }
        touched += 1;
        let mut a = self.buffer.iter_at_line(l as i32).unwrap();
        let mut b = a;
        if !b.forward_line() { b = self.buffer.end_iter(); }
        if applied[l] != 0 { self.buffer.remove_all_tags(&a, &b); }
        for (_, s, e, key) in &items[ranges[l].clone()] {
            a.set_line_index(*s as i32);
            let line_len = b.offset();
            let mut end = a;
            // The end of a line is the start of the next one.
            let full = doc.lines.get(l + 1).copied().unwrap_or(text.len()) - doc.lines[l];
            if *e as usize >= full { end = b } else { end.set_line_index(*e as i32) }
            debug_assert!(end.offset() <= line_len);
            self.buffer.apply_tag(&self.tag(key), &a, &end);
        }
        applied[l] = wanted[l];
    }
    {
        let mut s = self.stats.borrow_mut();
        s.tags_us.push(t.elapsed().as_micros());
        s.lines_touched.push(touched);
    }
    drop((applied, doc, text));
    self.place_soon();
}
```

Overlays exist only near the visible part:

```rust
/// Put images and task boxes over the room the tags left for them. Only
/// near the visible part: elsewhere there are no widgets at all.
fn place(self: &Rc<Self>) {
    let doc = self.doc.borrow();
    let visible = self.visible_lines();
    let mut old = std::mem::take(&mut *self.embeds.borrow_mut());
    let mut new = HashMap::new();
    for (i, e) in doc.embeds.iter().enumerate() {
        let line = doc.line_of(e.range.start);
        if !visible.contains(&line) { continue }
        let caret = self.byte_of(&self.buffer.iter_at_mark(&self.buffer.get_insert()));
        if matches!(e.kind, EmbedKind::Task(_)) && (e.reveal.start..=e.reveal.end).contains(&caret) { continue }
        let Some(it) = self.buffer.iter_at_line_index(line as i32, (e.range.start - doc.lines[line]) as i32) else { continue };
        // Not iter_location(): in GTK 4.24.1 its x is wrong after hidden text.
        let at = self.view.cursor_locations(Some(&it)).0;
        let (x, y) = match &e.kind {
            EmbedKind::Task(_) => (at.x(), at.y() + (at.height() - 20) / 2),
            EmbedKind::Image(url) => {
                let Some((_, h)) = self.picture_size(url) else { continue };
                let (ly, lh) = self.view.line_yrange(&it);
                (at.x(), ly + lh - h - 4)
            }
        };
        let key = format!("{i}:{:?}", e.kind);
        let w = match old.remove(&key) {
            Some(w) => { self.view.move_overlay(&w, x, y); w }
            None => {
                let w = self.make(e, line);
                let bin = self.idle.borrow_mut().pop();
                let bin = match bin {
                    Some(b) => { self.view.move_overlay(&b, x, y); b }
                    None => { let b = adw::Bin::new(); self.view.add_overlay(&b, x, y); b }
                };
                bin.set_child(Some(&w));
                bin.set_visible(true);
                // The text view allocates overlays without measuring them.
                bin.measure(gtk::Orientation::Horizontal, -1);
                bin.measure(gtk::Orientation::Vertical, -1);
                bin
            }
        };
        new.insert(key, w);
    }
    for (_, w) in old { self.retire(w); }
    *self.embeds.borrow_mut() = new;
}

fn retire(&self, bin: adw::Bin) {
    bin.set_visible(false);
    bin.set_child(gtk::Widget::NONE);
    self.idle.borrow_mut().push(bin);
}
```

A widget over the text must claim the press, or the text view also moves the
caret:

```rust
// Claimed on press, or the text view under it moves the caret.
let g = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
g.connect_pressed(|g, _, _, _| { g.set_state(gtk::EventSequenceState::Claimed); });
```

### GTK 4.24.1 defects and traps

| Trap | What to do |
|---|---|
| `iter_location()` returns a wrong x after invisible text on the line (it uses the raw index, not the visible one). Shown in isolation by `app/src/bin/invis.rs`; `iter_at_location()` is right | Use `cursor_locations(Some(&iter)).0` |
| `TextView::remove()` does not remove an overlay; the old widget stays on screen | Never remove. Hide the holder and reuse it, as in `retire` |
| `remove_all_tags()` is quadratic over a page: 479 of 504 ms when loading 200 KB | Skip it for lines that carry no tags |
| A tag foreground with alpha 0 is drawn opaque | Use alpha 0.004 |
| Overlays log "Allocating size ... without calling gtk_widget_measure()" on load | Harmless so far, not solved |
| GtkTextBuffer also ends lines at `\r` and U+2029 | `line_starts` in `app/src/md.rs` must agree |

I found no upstream issue for the first one in a short search; both defects
are worth reporting.

### Not done in the editor

- Input methods (preedit next to hidden text), touch and on-screen keyboards.
- Tables shown as a grid in Write mode, list bullets, the link picker.
- Task boxes are 20 px in a 16 px line and nearly touch; task lines need
  more spacing.
- The caret stops before a hidden mark, which reveals it, and then walks
  through it. This matches the spec's link scenario, but other elements should
  be compared with `caret-hidden-marks.e2e.ts`.

## 3. The preview

**pulldown-cmark**, because core already uses it and it gives byte ranges for
the editor. comrak 1.5.0 was not tried.

| 200 KB page (50 KB in brackets) | First frame | Memory |
|---|---|---|
| Native, list view | 95 to 126 ms (91 to 105) | app 165 MB |
| Native, all widgets at once | 575 to 675 ms (173 to 178) | app 199 MB |
| WebKit, basic HTML | 220 to 239 ms until loaded (190 to 311) | about 135 MB more in its own processes |

The WebKit page had no highlighting or Mermaid, so its real cost would be
higher.

**Use native widgets in a `ListView`.** They are faster, share theme, focus
and e2e driver with the rest of the app, and need no script bridge.
The costs:

- Text cannot be selected across blocks, because each block has its own
  labels. If this must work, add a "copy as Markdown" action or show the
  preview in a read-only text view with the editor's tags.
- Raw HTML in a page is shown as text. Math was not tried.
- Scrolling with very uneven block heights, and sortable tables, were not
  tested.

Parse the page once and give each block its own events. My first version
parsed each block separately and lost footnotes:

```rust
pub type Block = Rc<Vec<Event<'static>>>;

/// The events of each top-level block. The page is parsed once and as a
/// whole: a block parsed alone would lose its footnotes and references.
pub fn blocks(text: &str) -> Vec<Block> {
    let (mut depth, mut out, mut cur) = (0, Vec::new(), Vec::new());
    for e in Parser::new_ext(text, md::options()) {
        match e { Event::Start(_) => depth += 1, Event::End(_) => depth -= 1, _ => {} }
        cur.push(e.into_static());
        if depth == 0 { out.push(Rc::new(std::mem::take(&mut cur))); }
    }
    out
}

/// The page list as a virtual list: a block's widget exists while visible.
pub fn list_view(text: &str, base: PathBuf, on_link: OnLink) -> gtk::ListView {
    let mut model = gio::ListStore::new::<glib::BoxedAnyObject>();
    model.extend(blocks(text).into_iter().map(glib::BoxedAnyObject::new));
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, i| {
        let i = i.downcast_ref::<gtk::ListItem>().unwrap();
        i.set_activatable(false);
        i.set_focusable(false);
        let b = i.item().and_downcast::<glib::BoxedAnyObject>().unwrap();
        i.set_child(Some(&widget_for(&b.borrow::<Block>(), &base, on_link.clone())));
    });
    factory.connect_unbind(|_, i| i.downcast_ref::<gtk::ListItem>().unwrap().set_child(gtk::Widget::NONE));
    let v = gtk::ListView::new(Some(gtk::NoSelection::new(Some(model))), Some(factory));
    v.add_css_class("md-preview");
    v.set_widget_name("preview-list");
    v
}
```

### Mermaid and PDF

| Diagram | merman | mermaid-rs-renderer |
|---|---|---|
| flowchart | 0.8 ms, clean | 22 ms (first call), tangled edges |
| sequence, class, state, gantt, ER, pie, mindmap | 0.2 to 0.6 ms | 0.1 to 0.9 ms |
| broken source | names what was expected | misleading message |

**Use merman** (MIT or Apache-2.0; its README says the default features avoid
the EPL-2.0 layout engine). Drawing the SVG as a texture adds 1 to 10 ms. I
checked the flowcharts by eye, the other types only for errors. Fonts and dark
theme still need to be set.

poppler rendered one simple PDF page in 17 to 20 ms. Text selection, links and
long documents were not tried.

```rust
pub fn mermaid_svg(src: &str) -> Result<String, String> {
    merman::Renderer::new().render_svg(src).map(|o| o.svg().to_string()).map_err(|e| e.to_string())
}

/// SVG at `scale` through gdk-pixbuf's librsvg loader.
pub fn svg_texture(svg: &str, scale: f64) -> Result<gdk::Texture, String> {
    let stream = |s: &str| gio::MemoryInputStream::from_bytes(&glib::Bytes::from(s.as_bytes()));
    let natural = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream(svg), gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    let w = (natural.width() as f64 * scale) as i32;
    let p = gtk::gdk_pixbuf::Pixbuf::from_stream_at_scale(&stream(svg), w, -1, true, gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    Ok(texture_of(&p))
}
fn texture_of(p: &gtk::gdk_pixbuf::Pixbuf) -> gdk::Texture {
    let f = if p.has_alpha() { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    gdk::MemoryTexture::new(p.width(), p.height(), f, &p.read_pixel_bytes(), p.rowstride() as usize).upcast()
}

/// PDF pages, drawn by poppler on cairo surfaces when a page is snapshot.
pub fn pdf_page(path: &Path, index: i32, scale: f64) -> Result<gdk::Texture, String> {
    let uri = gio::File::for_path(path).uri();
    let doc = poppler::Document::from_file(&uri, None).map_err(|e| e.to_string())?;
    let page = doc.page(index).ok_or("no such page")?;
    let (w, h) = page.size();
    let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
    let mut surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, pw, ph).map_err(|e| e.to_string())?;
    {
        let cr = gtk::cairo::Context::new(&surface).map_err(|e| e.to_string())?;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().map_err(|e| e.to_string())?;
        cr.scale(scale, scale);
        page.render(&cr);
    }
    let stride = surface.stride() as usize;
    let data = surface.data().map_err(|e| e.to_string())?;
    Ok(gdk::MemoryTexture::new(pw, ph, gdk::MemoryFormat::B8g8r8a8Premultiplied, &glib::Bytes::from(&data[..]), stride).upcast())
}
```

## 4. E2e

| | AT-SPI | Driver socket |
|---|---|---|
| Works under Xvfb on a private bus | yes | yes |
| Finds widgets by | role and visible name | stable widget name |
| Position of the Save button | (987, -5), wrong by about 17 px | (1004, 11), right |
| Editor text | without hidden marks | the full Markdown |
| Canvas, timings, inner state | no | yes, through probes |
| Read the whole tree | 46 to 85 ms for about 100 objects | one request |

**Use the driver to look and XTEST to act.** Buttons are pressed by a real
pointer and text is typed by real keys, so a covered or off-screen button
fails the test. `DoAction` over AT-SPI skips that check.

Each test starts its own Xvfb (`-displayfd`, so numbers cannot clash),
`dbus-daemon`, XDG directories and socket; no port is used. All of it is
stopped when the test ends.

The test asked for in the brief: start, click, type, read, resize, screenshot.

```rust
#[test]
fn start_click_type_read_resize_screenshot() {
    let (a, file) = open(PAGE);
    // Pages of the vault, read by cerbo-core.
    a.wait("the page list", || a.tree().iter().any(|n| n.0["name"].as_str().unwrap_or("").starts_with("page-0") || n.text().contains("ask")).then_some(()));
    assert_eq!(save(&a, &file), PAGE, "saving without edits keeps the bytes");
    let end = PAGE.chars().count();
    goto(&a, end);
    a.type_text("Typed (137) & Привет, 世界!\nsecond");
    let want = format!("{PAGE}Typed (137) & Привет, 世界!\nsecond");
    assert_eq!(a.get("editor").text(), want);
    assert_eq!(save(&a, &file), want);
    a.screenshot("desktop.png");
    a.resize(PHONE);
    a.wait("the narrow layout", || a.find("page-list").is_none().then_some(()));
    let s = a.get("save").bounds();
    assert!(s[0] >= 0.0 && s[0] + s[2] <= PHONE.0 as f64 && s[1] + s[3] <= PHONE.1 as f64, "save is off screen: {s:?}");
    a.screenshot("phone.png");
    // The sidebar comes as an overlay there.
    a.click("sidebar-toggle");
    a.get("page-list");
    a.resize(DESKTOP);
}
```

The driver:

```rust
pub fn start_from_env() {
    let Ok(path) = std::env::var("CERBO_TEST_DRIVER") else { return };
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind the test driver socket");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut out = stream.try_clone().unwrap();
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { return };
                    let (tx, rx) = std::sync::mpsc::channel();
                    let req: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                    glib::MainContext::default().invoke(move || answer(req, tx));
                    let Ok(reply) = rx.recv() else { return };
                    if writeln!(out, "{reply}").is_err() {
                        return;
                    }
                }
            });
        }
    });
}

/// Where the widget's native surface lies in its toplevel's coordinates:
/// popovers are X windows of their own.
fn surface_origin(native: &gtk::Native) -> (f64, f64) {
    let (tx, ty) = native.surface_transform();
    match native.surface().and_downcast::<gdk::Popup>() {
        Some(popup) => {
            let (mut x, mut y) = (popup.position_x() as f64, popup.position_y() as f64);
            let mut parent = popup.parent();
            while let Some(p) = parent.clone().and_downcast::<gdk::Popup>() {
                x += p.position_x() as f64;
                y += p.position_y() as f64;
                parent = p.parent();
            }
            (x + tx, y + ty)
        }
        None => (tx, ty),
    }
}
```

Wait for an idle loop and a painted frame, not for a fixed time:

```rust
// Answers after the main loop went idle *and* a frame was painted.
"settle" => {
    glib::idle_add_local_full(glib::Priority::LOW, move || {
        let top = gtk::Window::list_toplevels().into_iter().find(|w| w.is_mapped());
        let send = send.clone();
        match top.and_then(|w| w.frame_clock()) {
            Some(clock) => {
                let id = std::rc::Rc::new(RefCell::new(None));
                let id2 = id.clone();
                let h = clock.connect_after_paint(move |c| {
                    if let Some(h) = id2.take() {
                        c.disconnect(h);
                    }
                    send(json!(true));
                });
                *id.borrow_mut() = Some(h);
                clock.request_phase(gdk::FrameClockPhase::PAINT);
            }
            None => send(json!(false)),
        }
        glib::ControlFlow::Break
    });
}
```

The app's environment in a test:

```rust
Command::new(bin()).args(args).envs(env)
    .env_remove("WAYLAND_DISPLAY")
    .env("DISPLAY", &display).env("GDK_BACKEND", "x11")
    .env("GSK_RENDERER", std::env::var("GSK_RENDERER").unwrap_or("cairo".into()))
    .env("DBUS_SESSION_BUS_ADDRESS", &bus)
    // No dconf, no portals: the same settings on every machine.
    .env("GSETTINGS_BACKEND", "memory").env("GDK_DEBUG", "no-portals")
    // at-spi would start dbus-broker, which needs a systemd user bus.
    .env("ATSPI_DBUS_IMPLEMENTATION", "dbus-daemon")
    .env("GTK_A11Y", if A11Y.get() { "atspi" } else { "none" })
    .env("CERBO_TEST_DRIVER", &sock_path)
    .stdout(log.try_clone().unwrap()).stderr(log),
```

Typing any character, also one the keyboard map lacks:

```rust
/// Keycode and shift level of a keysym; an unmapped one (Cyrillic, CJK)
/// takes over a spare keycode, as xdotool does.
fn keycode(&self, sym: u32) -> (u8, bool) {
    let s = self.x.setup();
    let (min, max) = (s.min_keycode, s.max_keycode);
    let map = self.x.get_keyboard_mapping(min, max - min + 1).unwrap().reply().unwrap();
    let per = map.keysyms_per_keycode as usize;
    for (i, syms) in map.keysyms.chunks(per).enumerate() {
        if syms[0] == sym { return (min + i as u8, false); }
        if syms.get(1) == Some(&sym) { return (min + i as u8, true); }
    }
    let spare = map.keysyms.chunks(per).rposition(|c| c.iter().all(|k| *k == 0)).expect("a spare keycode");
    let code = min + spare as u8;
    self.x.change_keyboard_mapping(1, code, 2, &[sym, sym]).unwrap();
    self.x.sync_now();
    // GTK reads the new map when it handles MappingNotify.
    self.settle();
    std::thread::sleep(Duration::from_millis(30));
    (code, false)
}

fn tap(&self, sym: u32, mods: &[u32]) {
    let (code, shift) = self.keycode(sym);
    let mut held: Vec<u8> = mods.iter().map(|m| self.keycode(*m).0).collect();
    if shift { held.push(self.keycode(0xffe1).0); }
    for m in &held { self.fake(KEY_PRESS_EVENT, *m, 0, 0); }
    self.fake(KEY_PRESS_EVENT, code, 0, 0);
    self.fake(KEY_RELEASE_EVENT, code, 0, 0);
    for m in held.iter().rev() { self.fake(KEY_RELEASE_EVENT, *m, 0, 0); }
}
```

Things to know:

- Xvfb has no window manager. The harness gives the window the focus and
  resizes it as a window manager would.
- Popovers are X windows of their own; `surface_origin` handles that, but no
  test opens a popover yet.
- at-spi starts dbus-broker by default, which needs the user's systemd. Set
  `ATSPI_DBUS_IMPLEMENTATION=dbus-daemon`. Other tests use `GTK_A11Y=none`.
- The driver starts only when `CERBO_TEST_DRIVER` is set. For release, put it
  behind a cargo feature as well, so shipped binaries do not contain it.
- All tests run on X11. Wayland was not tested, and GTK has deprecated its X11
  backend, so a GTK 5 move would need another way to send input.
- File dialogs, clipboard and drag and drop between apps were not tried.

Scenarios move from the 93 TypeScript files by hand: the helpers keep the same
ideas (`PHONE`, `DESKTOP`, on-screen checks), but selectors become widget
names. The fixture writers in `e2e/fixtures` have to be ported to Rust or
called through bun.

## 5. Canvas and grid

**Canvas:** a `gtk::Widget` subclass. Nodes are real child widgets placed by
one transform each; edges are gsk paths drawn below them. Tested: drag,
connect by a port, pan, and zoom around the pointer. With 506 nodes a pan step
takes 17 ms including the frame. Nodes outside the view are still allocated
and drawn; skip them if canvases get larger.

```rust
    impl WidgetImpl for Canvas {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // Children must be measured before they are allocated.
            for n in &*self.nodes.borrow() { n.widget.measure(o, -1); }
            (0, 0, -1, -1)
        }
        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let (z, (px, py)) = (self.zoom.get() as f32, self.pan.get());
            for n in &*self.nodes.borrow() {
                let t = gsk::Transform::new()
                    .translate(&graphene::Point::new(px as f32, py as f32))
                    .scale(z, z)
                    .translate(&graphene::Point::new(n.x as f32, n.y as f32));
                n.widget.allocate(n.w, n.h, -1, Some(t));
            }
        }
        fn snapshot(&self, s: &gtk::Snapshot) {
            let w = self.obj();
            s.push_clip(&graphene::Rect::new(0.0, 0.0, w.width() as f32, w.height() as f32));
            let color = w.color();
            let nodes = self.nodes.borrow();
            let out = |id: u32| nodes.iter().find(|n| n.id == id).map(|n| w.to_view(n.x + n.w as f64, n.y + n.h as f64 / 2.0));
            let inp = |id: u32| nodes.iter().find(|n| n.id == id).map(|n| w.to_view(n.x, n.y + n.h as f64 / 2.0));
            let mut lines: Vec<_> = self.edges.borrow().iter().filter_map(|(a, b)| Some((out(*a)?, inp(*b)?))).collect();
            if let Some((a, x, y)) = self.linking.get() { if let Some(p) = out(a) { lines.push((p, (x, y))); } }
            let stroke = gsk::Stroke::new((2.0 * self.zoom.get()) as f32);
            for ((x1, y1), (x2, y2)) in lines {
                let b = gsk::PathBuilder::new();
                let dx = ((x2 - x1).abs() / 2.0).max(30.0);
                b.move_to(x1 as f32, y1 as f32);
                b.cubic_to((x1 + dx) as f32, y1 as f32, (x2 - dx) as f32, y2 as f32, x2 as f32, y2 as f32);
                s.append_stroke(&b.to_path(), &stroke, &color);
            }
            for n in &*nodes { w.snapshot_child(&n.widget, s); }
            s.pop();
        }
    }

scroll.connect_scroll(move |s, dx, dy| {
    let Some(c) = me.upgrade() else { return glib::Propagation::Proceed };
    let i = c.imp();
    let (px, py) = i.pan.get();
    if s.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
        // Keep the point under the pointer where it is.
        let (x, y) = i.pointer.get();
        let (wx, wy) = c.to_world(x, y);
        let z = (i.zoom.get() * 1.1f64.powf(-dy)).clamp(0.1, 4.0);
        i.zoom.set(z);
        i.pan.set((x - wx * z, y - wy * z));
    } else {
        i.pan.set((px - dx * 40.0, py - dy * 40.0));
    }
    c.queue_allocate();
    glib::Propagation::Stop
});
```

**Grid:** `ColumnView` over 10 000 rows and 10 columns builds in 33 to 64 ms
(debug build) and keeps about 2 050 cells alive. Use a light `Inscription` per
cell and an entry only while editing:

| Cell widget | 500 wheel steps (100 frames), debug build |
|---|---|
| `EditableLabel` | 9.9 s |
| `Inscription` | 1.7 s, the 60 Hz limit |

Editing by double click and Enter is tested. Escape, focus loss and sorting
are written but not tested.

```rust
fn cell_of(o: &glib::Object) -> gtk::ColumnViewCell { o.clone().downcast().unwrap() }
fn show(cell: &gtk::ColumnViewCell, c: usize) {
    let i = gtk::Inscription::builder().xalign(0.0).nat_chars(8).hexpand(true).build();
    if let Some(row) = cell.item().and_downcast::<Row>() { i.set_text(Some(&row.imp().cells.borrow()[c])); }
    i.set_widget_name(&format!("cell-{}-{c}", cell.position()));
    let click = gtk::GestureClick::new();
    let weak = cell.downgrade();
    click.connect_pressed(move |_, n, _, _| if n == 2 { if let Some(cell) = weak.upgrade() { edit(&cell, c); } });
    i.add_controller(click);
    cell.set_child(Some(&i));
}
fn edit(cell: &gtk::ColumnViewCell, c: usize) {
    let Some(row) = cell.item().and_downcast::<Row>() else { return };
    let e = gtk::Entry::builder().text(row.imp().cells.borrow()[c].as_str()).has_frame(false).name("cell-editor").build();
    cell.set_child(Some(&e));
    e.grab_focus();
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let finish = { let (weak, e) = (cell.downgrade(), e.downgrade()); move |keep: bool| {
        if done.replace(true) { return }
        let (Some(cell), Some(e)) = (weak.upgrade(), e.upgrade()) else { return };
        if keep { row.imp().cells.borrow_mut()[c] = e.text().into(); }
        // Not from inside the entry's own signal.
        glib::idle_add_local_once(move || show(&cell, c));
    }};
    let f = finish.clone();
    e.connect_activate(move |_| f(true));
    let keys = gtk::EventControllerKey::new();
    let f = finish.clone();
    keys.connect_key_pressed(move |_, k, _, _| if k == gtk::gdk::Key::Escape { f(false); glib::Propagation::Stop } else { glib::Propagation::Proceed });
    e.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(move |_| finish(true));
    e.add_controller(focus);
}

/// The light way: a GtkInscription per cell, an entry only while editing.
fn light_factory(c: usize) -> gtk::SignalListItemFactory {
    let f = gtk::SignalListItemFactory::new();
    f.connect_setup(move |_, o| show(&cell_of(o), c));
    f.connect_bind(move |_, o| {
        let cell = cell_of(o);
        match cell.child().and_downcast::<gtk::Inscription>() {
            Some(i) => {
                i.set_text(Some(&cell.item().and_downcast::<Row>().unwrap().imp().cells.borrow()[c]));
                i.set_widget_name(&format!("cell-{}-{c}", cell.position()));
            }
            None => show(&cell, c),
        }
    });
    f
}
```

## 6. Crate layout (proposal)

```
desktop/
  services/    cerbo-services     no GTK, no Tauri: today's src-tauri logic
  base/        cerbo-ui           shared widgets, messages, bus, icons, CSS
  markdown/    cerbo-ui-markdown  md.rs, highlighting, preview blocks, Mermaid
  shell/       cerbo-ui-shell     window, toolbar, shortcuts, palette, settings
  tree/        cerbo-ui-tree      sidebar, views, creation, trash, temporary
  editor/      cerbo-ui-editor    Write mode, pickers, autosave
  preview/     cerbo-ui-preview   Read mode, outline, image, PDF, zoom
  viewers/     cerbo-ui-viewers   canvas, database, ontology
  knowledge/   cerbo-ui-knowledge search, similar, backlinks, SPARQL
  vaults/      cerbo-ui-vaults    vault dialogs, git, history, conflicts
  agent/       cerbo-ui-agent     agent panel, approvals
  app/         cerbo-gtk          the binary: puts the areas together
  driver/      cerbo-test-driver  behind the feature `test-driver`
  e2e/         cerbo-gtk-e2e      harness and tests, one file per area
```

These eight areas are the ones in `inventory/`. `markdown` is separate because
the editor, preview and agent feed all need it.

Rules that keep engineers out of each other's way:

1. Dependencies go downwards: app, then areas, then markdown, base, services.
   **Areas never depend on each other**, so a broken area cannot stop another
   from building.
2. Each area has an example binary that opens it alone. Engineers build with
   `cargo build -p cerbo-ui-<area> --examples`, not the whole workspace.
3. One person owns `base`, `services` and every `Cargo.toml`. All dependencies
   and empty crates go in first, because of the lockfile trap.
4. Each engineer sets their own `CARGO_TARGET_DIR`; cargo locks a shared one
   and they would wait for each other. Budget about 4 GB and one cold build
   each.
5. Keep features in `[workspace.dependencies]`. In the spike, switching
   between a workspace build and a `-p` build cost 37 s once; I believe that
   is feature unification but did not confirm it.

### Interfaces

This code is a design and was not compiled.

```rust
// cerbo-services: what happened, for whoever wants to know.
pub enum AppEvent {
    VaultOpened { vault_id: String },
    ObjectsChanged { vault_id: String },           // vault-objects-changed
    PageFileChanged { vault_id: String, uuid: String },
    IndexReady,
    EmbeddingProgress(SemanticProgress),
    ImportProgress(ImportProgress),
    GuideWarnings(Vec<String>),
    Daemon(ConnectionStatus),
    Agent(rpc::Event),
    Git(rpc::Event),
    LinkArrived(String),
}
pub type EventSink = Arc<dyn Fn(AppEvent) + Send + Sync>;

/// Replaces AppHandle and tauri::State. Methods block; never call them on
/// the GTK thread.
pub struct Services { /* contexts, active vault, IndexGate, watcher, DaemonLink, sink */ }
impl Services {
    pub fn start(sink: EventSink) -> Result<Arc<Self>, String>;
    pub fn page_read(&self, uuid: &str) -> Result<String, String>;
    pub fn page_write(&self, uuid: &str, text: String) -> Result<String, String>;
    // one method per command of today's invoke_handler
}

// cerbo-ui: what an area asks of the rest of the app.
pub enum AppMsg {
    Open(ObjectRef), OpenSearch(String), ShowPanel(Panel),
    Toast(String), Confirm(Confirmation), Quit,
}
#[derive(Clone)]
pub struct AreaCx {
    pub services: Arc<Services>,
    pub app: relm4::Sender<AppMsg>,
    pub events: EventBus,       // GTK thread; fans AppEvent out to the areas
}

// each area crate
pub fn launch(cx: AreaCx) -> Area;          // root widget, Sender for its Input
```

Message flow:

1. A widget sends its component's `Input`.
2. `update` starts blocking work with `sender.spawn_oneshot_command(move || ...)`;
   the result returns as `CommandOutput`. The spike does this for the page list
   and for saving.
3. A wish that concerns another area goes to the shell as `AppMsg`.
4. News from the watcher or daemon threads goes through `EventSink` to the
   GTK thread, and from there to subscribed areas.

Saves must keep their order: one queue per page, as `write-queue.ts` does
today. Separate one-shot commands do not promise it.

### From src-tauri to services

| Tauri today | In cerbo-services |
|---|---|
| `#[tauri::command] fn f(app, ...)` | `Services::f(&self, ...)` |
| `app.state::<T>()`, `State<T>` | field of `Services` |
| `app.emit(NAME, payload)` | `sink(AppEvent::...)` |
| `off_main`, `spawn_blocking` | gone: the caller picks the thread |
| opener, dialog plugins | `gtk::UriLauncher`, `gtk::FileDialog` in the UI |
| notification plugin | `gio::Notification`; `notify-rust` where a shown one is updated |
| `asset_protocol_scope`, `navigation.rs`, `ipc::Response` | gone: no webview |
| GTK 3 clipboard | `gdk::Clipboard` in the UI |
| `window.rs` | shell; the saved size stays in core's `ui_settings` |

`agent.rs` is nearly ready: `DaemonLink` already takes a `Sink` closure, and
only `for_app` knows Tauri. In `index.rs` the three worker threads take
`AppHandle` only to emit and to reach `IndexGate`; pass the sink and an
`Arc<IndexGate>`.

**Move** the logic and leave thin `#[tauri::command]` wrappers in src-tauri for
Android, so there is one copy. Its unit tests move along. If src-tauri must
not change now, copy first and accept that the copies can drift.

## Not tried

- The Nix package: `wrapGAppsHook4`, the driver feature in a test build, and
  the `nix flake check` entries.
- A real GPU, Wayland, fractional scaling, a real phone.
- cerboid, agents, git and embeddings from the new app.
- libadwaita features newer than 1.8 and GTK features newer than 4.22.
- The area crates and the interfaces in section 6.

## Run it

```bash
devenv shell -- bash -c "cd tmp/relm4-spike && cargo build && cargo test -p spike-e2e"
# measurements, on the release build
devenv shell -- bash -c 'cd tmp/relm4-spike && cargo build --release -p spike-app --bin spike-app &&
  CERBO_GTK_BIN=$PWD/target/release/spike-app cargo test -p spike-e2e --test app -- --ignored --nocapture --test-threads 1'
```

Screenshots are written to `tmp/relm4-spike/shots/`.
