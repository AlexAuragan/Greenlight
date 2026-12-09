//! Bounded per-request reply mailboxes behind one foreground TUI channel.
use crate::tools::{ApprovalMode, ApprovalReply};
use anyhow::{bail, Result};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc, Mutex, Weak,
    },
    time::Duration,
};

#[derive(Clone, Debug)]
pub struct Liveness(Arc<AtomicBool>, Option<crate::approval_context::Context>);
impl Default for Liveness {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)), None)
    }
}
impl Liveness {
    pub fn is_pending(&self) -> bool {
        self.0.load(Ordering::SeqCst) && self.1.as_ref().is_none_or(|context| context.is_live())
    }
    fn expire(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
struct Route {
    reply: SyncSender<ApprovalReply>,
    mode: ApprovalMode,
    live: Liveness,
}
#[derive(Default)]
struct State {
    closed: bool,
    routes: HashMap<uuid::Uuid, Route>,
}
impl State {
    fn close(&mut self) {
        self.closed = true;
        for route in self.routes.values() {
            route.live.expire();
        }
        self.routes.clear();
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.close();
    }
}
#[derive(Clone)]
pub struct Router(Arc<Mutex<State>>);
pub(crate) struct Pending {
    pub receiver: Receiver<ApprovalReply>,
    pub live: Liveness,
    id: uuid::Uuid,
    state: Weak<Mutex<State>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.live.expire();
        if let Some(state) = self.state.upgrade() {
            if let Ok(mut state) = state.lock() {
                state.routes.remove(&self.id);
            }
        }
    }
}
impl Router {
    pub fn new(answers: Receiver<ApprovalReply>) -> Self {
        let router = Self(Arc::new(Mutex::new(State::default())));
        let state = Arc::downgrade(&router.0);
        // Never block a child's reply behind another child's full mailbox.
        std::thread::spawn(move || loop {
            match answers.recv_timeout(Duration::from_millis(50)) {
                Ok(reply) => {
                    let Some(state) = state.upgrade() else { break };
                    let Ok(mut state) = state.lock() else { break };
                    let Some(route) = state.routes.get(&reply.request_id) else {
                        continue;
                    };
                    let answer = reply.answer.trim().to_ascii_lowercase();
                    let mut keys = answer.chars();
                    if !route.live.is_pending()
                        || !keys.next().is_some_and(|key| route.mode.accepts(key))
                        || keys.next().is_some()
                    {
                        continue;
                    }
                    match route.reply.try_send(reply) {
                        Ok(()) | Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(reply)) => {
                            if let Some(route) = state.routes.remove(&reply.request_id) {
                                route.live.expire();
                            }
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if state.strong_count() == 0 {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if let Some(state) = state.upgrade() {
                        if let Ok(mut state) = state.lock() {
                            state.close();
                        }
                    }
                    break;
                }
            }
        });
        router
    }
    pub(crate) fn register(&self, id: uuid::Uuid, mode: ApprovalMode) -> Result<Pending> {
        self.register_scoped(id, mode, None)
    }
    pub(crate) fn register_scoped(
        &self,
        id: uuid::Uuid,
        mode: ApprovalMode,
        context: Option<crate::approval_context::Context>,
    ) -> Result<Pending> {
        if context.as_ref().is_some_and(|c| !c.is_live()) {
            bail!("Approval context expired");
        }
        let mut state = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Approval reply router unavailable"))?;
        if state.closed {
            bail!("TUI approval response channel closed");
        }
        if state.routes.contains_key(&id) || state.routes.len() >= 16 {
            bail!("Approval routing supports at most sixteen distinct pending requests");
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        let live = Liveness(Arc::new(AtomicBool::new(true)), context);
        state.routes.insert(
            id,
            Route {
                reply,
                mode,
                live: live.clone(),
            },
        );
        Ok(Pending {
            receiver,
            live,
            id,
            state: Arc::downgrade(&self.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn out_of_order_replies_stay_isolated_and_invalid_options_do_not_fill_mailboxes() {
        let (answers, received) = mpsc::channel();
        let router = Router::new(received);
        let first = uuid::Uuid::new_v4();
        let second = uuid::Uuid::new_v4();
        let a = router.register(first, ApprovalMode::Tool).unwrap();
        let b = router.register(second, ApprovalMode::Tool).unwrap();
        for (request_id, answer) in [(uuid::Uuid::new_v4(), "y"), (second, "g"), (second, "a")] {
            answers
                .send(ApprovalReply {
                    request_id,
                    answer: answer.into(),
                })
                .unwrap();
        }
        assert_eq!(
            b.receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .answer,
            "a"
        );
        assert!(matches!(
            a.receiver.recv_timeout(Duration::from_millis(50)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        answers
            .send(ApprovalReply {
                request_id: first,
                answer: "n".into(),
            })
            .unwrap();
        assert_eq!(
            a.receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .answer,
            "n"
        );
    }
    #[test]
    fn pending_requests_are_bounded_and_expire_on_release_or_disconnect() {
        let (answers, received) = mpsc::channel();
        let router = Router::new(received);
        let mut pending: Vec<_> = (0..16)
            .map(|_| {
                router
                    .register(uuid::Uuid::new_v4(), ApprovalMode::Human)
                    .unwrap()
            })
            .collect();
        assert!(router
            .register(uuid::Uuid::new_v4(), ApprovalMode::Human)
            .is_err());
        let released = pending[0].live.clone();
        drop(pending.remove(0));
        assert!(!released.is_pending());
        let replacement = router
            .register(uuid::Uuid::new_v4(), ApprovalMode::Human)
            .unwrap();
        drop(answers);
        assert!(matches!(
            replacement.receiver.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        assert!(pending.iter().all(|p| !p.live.is_pending()));
        assert!(!replacement.live.is_pending());
        assert!(router
            .register(uuid::Uuid::new_v4(), ApprovalMode::Human)
            .is_err());
        // Releasing the last endpoint also closes its outstanding mailboxes.
        let (_answers, received) = mpsc::channel();
        let router = Router::new(received);
        let pending = router
            .register(uuid::Uuid::new_v4(), ApprovalMode::Tool)
            .unwrap();
        drop(router);
        assert!(!pending.live.is_pending());
        assert!(matches!(
            pending.receiver.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
}
