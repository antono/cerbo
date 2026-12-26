//! The OS notification of a vault's new remote commits: one per vault,
//! updated in place (spec `vault-git` "One OS notification of remote changes
//! per vault").
//!
//! On Linux the notification plugin cannot replace a notification it showed,
//! so this keeps the handle of each and updates it. Elsewhere the plugin gets
//! a fixed id per vault; Android replaces a shown notification of that id,
//! also one from before the app restarted.

use tauri::{AppHandle, Manager};

/// The notifications shown and not withdrawn yet, by vault id.
#[derive(Default)]
pub struct RemoteNotifications(#[cfg(target_os = "linux")] linux::Shown);

/// Show `title` and `body` as the notification of `vault_id`, in place of the
/// one shown before. Blocking.
pub fn show(app: &AppHandle, vault_id: &str, title: &str, body: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    return app.state::<RemoteNotifications>().0.show(vault_id, title, body);
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_notification::NotificationExt;
        let builder = app.notification().builder().id(notification_id(vault_id));
        builder.title(title).body(body).show().map_err(|e| e.to_string())
    }
}

/// Withdraw the notification of `vault_id`, if one is shown. Blocking.
pub fn withdraw(app: &AppHandle, vault_id: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        app.state::<RemoteNotifications>().0.withdraw(vault_id);
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_notification::NotificationExt;
        app.notification().remove_active(vec![notification_id(vault_id)]).map_err(|e| e.to_string())
    }
}

/// The notification id of `vault_id`: its 32-bit FNV-1a hash, so every run
/// and every version of the app uses the same one.
#[cfg(any(test, not(target_os = "linux")))]
fn notification_id(vault_id: &str) -> i32 {
    let hash = vault_id.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    hash as i32
}

#[cfg(target_os = "linux")]
mod linux {
    use notify_rust::{Notification, NotificationHandle};
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};

    /// A handle also holds the bus connection that sent its notification:
    /// some desktops close a notification once its sender disconnects.
    #[derive(Default)]
    pub struct Shown(Mutex<HashMap<String, NotificationHandle>>);

    impl Shown {
        pub fn show(&self, vault_id: &str, title: &str, body: &str) -> Result<(), String> {
            let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(handle) = shown.get_mut(vault_id) {
                handle.summary(title).body(body);
                if handle.update().is_ok() {
                    return Ok(());
                }
                // Its connection is gone: start over with a new one.
                shown.remove(vault_id);
            }
            let handle = Notification::new().summary(title).body(body).auto_icon().show().map_err(|e| e.to_string())?;
            shown.insert(vault_id.to_string(), handle);
            Ok(())
        }

        pub fn withdraw(&self, vault_id: &str) {
            let handle = self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(vault_id);
            if let Some(handle) = handle {
                handle.close();
            }
        }

        #[cfg(test)]
        pub fn server_id(&self, vault_id: &str) -> Option<u32> {
            self.0.lock().unwrap().get(vault_id).map(|h| h.id())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vault_always_has_the_same_notification_id() {
        // Fixed values: another hash would leave the notification an earlier
        // version showed beside the new one.
        assert_eq!(notification_id(""), 0x811c_9dc5_u32 as i32);
        assert_eq!(notification_id("a"), 0xe40c_292c_u32 as i32);
        assert_ne!(notification_id("v1"), notification_id("v2"));
    }

    /// Needs a notification service on the session bus.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "shows notifications on the session bus"]
    fn a_vault_keeps_one_notification() {
        let shown = linux::Shown::default();
        shown.show("v1", "Notes: 3 new commits on main", "a").unwrap();
        shown.show("v2", "Work: 1 new commit on main", "b").unwrap();
        let first = shown.server_id("v1");
        shown.show("v1", "Notes: 137 new commits on main", "c").unwrap();
        assert_eq!(shown.server_id("v1"), first);
        assert_ne!(shown.server_id("v2"), first);
        shown.withdraw("v1");
        assert_eq!(shown.server_id("v1"), None);
        shown.withdraw("v2");
    }
}
