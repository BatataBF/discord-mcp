use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{broadcast, RwLock};

pub const PHOENIX_URI: &str = "discord://phoenix/events";

#[derive(Default)]
struct SubscriberCounts {
    phoenix: AtomicUsize,
}

impl SubscriberCounts {
    fn is_active(&self, uri: &str) -> bool {
        uri == PHOENIX_URI && self.phoenix.load(Ordering::Acquire) > 0
    }

    fn adjust(&self, uri: &str, add: bool) {
        if uri != PHOENIX_URI {
            return;
        }
        if add {
            self.phoenix.fetch_add(1, Ordering::Release);
        } else {
            self.phoenix.fetch_sub(1, Ordering::Release);
        }
    }
}

pub struct Monitor {
    updates: broadcast::Sender<&'static str>,
    counts: Arc<SubscriberCounts>,
}

impl Monitor {
    pub fn subscribe(&self) -> broadcast::Receiver<&'static str> {
        self.updates.subscribe()
    }

    pub fn is_active(&self, uri: &str) -> bool {
        self.counts.is_active(uri)
    }

    #[cfg(test)]
    pub(crate) fn dummy() -> Arc<Self> {
        let (updates, _) = broadcast::channel(4);
        Arc::new(Self {
            updates,
            counts: Arc::new(SubscriberCounts::default()),
        })
    }

    #[cfg(test)]
    pub(crate) fn notify_for_test(&self, uri: &'static str) {
        let _ = self.updates.send(uri);
    }
}

#[derive(Default)]
pub struct Subscriptions {
    uris: RwLock<HashSet<&'static str>>,
    counts: Option<Arc<SubscriberCounts>>,
}

impl Subscriptions {
    pub fn with_monitor(monitor: Arc<Monitor>) -> Self {
        Self {
            uris: RwLock::default(),
            counts: Some(Arc::clone(&monitor.counts)),
        }
    }

    pub async fn contains(&self, uri: &str) -> bool {
        self.uris.read().await.contains(uri)
    }

    pub async fn subscribed_uris(&self) -> Vec<&'static str> {
        self.uris.read().await.iter().copied().collect()
    }

    async fn insert(&self, uri: &'static str) {
        if self.uris.write().await.insert(uri) {
            if let Some(counts) = &self.counts {
                counts.adjust(uri, true);
            }
        }
    }

    async fn remove(&self, uri: &'static str) {
        if self.uris.write().await.remove(uri) {
            if let Some(counts) = &self.counts {
                counts.adjust(uri, false);
            }
        }
    }
}

impl Drop for Subscriptions {
    fn drop(&mut self) {
        if let Some(counts) = &self.counts {
            for uri in self.uris.get_mut().drain() {
                counts.adjust(uri, false);
            }
        }
    }
}

pub fn monitor() -> Arc<Monitor> {
    monitor_with_interval(Duration::from_secs(2))
}

fn monitor_with_interval(interval: Duration) -> Arc<Monitor> {
    let (updates, _) = broadcast::channel(32);
    let monitor = Arc::new(Monitor {
        updates,
        counts: Arc::new(SubscriberCounts::default()),
    });
    let weak = Arc::downgrade(&monitor);
    tokio::spawn(async move {
        let client = crate::platform::shared_local_http_client();
        let mut period = tokio::time::interval(interval);
        period.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut phoenix_prev: Option<Value> = None;
        loop {
            period.tick().await;
            let Some(monitor) = weak.upgrade() else { break };
            let want_phoenix = monitor.is_active(PHOENIX_URI);
            if !want_phoenix {
                phoenix_prev = None;
                continue;
            }
            if monitor.updates.receiver_count() == 0 {
                continue;
            }
            let token = crate::platform::ensure_token();
            if let Ok(snapshot) = crate::mcp::read_resource_with_timeout(
                client,
                &token,
                PHOENIX_URI,
                Duration::from_secs(3),
            )
            .await
            {
                if phoenix_prev
                    .as_ref()
                    .is_some_and(|state| *state != snapshot)
                {
                    let _ = monitor.updates.send(PHOENIX_URI);
                }
                phoenix_prev = Some(snapshot);
            }
        }
    });
    monitor
}

