//! Test-only driver inside the app: a unix socket that answers one JSON line
//! per JSON line. It only *reports* (widget tree, text, bounds, probes); the
//! input of a test is real X11 input (XTEST) from outside, see `desktop/e2e`.
//!
//! It listens only when `CERBO_TEST_DRIVER` names a socket path, and
//! `cerbo-gtk` contains it only with the feature `test-driver`.

pub mod standalone;

use adw::prelude::*;
use cerbo_ui::AreaCx;
use gtk::{gdk, glib};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

type Probe = Box<dyn Fn(&Value) -> Value>;
thread_local! {
    static PROBES: RefCell<HashMap<String, Probe>> = RefCell::new(HashMap::new());
}

/// Let a widget answer questions the tree cannot (a canvas's nodes, timings).
/// Names are `<area>.<what>`. An area has the driver only as a dev-dependency:
/// it registers its probes in its example, or `cerbo-gtk` does it in
/// `src/probes.rs`.
pub fn register_probe(name: &str, f: impl Fn(&Value) -> Value + 'static) {
    PROBES.with(|p| p.borrow_mut().insert(name.into(), Box::new(f)));
}

/// The probes and answers every test uses:
///
/// - `state`: [`cerbo_ui::AppState::summary`]
/// - `dialog`: the name of the dialog in front
/// - `text.place` with `widget` and `text`: where the first such text of the
///   text view in that widget is in the window, `[x, y, width, height]`, or null
///   while it is not in view
/// - `scroll.place` with `widget`: `value`, `page` and `upper` of the vertical
///   scrolling of the first scroller in that widget; of a text view, the one
///   around it
/// - `icons.missing`: names of `cerbo_ui::icons` the icon theme does not have
/// - each file or folder pick takes the next line of the file
///   `CERBO_TEST_PICK` instead of opening a dialog; no line is Cancel
pub fn watch(cx: &AreaCx) {
    let c = cx.clone();
    register_probe("state", move |_| c.state.read().summary());
    let c = cx.clone();
    register_probe("dialog", move |_| json!(c.dialogs.front()));
    register_probe("text.place", |args| text_place(args).map_or(Value::Null, |place| json!(place)));
    register_probe("scroll.place", |args| {
        let place = shown_in::<gtk::Widget>(args).and_then(|w| match w.downcast::<gtk::TextView>() {
            Ok(text) => text.ancestor(gtk::ScrolledWindow::static_type())?.downcast().ok(),
            Err(_) => shown_in::<gtk::ScrolledWindow>(args),
        });
        let place = place.map(|w| w.vadjustment());
        place.map_or(Value::Null, |v| json!({ "value": v.value(), "page": v.page_size(), "upper": v.upper() }))
    });
    register_probe("icons.missing", |_| {
        let theme = gtk::IconTheme::for_display(&gdk::Display::default().expect("a display"));
        json!(cerbo_ui::icons::ALL.iter().filter(|i| !theme.has_icon(i)).collect::<Vec<_>>())
    });
    if let Some(file) = std::env::var_os("CERBO_TEST_PICK").map(std::path::PathBuf::from) {
        cerbo_ui::pick::answer_with(move |_| {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
            std::fs::write(&file, rest).expect("write the pick file");
            // One line may hold several files, separated by tabs.
            first.split('\t').filter(|p| !p.is_empty()).map(Into::into).collect()
        });
    }
}

/// The first shown `T` in the shown widget that `args.widget` names.
fn shown_in<T: IsA<gtk::Widget>>(args: &Value) -> Option<T> {
    fn find<T: IsA<gtk::Widget>>(w: &gtk::Widget, name: &str, inside: bool) -> Option<T> {
        if !w.is_mapped() {
            return None;
        }
        let inside = inside || w.widget_name() == name;
        if inside && let Some(it) = w.downcast_ref::<T>() {
            return Some(it.clone());
        }
        std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| find(&c, name, inside))
    }
    let name = args["widget"].as_str()?;
    gtk::Window::list_toplevels().iter().find_map(|top| find(top, name, false))
}

fn text_place(args: &Value) -> Option<[f64; 4]> {
    let view: gtk::TextView = shown_in(args)?;
    let start = view.buffer().start_iter();
    let (from, to) = start.forward_search(args["text"].as_str()?, gtk::TextSearchFlags::TEXT_ONLY, None)?;
    let (a, b) = (view.iter_location(&from), view.iter_location(&to));
    let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, a.x(), a.y());
    let width = if b.y() == a.y() { b.x() - a.x() } else { 1 };
    let (mid, seen) = (y + a.height() / 2, (0..view.height()));
    if !seen.contains(&mid) {
        return None;
    }
    let native = view.native()?;
    let origin = surface_origin(&native);
    let at = view.compute_point(&native, &gtk::graphene::Point::new(x as f32, y as f32))?;
    Some([at.x() as f64 + origin.0, at.y() as f64 + origin.1, width as f64, a.height() as f64])
}

