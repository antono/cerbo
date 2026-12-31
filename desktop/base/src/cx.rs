use crate::actions::ActionRegistry;
use crate::widgets::NoticeList;
use crate::{AppMsg, Dialogs, EventBus, LeaveHooks, Preferences, Scale, SelectionHub, StateHandle, Toast, VaultEpoch};
use cerbo_services::{ServiceError, ServiceResult, Services};
use gtk::glib;
use std::sync::Arc;

/// What every area gets at launch. Cheap to clone; all clones are the same
/// objects. Lives on the GTK thread.
#[derive(Clone)]
pub struct AreaCx {
    /// Blocks: use [`Self::ask`] and [`Self::write`] instead of calling it
    /// here. `Services::emit`, `daemon_status` and `context` do not block.
    pub services: Arc<Services>,
    pub state: StateHandle,
    pub events: EventBus,
    pub actions: ActionRegistry,
    pub dialogs: Dialogs,
    pub preferences: Preferences,
    pub selections: SelectionHub,
    pub leave: LeaveHooks,
    /// Messages that stay in the corner of the window, of all areas.
    pub notices: NoticeList,
    pub epoch: VaultEpoch,
    pub scale: Scale,
    /// The one window, for what needs a parent.
    pub window: adw::ApplicationWindow,
    app: relm4::Sender<AppMsg>,
}

impl AreaCx {
    /// `app` receives every [`AppMsg`] and routes it by its owner; `events`
    /// is the bus whose sink `services` got.
    pub fn new(
        services: Arc<Services>,
        events: EventBus,
        app: relm4::Sender<AppMsg>,
        window: &adw::ApplicationWindow,
    ) -> Self {
        Self {
            services,
            state: StateHandle::new(events.clone()),
            actions: ActionRegistry::standard(),
            dialogs: Dialogs::new(window, events.clone()),
            preferences: Preferences::default(),
            selections: SelectionHub::new(events.clone()),
            leave: LeaveHooks::default(),
            notices: NoticeList::new("notices"),
            epoch: VaultEpoch::default(),
            scale: Scale::new(),
            window: window.clone(),
            events,
            app,
        }
    }

    /// Ask the app, or whichever area owns `msg`, to do something. Returns at
    /// once; the request is handled after the current handler ends.
    pub fn send(&self, msg: AppMsg) {
        // Fails only while the app is ending.
        let _ = self.app.send(msg);
    }

    /// A message for the person: a text, or a [`Toast`] with a button.
    pub fn toast(&self, toast: impl Into<Toast>) {
        self.send(AppMsg::Toast(toast.into()));
    }

    /// Say that something failed: `cx.failed("rename the note", &e)`.
    pub fn failed(&self, what: &str, error: &ServiceError) {
        self.toast(format!("Could not {what}: {error}"));
    }

    /// Run `work` off the GTK thread and call `done` on it with the answer.
    /// The answer is dropped when another vault was opened meanwhile. Many
    /// run at once and in any order: for changes use [`Self::write`].
    ///
    /// ```ignore
    /// let (vault, input) = (vault.clone(), sender.input_sender().clone());
    /// cx.ask(move |s| s.view_list(&vault), move |r| input.emit(Msg::Views(r)));
    /// ```
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let (epoch, stamp) = (self.epoch.clone(), self.epoch.stamp());
        self.ask_always(work, move |answer| {
            if epoch.is_current(stamp) {
                done(answer);
            }
        });
    }

    /// [`Self::ask`] for questions that are not about the open vault.
    pub fn ask_always<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let services = Arc::clone(&self.services);
        let running = relm4::spawn_blocking(move || work(&services));
        glib::spawn_future_local(async move {
            match running.await {
                Ok(answer) => done(answer),
                Err(e) => eprintln!("Error: a background task crashed: {e}"),
            }
        });
    }

    /// [`Self::ask`] as a future, for flows that ask the person in between:
    /// sync, answer the password question, sync again. The caller checks
    /// [`Self::epoch`] itself. Run it with `relm4::spawn_local`.
    pub async fn wait<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
    ) -> ServiceResult<T> {
        let services = Arc::clone(&self.services);
        relm4::spawn_blocking(move || work(&services))
            .await
            .unwrap_or_else(|e| Err(ServiceError::failed(format!("a background task crashed: {e}"))))
    }

    /// Change something, after every change queued before it. `done` is always
    /// called, also when another vault is open by then: a failed save must
    /// not go unseen. Look at [`Self::epoch`] before showing the result.
    ///
    /// ```ignore
    /// cx.write(move |s| s.page_write(&vault, &uuid, &text), move |r| input.emit(Msg::Saved(r)));
    /// ```
    pub fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
        done: impl FnOnce(ServiceResult<T>) + 'static,
    ) {
        let (tx, rx) = relm4::channel();
        self.services.queue_write(work, move |result| drop(tx.send(result)));
        glib::spawn_future_local(async move {
            if let Some(result) = rx.recv().await {
                done(result);
            }
        });
    }
}
