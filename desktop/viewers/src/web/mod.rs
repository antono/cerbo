//! A view made of HTML and JavaScript (`web-views/`), shown by WebKit. The page
//! has no network, no files and no cookies: it asks the program, by name, and
//! the program tells it what is open.

pub mod canvas;
mod pages;

use adw::prelude::*;
use gtk::{gio, glib};
use pages::Asked;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use webkit6::prelude::*;
use webkit6::{javascriptcore, soup};

/// [`WebPage::ask`] ends the process of the page with this.
const CRASH: &str = "crash";

/// The answer to one question of the page. Call it once, at any time.
pub struct Reply(webkit6::ScriptMessageReply, javascriptcore::Context);

impl Reply {
    pub fn send(self, answer: Result<Value, String>) {
        let answer = match answer {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "error": error }),
        };
        self.0.return_value(&javascriptcore::Value::new_string(&self.1, Some(&answer.to_string())));
    }
}

/// What the owner of a page answers and hears.
pub trait Host {
    /// The page asks for something.
    fn asked(&self, name: &str, args: Value, reply: Reply);
    /// The page's process ended, or the page could not be loaded.
    fn failed(&self, why: &str);
}

pub struct WebPage {
    view: webkit6::WebView,
    /// The page called: it takes messages now.
    ready: Rc<Cell<bool>>,
    /// The state it gets as soon as it is ready.
    state: Rc<RefCell<Option<String>>>,
    /// The files of the vault the page may show.
    pictures: Rc<RefCell<HashSet<String>>>,
}

