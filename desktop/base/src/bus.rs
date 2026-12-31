use crate::state::Change;
use cerbo_services::{AppEvent, EventSink};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Something that happened. Nobody has to act on it.
#[derive(Debug, Clone, PartialEq)]
// Only a few are alive at a time; boxing would cost every match.
#[allow(clippy::large_enum_variant)]
pub enum News {
    /// The backend reports something.
    Service(AppEvent),
    /// A part of [`crate::AppState`] changed; read it.
    State(Change),
    /// The current text selection changed; read it from the hub.
    Selection,
}

type Listener = Rc<dyn Fn(&News)>;

#[derive(Default)]
struct Inner {
    listeners: RefCell<Vec<(u64, Listener)>>,
    next: Cell<u64>,
    waiting: RefCell<VecDeque<News>>,
    delivering: Cell<bool>,
}

/// News for every area, delivered on the GTK thread in the order it was
/// published.
#[derive(Clone, Default)]
pub struct EventBus(Rc<Inner>);

/// Ends the subscription when dropped: keep it in the component's model.
#[must_use = "dropping it ends the subscription"]
pub struct Subscription {
    bus: Weak<Inner>,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(bus) = self.bus.upgrade() {
            bus.listeners.borrow_mut().retain(|(id, _)| *id != self.id);
        }
    }
}

impl EventBus {
    /// The bus, and the sink that `Services` sends to from any thread.
    pub fn new() -> (Self, EventSink) {
        let bus = Self::default();
        let (tx, rx) = relm4::channel::<AppEvent>();
        let weak = Rc::downgrade(&bus.0);
        glib::spawn_future_local(async move {
            while let Some(event) = rx.recv().await {
                let Some(inner) = weak.upgrade() else { return };
                EventBus(inner).publish(News::Service(event));
            }
        });
        // Fails only after the app is gone, when nobody is left to tell.
        (bus, Arc::new(move |event| drop(tx.send(event))))
    }

    /// Hear all news. In a relm4 component, turn what matters into an input:
    ///
    /// ```ignore
    /// let input = sender.input_sender().clone();
    /// let news = cx.events.subscribe(move |news| {
    ///     if let News::State(Change::Lists) = news {
    ///         input.emit(Msg::ListsChanged);
    ///     }
    /// });
    /// ```
    pub fn subscribe(&self, listener: impl Fn(&News) + 'static) -> Subscription {
        let id = self.0.next.replace(self.0.next.get() + 1);
        self.0.listeners.borrow_mut().push((id, Rc::new(listener)));
        Subscription { bus: Rc::downgrade(&self.0), id }
    }

    /// Tell everyone. News published by a listener waits until the current
    /// one has reached everybody, so all see the same order.
    pub fn publish(&self, news: News) {
        self.0.waiting.borrow_mut().push_back(news);
        if self.0.delivering.replace(true) {
            return;
        }
        loop {
            let Some(news) = self.0.waiting.borrow_mut().pop_front() else { break };
            let listeners = self.0.listeners.borrow().clone();
            for (id, listener) in listeners {
                let alive = self.0.listeners.borrow().iter().any(|(i, _)| *i == id);
                if alive {
                    listener(&news);
                }
            }
        }
        self.0.delivering.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_sees_news_in_the_same_order() {
        let bus = EventBus::default();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let again = bus.clone();
        let _first = bus.subscribe(move |n| {
            if *n == News::State(Change::Vault) {
                again.publish(News::State(Change::Lists));
            }
        });
        let log = Rc::clone(&seen);
        let _second = bus.subscribe(move |n| log.borrow_mut().push(n.clone()));
        bus.publish(News::State(Change::Vault));
        assert_eq!(*seen.borrow(), [News::State(Change::Vault), News::State(Change::Lists)]);
    }

    #[test]
    fn a_dropped_subscription_hears_nothing() {
        let bus = EventBus::default();
        let count = Rc::new(Cell::new(0));
        let c = Rc::clone(&count);
        let sub = bus.subscribe(move |_| c.set(c.get() + 1));
        bus.publish(News::Selection);
        drop(sub);
        bus.publish(News::Selection);
        assert_eq!(count.get(), 1);
    }
}
