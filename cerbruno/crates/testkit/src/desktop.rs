//! The part of a desktop that shows notifications.

use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use zbus::OwnedVariant;

use crate::TestHome;
use crate::programs::{self, Helper};

const PATH: &str = "/org/freedesktop/Notifications";
const NAME: &str = "org.freedesktop.Notifications";
const STARTS_WITHIN: Duration = Duration::from_secs(10);

/// A notification as the app sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: u32,
    pub title: String,
    pub text: String,
    /// The ids of its buttons; `default` is a click on the notification.
    pub actions: Vec<String>,
}

type Shown = Arc<Mutex<Vec<Notification>>>;

/// A session bus of the test's own with a notification service on it.
pub struct Desktop {
    shown: Shown,
    connection: zbus::Connection,
    _bus: Helper,
}

struct Service {
    shown: Shown,
    last: u32,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Service {
    #[expect(clippy::too_many_arguments)] // The interface is as it is.
    fn notify(
        &mut self,
        _app: String,
        replaces: u32,
        _icon: String,
        title: String,
        text: String,
        actions: Vec<String>,
        _hints: HashMap<String, OwnedVariant>,
        _timeout: i32,
    ) -> u32 {
        let id = if replaces > 0 {
            replaces
        } else {
            self.last += 1;
            self.last
        };
        // The list has an id and a label in turn.
        let actions = actions.into_iter().step_by(2).collect();
        let new = Notification {
            id,
            title,
            text,
            actions,
        };
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(new);
        id
    }

    fn close_notification(&self, _id: u32) {}

    fn get_capabilities(&self) -> Vec<&str> {
        vec!["actions", "body"]
    }

    fn get_server_information(&self) -> (&str, &str, &str, &str) {
        ("testkit", "cerbo", "1", "1.2")
    }
}

impl TestHome {
    /// Start a desktop that shows notifications. Without it a test has none,
    /// and the app cannot send any.
    pub fn desktop(&self) -> Desktop {
        let socket = self.path().join("run/bus");
        let address = format!("unix:path={}", socket.display());
        let config = self.path().join("bus.conf");
        let text = format!(
            "<busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\"/><allow receive_sender=\"*\"/>\
             <allow own=\"*\"/>\
             </policy></busconfig>"
        );
        std::fs::write(&config, text).expect("a new file");
        let mut command = Command::new(programs::on_path("dbus-daemon"));
        command
            .args(["--nofork", "--nopidfile", "--config-file"])
            .arg(&config);
        let bus = Helper(programs::start(command.stdout(Stdio::null())));
        let begin = Instant::now();
        while UnixStream::connect(&socket).is_err() {
            assert!(begin.elapsed() < STARTS_WITHIN, "dbus-daemon did not start");
            std::thread::sleep(Duration::from_millis(5));
        }
        let shown = Shown::default();
        let service = Service {
            shown: shown.clone(),
            last: 0,
        };
        let (ready, connection) = mpsc::channel();
        // A connection made in `block_on` works only while that runs, so it
        // gets a thread, which ends with the process.
        std::thread::spawn(move || {
            zbus::block_on(async {
                let connection = zbus::connection::Builder::address(address.as_str())
                    .serve_at(PATH, service)
                    .name(NAME)
                    .build()
                    .await;
                ready.send(connection).ok();
                std::future::pending::<()>().await;
            });
        });
        let connection = connection.recv().expect("a running thread");
        let connection = connection.expect("a notification service");
        Desktop {
            shown,
            connection,
            _bus: bus,
        }
    }
}

impl Desktop {
    /// Every notification so far.
    pub fn notifications(&self) -> Vec<Notification> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Click the notification `id`, or its button `action`.
    pub fn click(&self, id: u32, action: &str) {
        let body = (id, action);
        zbus::block_on(self.connection.emit_signal(
            None::<&str>,
            PATH,
            NAME,
            "ActionInvoked",
            &body,
        ))
        .expect("a sent signal");
    }
}