impl WebPage {
    /// Start WebKit with the page `name`. Costs a process: only when needed.
    pub fn new(name: &str, host: std::rc::Weak<dyn Host>) -> Result<Self, String> {
        let folder = pages::folder().ok_or("The pages of the web views are missing (bun run build:web-views)")?;
        let context = webkit6::WebContext::new();
        if let Some(security) = context.security_manager() {
            security.register_uri_scheme_as_secure(pages::SCHEME);
            security.register_uri_scheme_as_cors_enabled(pages::SCHEME);
        }
        let pictures: Rc<RefCell<HashSet<String>>> = Rc::default();
        let known = pictures.clone();
        context.register_uri_scheme(pages::SCHEME, move |request| {
            let file = match request.uri().and_then(|uri| pages::asked(&uri)) {
                Some(Asked::Page(path)) => Some(folder.join(path)),
                Some(Asked::Picture(path)) => known.borrow().contains(&path).then(|| path.into()),
                None => None,
            };
            let Some(file) = file else {
                return request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "Not found"));
            };
            serve(request.clone(), file);
        });

        let messages = webkit6::UserContentManager::new();
        messages.register_script_message_handler_with_reply("cerbo", None);
        let ready = Rc::new(Cell::new(false));
        let state: Rc<RefCell<Option<String>>> = Rc::default();
        let settings = webkit6::Settings::builder()
            .enable_developer_extras(cfg!(debug_assertions))
            .enable_html5_database(false)
            .enable_html5_local_storage(false)
            .enable_webrtc(false)
            .enable_page_cache(false)
            .javascript_can_open_windows_automatically(false)
            .enable_write_console_messages_to_stdout(cfg!(debug_assertions))
            .build();
        let view = webkit6::WebView::builder()
            .web_context(&context)
            .network_session(&webkit6::NetworkSession::new_ephemeral())
            .user_content_manager(&messages)
            .settings(&settings)
            .hexpand(true)
            .vexpand(true)
            .build();
        view.set_widget_name(&format!("{name}-page"));

        let (weak, said_ready, first, owner) = (view.downgrade(), ready.clone(), state.clone(), host.clone());
        messages.connect_script_message_with_reply_received(Some("cerbo"), move |_, value, reply| {
            let Some(context) = value.context() else { return false };
            let reply = Reply(reply.clone(), context);
            let Ok(mut message) = serde_json::from_str::<Value>(&value.to_str()) else {
                reply.send(Err("not a message".into()));
                return true;
            };
            let name = message["name"].as_str().unwrap_or_default().to_owned();
            if name == "ready" {
                said_ready.set(true);
                if let (Some(view), Some(state)) = (weak.upgrade(), &*first.borrow()) {
                    run(&view, &format!("window.cerbo.state({state})"));
                }
                reply.send(Ok(Value::Null));
            } else if let Some(owner) = owner.upgrade() {
                owner.asked(&name, message["args"].take(), reply);
            } else {
                reply.send(Err("closed".into()));
            }
            true
        });
        // It never leaves its page: links go through the program.
        let home = format!("{}{name}/index.html", pages::APP);
        let only = home.clone();
        view.connect_decide_policy(move |_, decision, kind| {
            use webkit6::PolicyDecisionType::{NavigationAction, NewWindowAction};
            let stays = || {
                let decision = decision.downcast_ref::<webkit6::NavigationPolicyDecision>()?;
                let uri = decision.navigation_action()?.request()?.uri()?;
                Some(uri.split('#').next() == Some(only.as_str()))
            };
            if kind == NewWindowAction || (kind == NavigationAction && stays() != Some(true)) {
                decision.ignore();
                return true;
            }
            false
        });
        view.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        // The browser's own menu has nothing for a view of an object.
        view.connect_context_menu(|_, _, hit| !hit.context_is_editable() && !hit.context_is_selection());
        let (owner, was_ready) = (host.clone(), ready.clone());
        view.connect_web_process_terminated(move |_, _| {
            was_ready.set(false);
            owner.upgrade().iter().for_each(|o| o.failed("The view stopped unexpectedly."));
        });
        view.connect_load_failed(move |_, _, _, error| {
            host.upgrade().iter().for_each(|o| o.failed(&error.to_string()));
            true
        });
        view.load_uri(&home);
        Ok(Self { view, ready, state, pictures })
    }

    pub fn widget(&self) -> &webkit6::WebView {
        &self.view
    }

    /// Tell the page the whole state (`HostState` in `web-views/host/host.ts`).
    pub fn show(&self, state: &Value) {
        let text = state.to_string();
        if self.state.borrow().as_ref() == Some(&text) {
            return;
        }
        if self.ready.get() {
            run(&self.view, &format!("window.cerbo.state({text})"));
        }
        self.state.replace(Some(text));
    }

    /// The files under `cerbo-page://file/` from now on.
    pub fn allow_pictures(&self, files: impl IntoIterator<Item = String>) {
        self.pictures.replace(files.into_iter().collect());
    }

    /// Load the page anew after its process ended.
    pub fn reload(&self) {
        self.ready.set(false);
        self.view.reload();
    }

    /// Wait until the page saved what it holds; else why it did not.
    pub async fn flush(&self) -> Result<(), String> {
        if !self.ready.get() {
            return Ok(());
        }
        let saved =
            self.view.call_async_javascript_function_future("return await window.cerbo.flush()", None, None, None);
        match glib::future_with_timeout(std::time::Duration::from_secs(10), saved).await {
            Ok(Ok(refused)) if refused.is_string() => Err(refused.to_str().into()),
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("The view does not answer".into()),
        }
    }

    /// Run a function body in the page and wait for its answer, for tests.
    pub fn ask(&self, body: &str) -> Value {
        if body == CRASH {
            self.view.terminate_web_process();
            return Value::Null;
        }
        let answer = self.view.call_async_javascript_function_future(body, None, None, None);
        let answer = glib::MainContext::default().block_on(answer);
        match answer {
            Ok(value) => value.to_json(0).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }
}

fn run(view: &webkit6::WebView, script: &str) {
    view.evaluate_javascript(script, None, None, gio::Cancellable::NONE, |_| {});
}

fn serve(request: webkit6::URISchemeRequest, file: std::path::PathBuf) {
    glib::spawn_future_local(async move {
        match gio::File::for_path(&file).load_bytes_future().await {
            Ok((bytes, _)) => {
                let length = bytes.len() as i64;
                let answer = webkit6::URISchemeResponse::new(&gio::MemoryInputStream::from_bytes(&bytes), length);
                answer.set_content_type(&pages::mime(&file));
                let headers = soup::MessageHeaders::new(soup::MessageHeadersType::Response);
                headers.append("Content-Security-Policy", pages::POLICY);
                headers.append("Access-Control-Allow-Origin", "cerbo-page://app");
                // `nosniff` looks for the type here, not at `set_content_type`.
                headers.append("Content-Type", &pages::mime(&file));
                headers.append("X-Content-Type-Options", "nosniff");
                answer.set_http_headers(headers);
                request.finish_with_response(&answer);
            }
            Err(mut e) => request.finish_error(&mut e),
        }
    });
}