/// Call it first in `main`: the socket is there before GTK starts.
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

fn answer(req: Value, tx: std::sync::mpsc::Sender<String>) {
    let send = move |v: Value| drop(tx.send(v.to_string()));
    match req["cmd"].as_str().unwrap_or("") {
        "tree" => {
            let mut all = Vec::new();
            for top in gtk::Window::list_toplevels() {
                if top.is_visible() {
                    walk(&top, "", &mut all);
                }
            }
            send(Value::Array(all))
        }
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
        "probe" => {
            let name = req["name"].as_str().unwrap_or("");
            send(PROBES.with(|p| match p.borrow().get(name) {
                Some(f) => f(&req["args"]),
                None => json!({ "error": format!("no probe {name}") }),
            }))
        }
        other => send(json!({ "error": format!("unknown command {other}") })),
    }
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

fn walk(w: &gtk::Widget, parent: &str, out: &mut Vec<Value>) {
    let type_name = w.type_().name().to_string();
    let name = Some(w.widget_name().to_string()).filter(|n| *n != type_name);
    let id = match &name {
        Some(n) => format!("{parent}/{n}"),
        None => format!("{parent}/{type_name}"),
    };
    let bounds = w.native().and_then(|n| {
        let b = w.compute_bounds(&n)?;
        let (x, y) = surface_origin(&n);
        Some(json!([b.x() as f64 + x, b.y() as f64 + y, b.width(), b.height()]))
    });
    out.push(json!({
        "path": id, "name": name, "type": type_name,
        "role": format!("{:?}", w.accessible_role()),
        "text": text_of(w), "visible": w.is_mapped() && w.is_child_visible(),
        "sensitive": w.is_sensitive(), "focus": w.has_focus(),
        "classes": w.css_classes().iter().map(|c| c.to_string()).collect::<Vec<_>>(),
        "bounds": bounds,
        "active": active_of(w),
        "selected": w.state_flags().contains(gtk::StateFlags::SELECTED),
        "tooltip": w.tooltip_text().map(|t| t.to_string()),
    }));
    let mut child = w.first_child();
    while let Some(c) = child {
        walk(&c, &id, out);
        child = c.next_sibling();
    }
}

fn active_of(w: &gtk::Widget) -> Option<bool> {
    w.downcast_ref::<gtk::CheckButton>()
        .map(|c| c.is_active())
        .or_else(|| w.downcast_ref::<gtk::ToggleButton>().map(|c| c.is_active()))
        .or_else(|| w.downcast_ref::<gtk::Switch>().map(|c| c.is_active()))
}

fn text_of(w: &gtk::Widget) -> Option<String> {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        return Some(l.text().into());
    }
    if let Some(l) = w.downcast_ref::<gtk::Inscription>() {
        return l.text().map(Into::into);
    }
    if let Some(e) = w.dynamic_cast_ref::<gtk::Editable>() {
        return Some(e.text().into());
    }
    if let Some(t) = w.downcast_ref::<gtk::TextView>() {
        let b = t.buffer();
        return Some(b.text(&b.start_iter(), &b.end_iter(), true).into());
    }
    if let Some(p) = w.downcast_ref::<adw::StatusPage>() {
        return Some(p.title().into());
    }
    if let Some(b) = w.downcast_ref::<adw::Banner>() {
        return Some(b.title().into());
    }
    if let Some(r) = w.dynamic_cast_ref::<adw::PreferencesRow>() {
        return Some(r.title().into());
    }
    if let Some(d) = w.downcast_ref::<adw::AlertDialog>() {
        return d.heading().map(Into::into);
    }
    if let Some(t) = w.downcast_ref::<adw::WindowTitle>() {
        return Some(t.title().into());
    }
    if let Some(b) = w.downcast_ref::<gtk::Button>() {
        return b.label().map(Into::into).or_else(|| w.tooltip_text().map(Into::into));
    }
    // Not a `GtkButton`: it has one inside.
    if let Some(b) = w.downcast_ref::<gtk::MenuButton>() {
        return b.label().map(Into::into).or_else(|| w.tooltip_text().map(Into::into));
    }
    None
}
