//! Which vault and which object are open, and how that changes.
//!
//! Requests are done one after the other in one task: opening an object waits
//! for the editor to save the last one, so two quick clicks must not overtake
//! each other.

use adw::prelude::*;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::Event;
use cerbo_core::ui_settings::{UiSettings, WindowBounds};
use cerbo_services::AppEvent;
use cerbo_services::daemon::ConnectionState;
use cerbo_services::local::GtkSettings;
use cerbo_ui::{
    AppMsg, AppState, AreaCx, Change, LeaveReason, Lists, MainView, Mode, OpenHow, OpenRequest, Question, Shown, Step,
    Viewer, markdown_link,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone)]
pub struct Navigation {
    cx: AreaCx,
    requests: relm4::Sender<AppMsg>,
    /// Opened as soon as its vault is.
    waiting: Rc<RefCell<Option<OpenRequest>>>,
    /// The lists will be read already: many changes in a row are one reading.
    reload_queued: Rc<Cell<bool>>,
    /// The end has begun: another press on the close button does not begin it
    /// again.
    quitting: Rc<Cell<bool>>,
}

impl Navigation {
    /// Read the vault list, then open `link` with its vault, or the last vault.
    pub fn start(cx: &AreaCx, link: Option<String>) -> Self {
        let (requests, inbox) = relm4::channel();
        let me = Self {
            cx: cx.clone(),
            requests,
            waiting: Rc::default(),
            reload_queued: Rc::default(),
            quitting: Rc::default(),
        };
        let task = me.clone();
        relm4::spawn_local(async move {
            task.first_vault(link).await;
            while let Some(msg) = inbox.recv().await {
                task.handle(msg).await;
            }
        });
        me
    }

    /// Does it after everything asked for before.
    pub fn request(&self, msg: AppMsg) {
        if msg == AppMsg::ReloadLists && self.reload_queued.replace(true) {
            return;
        }
        if msg == AppMsg::QuitNow && self.quitting.replace(true) {
            return;
        }
        self.requests.emit(msg);
    }

    pub fn heard(&self, event: &AppEvent) {
        let open = |vault: &String| self.cx.state.read().vault.as_ref() == Some(vault);
        let any_open = || self.cx.state.read().vault.is_some();
        match event {
            AppEvent::ObjectsChanged { vault } | AppEvent::FromDaemon(Event::TemporaryChanged { vault, .. })
                if open(vault) =>
            {
                self.request(AppMsg::ReloadLists);
            }
            AppEvent::FromDaemon(Event::VaultsChanged) => self.request(AppMsg::ReloadVaults),
            // Only the daemon knows the temporary objects.
            AppEvent::Daemon(status) if status.state == ConnectionState::Connected && any_open() => {
                self.request(AppMsg::ReloadLists);
            }
            AppEvent::LinkArrived(link) => {
                self.cx.send(AppMsg::RaiseWindow);
                self.request(AppMsg::OpenHref(link.clone()));
            }
            AppEvent::GuideWarnings(warnings) => {
                warnings.iter().for_each(|w| self.cx.toast(format!("Warning: {w}")));
            }
            _ => {}
        }
    }

    async fn handle(&self, msg: AppMsg) {
        let state = &self.cx.state;
        match msg {
            AppMsg::Open(request) => self.open(request).await,
            AppMsg::OpenHref(href) => self.open_href(&href).await,
            AppMsg::CloseObject => {
                if self.leave(LeaveReason::OpenOther).await {
                    state.update(Change::Main, |s| (s.shown, s.diff, s.overlay) = (None, None, None));
                }
            }
            AppMsg::Back => self.step(-1).await,
            AppMsg::Forward => self.step(1).await,
            AppMsg::ShowDiff(diff) => state.update(Change::Main, |s| s.diff = Some(diff)),
            AppMsg::CloseDiff => state.update(Change::Main, |s| s.diff = None),
            AppMsg::ToggleOverlay(overlay) => state.update(Change::Main, |s| {
                s.overlay = (s.overlay != Some(overlay)).then_some(overlay);
                s.diff = None;
            }),
            AppMsg::CloseOverlay => state.update(Change::Main, |s| s.overlay = None),
            AppMsg::SetMode(mode) => self.set_mode(mode),
            AppMsg::ToggleMode => {
                let mode = state.read().mode;
                self.set_mode(if mode == Mode::Write { Mode::Preview } else { Mode::Write });
            }
            AppMsg::JumpToHeading { index } => {
                let view = state.read().main_view();
                match view {
                    MainView::Editor => self.cx.send(AppMsg::EditorHeading { index }),
                    MainView::Preview => self.cx.send(AppMsg::PreviewHeading { index }),
                    _ => {}
                }
            }
            AppMsg::EnterVault { vault } => {
                self.enter_vault(vault).await;
                self.cx.send(AppMsg::Busy(None));
            }
            AppMsg::LeaveVault => {
                self.cx.epoch.advance();
                state.update(Change::Vault, |s| {
                    forget_vault(s, "");
                    s.vault = None;
                });
            }
            AppMsg::ReloadVaults => {
                self.reload_vaults().await;
            }
            AppMsg::ReloadLists => {
                self.reload_queued.set(false);
                self.reload_lists().await;
            }
            AppMsg::CopyLink => self.copy_link(),
            AppMsg::QuitNow => {
                self.quit().await;
                self.quitting.set(false);
            }
            other => debug_assert!(false, "not for the app: {other:?}"),
        }
    }