pub async fn dispatch(request: &Value, subscriptions: &Subscriptions) -> Option<Value> {
    let method = request["method"].as_str()?;
    let subscribe = match method {
        "resources/subscribe" => true,
        "resources/unsubscribe" => false,
        _ => return None,
    };
    let id = &request["id"];
    let uri = match request["params"]["uri"].as_str() {
        Some(PHOENIX_URI) => PHOENIX_URI,
        _ => {
            return Some(json!({
                "jsonrpc":"2.0", "id":id,
                "error":{"code":-32602,"message":"Only discord://phoenix/events supports subscriptions"}
            }))
        }
    };
    if subscribe {
        subscriptions.insert(uri).await;
    } else {
        subscriptions.remove(uri).await;
    }
    Some(json!({"jsonrpc":"2.0", "id":id, "result":{}}))
}

pub fn notification(uri: &str) -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/resources/updated","params":{"uri":uri}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn isolates_subscription_sets_and_rejects_unsupported_uris() {
        let left = Subscriptions::default();
        let right = Subscriptions::default();
        for (method, added) in [
            ("resources/subscribe", true),
            ("resources/unsubscribe", false),
        ] {
            let request = json!({"id":1,"method":method,"params":{"uri":PHOENIX_URI}});
            assert_eq!(
                dispatch(&request, &left).await.unwrap()["result"],
                json!({})
            );
            assert_eq!(left.contains(PHOENIX_URI).await, added);
            assert!(!right.contains(PHOENIX_URI).await);
        }
        let request =
            json!({"id":2,"method":"resources/subscribe","params":{"uri":"file:///private"}});
        assert_eq!(
            dispatch(&request, &left).await.unwrap()["error"]["code"],
            -32602
        );
        let phoenix = json!({"id":3,"method":"resources/subscribe","params":{"uri":PHOENIX_URI}});
        assert_eq!(
            dispatch(&phoenix, &left).await.unwrap()["result"],
            json!({})
        );
        assert_eq!(left.subscribed_uris().await, vec![PHOENIX_URI]);
        assert!(dispatch(&json!({"id":4,"method":"ping"}), &left)
            .await
            .is_none());
        let notif = notification(PHOENIX_URI);
        assert_eq!(notif["method"], "notifications/resources/updated");
        assert_eq!(notif["params"]["uri"], PHOENIX_URI);
    }

    #[tokio::test]
    async fn monitor_emits_updates_when_phoenix_events_change() {
        let _env_lock = crate::platform::ENV_LOCK.lock().await;
        let event_count = Arc::new(AtomicUsize::new(0));
        let count_hook = Arc::clone(&event_count);
        let bridge = crate::platform::TestServer::spawn(axum::Router::new().route(
            "/discord/events",
            axum::routing::get(move || {
                let count_hook = Arc::clone(&count_hook);
                async move {
                    let n = count_hook.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({"ok": true, "events": [{"seq": n}]}))
                }
            }),
        ))
        .await;
        let mut guard = crate::platform::EnvGuard::new();
        guard.set("SUNBIRD_ORCA_BRIDGE", &bridge.base_url);
        guard.set(
            "ORCA_BRIDGE_TOKEN",
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        );

        let updates = monitor_with_interval(Duration::from_millis(20));
        let subs = Subscriptions::with_monitor(Arc::clone(&updates));
        tokio::time::sleep(Duration::from_millis(35)).await;
        assert_eq!(event_count.load(Ordering::SeqCst), 0);

        let mut rx = updates.subscribe();
        subs.insert(PHOENIX_URI).await;
        let phoenix_uri = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(phoenix_uri, PHOENIX_URI);

        drop(subs);
        drop(rx);
        drop(updates);
        bridge.shutdown().await;
    }
}
