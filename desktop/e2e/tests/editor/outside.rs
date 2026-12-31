//! What the tests do as another program: drag things over the text (XDND 5),
//! and press a dead key.

use cerbo_gtk_e2e::App;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

const PATIENCE: Duration = Duration::from_secs(10);

/// A drag that another program began.
pub struct Drag {
    x: RustConnection,
    source: Window,
    target: Window,
    offers: Vec<(Atom, Vec<u8>)>,
}

impl Drag {
    pub fn new(app: &App, offers: &[(&str, &[u8])]) -> Self {
        let (x, screen) = x11rb::connect(Some(&app.display)).unwrap();
        let (source, screen) = (x.generate_id().unwrap(), &x.setup().roots[screen]);
        let (depth, class) = (x11rb::COPY_DEPTH_FROM_PARENT, WindowClass::INPUT_OUTPUT);
        let looks = CreateWindowAux::new();
        x.create_window(depth, source, screen.root, -9, -9, 1, 1, 0, class, x11rb::COPY_FROM_PARENT, &looks).unwrap();
        let target = app.window().expect("a window");
        let mut me = Self { x, source, target, offers: Vec::new() };
        me.offers = offers.iter().map(|(mime, data)| (me.atom(mime), data.to_vec())).collect();
        let types: Vec<Atom> = me.offers.iter().map(|o| o.0).collect();
        let list = me.atom("XdndTypeList");
        me.x.change_property32(PropMode::REPLACE, source, list, AtomEnum::ATOM, &types).unwrap();
        me.x.set_selection_owner(source, me.atom("XdndSelection"), CURRENT_TIME).unwrap();
        let kind = |n: usize| types.get(n).copied().unwrap_or(NONE);
        me.send("XdndEnter", [5 << 24 | u32::from(types.len() > 3), kind(0), kind(1), kind(2)]);
        me
    }

    /// Move there and wait until the program would take it.
    pub fn over(&self, (x, y): (f64, f64)) {
        let place = (x as u32) << 16 | y as u32;
        let copy = self.atom("XdndActionCopy");
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.send("XdndPosition", [0, place, CURRENT_TIME, copy]);
            if self.answer("XdndStatus")[1] & 1 == 1 {
                return;
            }
            assert!(Instant::now() < deadline, "nothing takes the drag");
        }
    }

    pub fn leave(self) {
        self.send("XdndLeave", [0; 4]);
    }

    /// Let go there, and give the program what it asks for.
    pub fn drop_at(self, place: (f64, f64)) {
        self.over(place);
        self.send("XdndDrop", [0, CURRENT_TIME, 0, 0]);
        self.answer("XdndFinished");
    }

    fn atom(&self, name: &str) -> Atom {
        self.x.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
    }

    fn send(&self, name: &str, [a, b, c, d]: [u32; 4]) {
        let message = ClientMessageEvent::new(32, self.target, self.atom(name), [self.source, a, b, c, d]);
        self.x.send_event(false, self.target, EventMask::NO_EVENT, message).unwrap();
        self.x.flush().unwrap();
    }

    /// Hand out the data until this message comes.
    fn answer(&self, name: &str) -> [u32; 5] {
        let (name_atom, deadline) = (self.atom(name), Instant::now() + PATIENCE);
        loop {
            match self.x.poll_for_event().unwrap() {
                Some(Event::ClientMessage(e)) if e.type_ == name_atom => return e.data.as_data32(),
                Some(Event::SelectionRequest(r)) => self.give(&r),
                Some(_) => {}
                None => {
                    assert!(Instant::now() < deadline, "no {name}");
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    fn give(&self, r: &SelectionRequestEvent) {
        let data = self.offers.iter().find(|o| o.0 == r.target).map(|o| &o.1);
        if let Some(data) = data {
            self.x.change_property8(PropMode::REPLACE, r.requestor, r.property, r.target, data).unwrap();
        }
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: r.time,
            requestor: r.requestor,
            selection: r.selection,
            target: r.target,
            property: if data.is_some() { r.property } else { NONE },
        };
        self.x.send_event(false, r.requestor, EventMask::NO_EVENT, answer).unwrap();
        self.x.flush().unwrap();
    }
}

/// Press the dead key of the acute accent: the text field shows it unfinished
/// until the next letter comes.
pub fn dead_acute(app: &App) {
    const DEAD_ACUTE: u32 = 0xfe51;
    app.relabel_key('`', '´');
    let (x, _) = x11rb::connect(Some(&app.display)).unwrap();
    let (min, max) = (x.setup().min_keycode, x.setup().max_keycode);
    let map = x.get_keyboard_mapping(min, max - min + 1).unwrap().reply().unwrap();
    let per_key = usize::from(map.keysyms_per_keycode);
    let key = map.keysyms.chunks(per_key).position(|k| k[0] == xkeysym::Keysym::from_char('´').raw()).unwrap();
    x.change_keyboard_mapping(1, min + key as u8, 2, &[DEAD_ACUTE, DEAD_ACUTE]).unwrap();
    x.get_input_focus().unwrap().reply().unwrap();
    app.settle();
    for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
        x.xtest_fake_input(kind, min + key as u8, 0, NONE, 0, 0, 0).unwrap();
    }
    x.flush().unwrap();
    app.settle();
}