    // ── Vaults ─────────────────────────────────────────────────────────────

    async fn first_vault(&self, link: Option<String>) {
        if !self.reload_vaults().await {
            return;
        }
        let last = self.cx.wait(|s| s.vault_active()).await.unwrap_or_else(|e| {
            self.cx.failed("find the last vault", &e);
            None
        });
        // A link into another vault must not open the last one first.
        let object = link.as_deref().and_then(cerbo_core::uri::parse_object);
        let known = |id: &String| self.cx.state.read().vaults.iter().any(|v| v.id == *id);
        let target = object.and_then(|o| Some((o.vault.or_else(|| last.clone()).filter(known)?, o.uuid)));
        if let Some((vault, uuid)) = target {
            let request = OpenRequest { vault: Some(vault.clone()), uuid, how: OpenHow::default() };
            self.waiting.replace(Some(request));
            return self.cx.send(AppMsg::OpenVault { vault });
        }
        if let Some(vault) = last {
            self.cx.send(AppMsg::OpenVault { vault });
        }
        if let Some(link) = link {
            self.open_href(&link).await;
        }
    }

    async fn reload_vaults(&self) -> bool {
        match self.cx.wait(|s| Ok((s.vault_list()?, s.vault_missing()?))).await {
            Ok((list, missing)) => {
                self.cx.state.update(Change::Vaults, |s| (s.vaults, s.missing_vaults) = (list.vaults, missing));
                true
            }
            Err(e) => {
                self.cx.failed("read the vault list", &e);
                false
            }
        }
    }

    async fn enter_vault(&self, vault: String) {
        if !self.leave(LeaveReason::SwitchVault).await {
            return;
        }
        self.cx.send(AppMsg::Busy(Some("Opening Vault…".into())));
        let id = vault.clone();
        if let Err(e) = self.cx.wait(move |s| s.vault_open(&id)).await {
            self.waiting.take();
            return self.cx.failed("open the vault", &e);
        }
        self.cx.epoch.advance();
        // A vault that was just added is not in the list yet.
        if !self.cx.state.read().vaults.iter().any(|v| v.id == vault) {
            self.reload_vaults().await;
        }
        self.cx.state.update(Change::Vault, |s| forget_vault(s, &vault));
        if !self.reload_lists().await {
            return;
        }
        self.start_daemon(vault.clone());
        let waiting = self.waiting.take().filter(|r| r.vault.as_ref() == Some(&vault));
        let request = match waiting {
            Some(request) => Some(request),
            None => match self.cx.wait(move |s| s.vault_start_object(&vault)).await {
                Ok(uuid) => Some(OpenRequest { vault: None, uuid, how: OpenHow::default() }),
                Err(e) => {
                    self.cx.failed("find the page to open", &e);
                    None
                }
            },
        };
        if let Some(request) = request {
            self.open_here(request).await;
        }
    }

    /// The daemon starts with the first question to it. That may take seconds,
    /// so nobody waits: once it is connected the lists are read again.
    fn start_daemon(&self, vault: String) {
        if self.cx.services.daemon_status().state != ConnectionState::Connected {
            self.cx.ask(
                move |s| s.temporary_list(&vault),
                |r| {
                    if let Err(e) = r {
                        // The agent area shows the state of the daemon.
                        eprintln!("temporary_list: {e}");
                    }
                },
            );
        }
    }

