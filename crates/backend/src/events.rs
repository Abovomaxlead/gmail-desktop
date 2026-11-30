//! The fan-out behind `MailBackend::subscribe`: every emitted [`BackendEvent`]
//! is cloned to each live subscriber; subscribers whose receiver was dropped
//! are pruned on the next emit.

use crossbeam_channel::{Receiver, Sender, unbounded};
use gn_core::BackendEvent;
use parking_lot::Mutex;

#[derive(Default)]
pub(crate) struct EventBus {
    subscribers: Mutex<Vec<Sender<BackendEvent>>>,
}

impl EventBus {
    pub fn subscribe(&self) -> Receiver<BackendEvent> {
        let (tx, rx) = unbounded();
        self.subscribers.lock().push(tx);
        rx
    }

    pub fn emit(&self, event: BackendEvent) {
        self.subscribers.lock().retain(|tx| tx.send(event.clone()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use gn_core::types::{StoreChangedEvent, StoreScope};

    use super::*;

    fn ev() -> BackendEvent {
        BackendEvent::StoreChanged(StoreChangedEvent { scope: StoreScope::Accounts, account_id: None })
    }

    #[test]
    fn every_subscriber_gets_its_own_copy_and_dropped_ones_are_pruned() {
        let bus = EventBus::default();
        let (a, b) = (bus.subscribe(), bus.subscribe());
        bus.emit(ev());
        assert_eq!(a.try_recv().unwrap(), ev());
        assert_eq!(b.try_recv().unwrap(), ev());
        drop(b);
        bus.emit(ev());
        assert_eq!(a.try_recv().unwrap(), ev());
        assert_eq!(bus.subscribers.lock().len(), 1);
    }

    #[test]
    fn events_before_subscribing_are_not_replayed() {
        let bus = EventBus::default();
        bus.emit(ev());
        assert!(bus.subscribe().try_recv().is_err());
    }
}
