//! Approval origin and revocable lifetime; neither is execution authority.
use crate::{
    project_execution::ProjectLease,
    store::{Session, Store},
};
use anyhow::{bail, Context as _, Result};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Weak,
    },
};

#[derive(Clone, Debug)]
pub struct Origin {
    pub session: String,
    pub branch: String,
    pub workflow: String,
    pub step: String,
    pub attempt: String,
    pub child: Option<String>,
    pub scope_id: uuid::Uuid,
}
impl Origin {
    pub fn label(&self) -> String {
        let mut label = format!("{} · {}", self.workflow, self.step);
        if let Some(child) = &self.child {
            label.push_str(&format!(" · child {child}"));
        }
        label
    }
}
struct Node {
    active: AtomicBool,
    parent: Option<Arc<Node>>,
    children: Mutex<HashSet<String>>,
    depth: usize,
}
#[derive(Clone)]
pub struct Context(Arc<Binding>);
struct Binding {
    origin: Origin,
    lease: Weak<ProjectLease>,
    owner: String,
    node: Arc<Node>,
}
impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalContext")
            .field("origin", &self.0.origin)
            .finish_non_exhaustive()
    }
}
pub(crate) struct Guard {
    node: Arc<Node>,
    registration: Option<(Arc<Node>, String)>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.node.active.store(false, Ordering::SeqCst);
        if let Some((parent, name)) = &self.registration {
            if let Ok(mut children) = parent.children.lock() {
                children.remove(name);
            }
        }
    }
}
impl Context {
    pub(crate) fn expire(&self) {
        self.0.node.active.store(false, Ordering::SeqCst);
    }
    pub(crate) fn is_tool_rerun(&self) -> bool {
        self.0
            .lease
            .upgrade()
            .is_some_and(|lease| lease.record.operation == "tool-rerun")
    }
    pub fn origin(&self) -> &Origin {
        &self.0.origin
    }
    pub fn is_live(&self) -> bool {
        let Some(lease) = self.0.lease.upgrade() else {
            return false;
        };
        if !lease.active.load(Ordering::SeqCst)
            || lease.record.token != self.0.owner
            || lease.record.session != self.0.origin.session
            || lease.record.branch != self.0.origin.branch
        {
            return false;
        }
        let mut node = Some(self.0.node.as_ref());
        while let Some(current) = node {
            if !current.active.load(Ordering::SeqCst) {
                return false;
            }
            node = current.parent.as_deref();
        }
        true
    }
    /// None creates a per-request lifetime; a named fork creates a logical child.
    pub(crate) fn fork(&self, child: Option<&str>) -> Result<(Self, Guard)> {
        if !self.is_live() || self.0.node.depth >= 4 {
            bail!("Approval context expired or nesting limit exceeded");
        }
        let mut origin = self.0.origin.clone();
        let registration = if let Some(name) = child {
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            {
                bail!("Approval child names require 1..64 ASCII alphanumeric/-/_ bytes");
            }
            origin.child = Some(match &origin.child {
                Some(parent) => format!("{parent}/{name}"),
                None => name.into(),
            });
            origin.scope_id = uuid::Uuid::new_v4();
            let mut children = self
                .0
                .node
                .children
                .lock()
                .map_err(|_| anyhow::anyhow!("Approval child registry unavailable"))?;
            if !children.insert(name.to_owned()) {
                bail!("Approval child name already active");
            }
            Some((self.0.node.clone(), name.to_owned()))
        } else {
            None
        };
        let node = Arc::new(Node {
            active: AtomicBool::new(true),
            parent: Some(self.0.node.clone()),
            children: Default::default(),
            depth: self.0.node.depth + 1,
        });
        Ok((
            Self(Arc::new(Binding {
                origin,
                lease: self.0.lease.clone(),
                owner: self.0.owner.clone(),
                node: node.clone(),
            })),
            Guard { node, registration },
        ))
    }
}
impl Store {
    pub(crate) fn approval_context(&self, s: &Session, step: &str) -> Result<(Context, Guard)> {
        self.make_approval_context(s, step, None)
    }
    pub(crate) fn mcp_rerun_context(
        &self,
        s: &Session,
        source: &crate::mcp_journal::Intent,
    ) -> Result<(Context, Guard)> {
        let verified = self.mcp_rerun_source(
            s,
            source
                .request_event
                .context("MCP source has no request event")?,
        )?;
        if verified.id != source.id {
            bail!("MCP source changed before rerun");
        }
        self.make_approval_context(s, &source.step, Some(source))
    }
    fn make_approval_context(
        &self,
        s: &Session,
        step: &str,
        rerun: Option<&crate::mcp_journal::Intent>,
    ) -> Result<(Context, Guard)> {
        let lease = self
            .active_project
            .borrow()
            .upgrade()
            .context("Approval context requires the owning project lease")?;
        self.check_project(&lease, s)?;
        let current = self.session(&s.id)?;
        if current.workflow != s.workflow {
            bail!("Approval workflow changed");
        }
        let attempt = match rerun {
            Some(source) if lease.record.operation == "tool-rerun" => source.attempt.clone(),
            None if lease.record.operation == "workflow" && current.current_step == step => {
                self.active_attempt(&current, step)?.0
            }
            _ => bail!("Approval context does not match the execution operation/step"),
        };
        let node = Arc::new(Node {
            active: AtomicBool::new(true),
            parent: None,
            children: Default::default(),
            depth: 0,
        });
        Ok((
            Context(Arc::new(Binding {
                origin: Origin {
                    session: current.id,
                    branch: current.active_branch,
                    workflow: current.workflow,
                    step: step.into(),
                    attempt,
                    child: None,
                    scope_id: uuid::Uuid::new_v4(),
                },
                lease: Arc::downgrade(&lease),
                owner: lease.record.token.clone(),
                node: node.clone(),
            })),
            Guard {
                node,
                registration: None,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contexts_require_ownership_and_child_lifetimes_do_not_retarget() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        assert!(store.approval_context(&s, "work").is_err());
        let owner = store.claim_execution(&s.id, None).unwrap();
        store
            .begin_attempt(&s, "work", "fixture", "fixture")
            .unwrap();
        let (context, parent) = store.approval_context(&s, "work").unwrap();
        let observer = Store::open(root.path()).unwrap();
        assert!(observer.approval_context(&s, "work").is_err());
        let (a, guard) = context.fork(Some("security")).unwrap();
        let (b, sibling) = context.fork(Some("correctness")).unwrap();
        assert!(context.fork(Some("security")).is_err());
        for name in ["", "bad/name", "../outside", "a space"] {
            assert!(context.fork(Some(name)).is_err());
        }
        let old = a.origin().scope_id;
        let (nested, nested_guard) = a.fork(Some("nested")).unwrap();
        let (deep, deep_guard) = nested.fork(Some("deep")).unwrap();
        let (request, request_guard) = deep.fork(None).unwrap();
        assert!(request.fork(None).is_err());
        drop(guard);
        assert!(!a.is_live() && !nested.is_live() && !request.is_live());
        assert!(b.is_live());
        let (replacement, replacement_guard) = context.fork(Some("security")).unwrap();
        assert_ne!(replacement.origin().scope_id, old);
        assert!(replacement.is_live());
        drop(parent);
        assert!(!replacement.is_live() && !b.is_live());
        assert!(b.fork(None).is_err());
        drop((
            sibling,
            replacement_guard,
            nested_guard,
            deep_guard,
            request_guard,
        ));
        store.finish_execution(&s.id, &owner, None).unwrap();
    }
    #[test]
    fn owner_release_revokes_contexts_without_extending_or_reusing_the_lease() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let owner = store.claim_execution(&s.id, None).unwrap();
        store
            .begin_attempt(&s, "work", "fixture", "fixture")
            .unwrap();
        let (old, old_guard) = store.approval_context(&s, "work").unwrap();
        store.finish_execution(&s.id, &owner, None).unwrap();
        assert!(!old.is_live()); // The owner object still holds its OS handles.
        drop(owner);
        let owner = store.claim_execution(&s.id, None).unwrap();
        store
            .begin_attempt(&s, "work", "new fixture", "fixture")
            .unwrap();
        let (current, current_guard) = store.approval_context(&s, "work").unwrap();
        assert!(current.is_live());
        assert!(!old.is_live());
        assert_ne!(old.origin().attempt, current.origin().attempt);
        assert_ne!(old.origin().scope_id, current.origin().scope_id);
        drop((old_guard, current_guard));
        store.finish_execution(&s.id, &owner, None).unwrap();
    }
}