    /// `false` when they could not be read. Closes the open object when it is
    /// gone, unless it has text that is not saved.
    async fn reload_lists(&self) -> bool {
        let Some(vault) = self.cx.state.read().vault.clone() else { return false };
        match self.cx.wait(move |s| Lists::read(s, &vault)).await {
            Ok(mut lists) => {
                if let Some(e) = lists.problem.take() {
                    self.cx.failed("read the order of the sidebar", &e);
                }
                lists.apply(&self.cx.state);
            }
            Err(e) => {
                self.cx.failed("read the vault", &e);
                return false;
            }
        }
        let state = self.cx.state.read();
        let gone = state.open_uuid().is_some_and(|u| state.object(u).is_none()) && !state.unsaved;
        let saved = state
            .shown
            .as_ref()
            .filter(|s| s.temporary)
            .is_some_and(|s| state.objects.iter().any(|o| o.uuid == s.uuid));
        drop(state);
        if gone {
            self.cx.state.update(Change::Main, |s| s.shown = None);
        } else if saved {
            self.cx.state.update(Change::Main, |s| {
                if let Some(shown) = &mut s.shown {
                    shown.temporary = false;
                }
            });
        }
        true
    }

    // ── Objects ────────────────────────────────────────────────────────────

    async fn leave(&self, reason: LeaveReason) -> bool {
        match self.cx.leave.run(reason).await {
            Ok(()) => true,
            // Somebody was asked and chose to stay.
            Err(e) if e.is_empty() => false,
            // The window must not become impossible to close.
            Err(e) if reason == LeaveReason::Quit => {
                let question = Question::new("quit-unsaved", "Quit Without Saving?", "Quit Anyway");
                self.cx.dialogs.ask(question.destructive().body(format!("Not everything is saved. {e}"))).await
            }
            Err(e) => {
                self.cx.toast(cerbo_ui::Toast::new(format!("Not everything is saved. {e}")).stays());
                false
            }
        }
    }

    async fn open(&self, request: OpenRequest) {
        let (here, known) = {
            let state = self.cx.state.read();
            let here = request.vault.is_none() || request.vault == state.vault;
            (here, request.vault.as_ref().is_none_or(|id| state.vaults.iter().any(|v| v.id == *id)))
        };
        match request.vault.clone() {
            _ if here => self.open_here(request).await,
            Some(vault) if known => {
                self.waiting.replace(Some(request));
                self.cx.send(AppMsg::OpenVault { vault });
            }
            vault => self.cx.toast(format!(
                "The link points to a vault that is not registered here ({}).",
                vault.unwrap_or_default()
            )),
        }
    }

    async fn open_here(&self, OpenRequest { uuid, how, .. }: OpenRequest) {
        let Some(vault) = self.cx.state.read().vault.clone() else {
            return self.cx.toast("Open a vault first: the link does not say which one it belongs to.");
        };
        if self.cx.state.read().views.iter().any(|v| v.uuid == uuid) {
            self.cx.send(AppMsg::SetActiveView { view: Some(uuid) });
            return self.cx.send(AppMsg::ShowTree);
        }
        let find = || self.cx.state.read().object(&uuid).cloned();
        let mut found = find();
        if found.is_none() && self.reload_lists().await {
            // An agent or another window made it a moment ago.
            found = find();
        }
        let Some(object) = found else { return self.say_missing(uuid).await };

        let viewer = Viewer::of(&object);
        if viewer.is_none() && object.object_type == ObjectType::Attachment {
            return self.open_outside(&vault, object).await;
        }
        let other = self.cx.state.read().open_uuid() != Some(&uuid);
        if other && viewer.is_none() {
            // A page that cannot be read does not take the place of the open one.
            let (vault, uuid) = (vault.clone(), uuid.clone());
            if let Err(e) = self.cx.wait(move |s| s.page_read(&vault, &uuid)).await {
                return self.cx.failed("read the page", &e);
            }
        }
        if other && !self.leave(LeaveReason::OpenOther).await {
            return;
        }
        if let Some(mode) = how.mode {
            self.set_mode(mode);
        }
        let temporary = self.cx.state.read().temporary.iter().any(|o| o.uuid == uuid);
        if !how.keep_history {
            let step = Step { vault: vault.clone(), uuid: uuid.clone() };
            self.cx.state.update(Change::History, |s| s.push_step(step));
        }
        let shown = Shown { uuid: uuid.clone(), viewer, temporary, edit_title: how.edit_title };
        self.cx.state.update(Change::Main, |s| (s.shown, s.diff, s.overlay) = (Some(shown), None, None));
        if !temporary {
            let cx = self.cx.clone();
            self.cx.write(
                move |s| s.vault_set_last_object(&vault, Some(&uuid)),
                move |r| {
                    if let Err(e) = r {
                        cx.failed("remember the open page", &e);
                    }
                },
            );
        }
    }

    async fn say_missing(&self, uuid: String) {
        let id = uuid.clone();
        match self.cx.wait(move |s| s.temporary_gone(&id)).await {
            Ok(true) => self.cx.toast("This temporary object is gone: it was deleted when Cerbo closed."),
            Ok(false) => self.cx.toast(format!("Nothing in this vault has the id {uuid}.")),
            Err(e) => {
                // Without the daemon nobody knows; the plain answer is right too.
                eprintln!("temporary_gone: {e}");
                self.cx.toast(format!("Nothing in this vault has the id {uuid}."));
            }
        }
    }

    async fn open_outside(&self, vault: &str, object: ObjectEntry) {
        let vault = vault.to_owned();
        if let Err(e) = self.cx.wait(move |s| s.attachment_open(&vault, &object.uuid)).await {
            self.cx.failed(&format!("open “{}”", object.title), &e);
        }
    }

    async fn open_href(&self, href: &str) {
        if let Some(object) = cerbo_core::uri::parse_object(href) {
            return self.open(OpenRequest { vault: object.vault, uuid: object.uuid, how: OpenHow::default() }).await;
        }
        let scheme = href.split_once(':').map(|(s, _)| s.to_lowercase());
        match scheme.as_deref() {
            Some("http" | "https" | "mailto" | "tel" | "tg") => {
                let opened = gtk::UriLauncher::new(href).launch_future(Some(&self.cx.window)).await;
                if let Err(e) = opened
                    && !e.matches(gtk::DialogError::Dismissed)
                {
                    self.cx.toast(format!("Could not open {href}: {}", e.message()));
                }
            }
            Some("cerbo") => {
                self.cx.toast(format!("Cerbo cannot open the link {href}: it names no object of a vault."));
            }
            // Anything else could run a program: `file:`, `javascript:`.
            _ => self.cx.toast(format!("Cerbo does not open links like {href}.")),
        }
    }

    async fn step(&self, direction: isize) {
        let found = {
            let state = self.cx.state.read();
            state.step_towards(direction).map(|at| (at, state.steps[at].uuid.clone()))
        };
        let Some((at, uuid)) = found else { return };
        let how = OpenHow { keep_history: true, ..Default::default() };
        self.open_here(OpenRequest { vault: None, uuid: uuid.clone(), how }).await;
        // The editor may have refused to leave.
        if self.cx.state.read().open_uuid() == Some(&uuid) {
            self.cx.state.update(Change::History, |s| s.step = at);
        }
    }

    fn set_mode(&self, mode: Mode) {
        if self.cx.state.read().mode != mode {
            self.cx.state.update(Change::Mode, |s| s.mode = mode);
        }
    }

    fn copy_link(&self) {
        let state = self.cx.state.read();
        let Some(object) = state.open_uuid().and_then(|u| state.object(u)) else { return };
        let picture = Viewer::of(object) == Some(Viewer::Image);
        self.cx.window.clipboard().set_text(&markdown_link(&object.title, &object.uuid, picture));
        drop(state);
        self.cx.toast("Link copied");
    }

    // ── The end ────────────────────────────────────────────────────────────

    async fn quit(&self) {
        if !self.leave(LeaveReason::Quit).await {
            return;
        }
        let window = &self.cx.window;
        let (width, height) = window.default_size();
        let size = WindowBounds { width: width.into(), height: height.into() };
        let maximized = window.is_maximized();
        let services = self.cx.services.clone();
        let ended = relm4::spawn_blocking(move || {
            let saved = services.ui_settings_save(&UiSettings { window_bounds: Some(size), ..Default::default() });
            let kept = services.gtk_settings().and_then(|old| {
                if old.maximized == maximized {
                    return Ok(());
                }
                services.gtk_settings_save(&GtkSettings { maximized, ..old })
            });
            services.shutdown();
            if let Err(e) = saved.and(kept) {
                eprintln!("Error: could not save the window size: {e}");
            }
        });
        if let Err(e) = ended.await {
            eprintln!("Error: the end crashed: {e}");
        }
        relm4::main_application().quit();
    }
}

/// Another vault is open: nothing about the old one stays, but the history.
fn forget_vault(s: &mut AppState, vault: &str) {
    *s = AppState {
        vault: Some(vault.into()),
        vaults: std::mem::take(&mut s.vaults),
        missing_vaults: std::mem::take(&mut s.missing_vaults),
        steps: std::mem::take(&mut s.steps),
        step: s.step,
        mode: s.mode,
        text: "".into(),
        tree_shown: s.tree_shown,
        right_shown: s.right_shown,
        chosen_panel: s.chosen_panel,
        width: s.width,
        theme: s.theme,
        daemon: s.daemon.clone(),
        agents: std::mem::take(&mut s.agents),
        chosen_agent: s.chosen_agent,
        agent_badge: s.agent_badge,
        ..Default::default()
    };
}
