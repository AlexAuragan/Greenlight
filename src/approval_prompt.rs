//! Human decision protocol and frontend transport, independent of tool execution.
use anyhow::{bail, Context, Result};
use std::{
    io::{self, Write},
    sync::mpsc::Sender,
};
#[path = "human_review.rs"]
mod human_review;
#[path = "approval_router.rs"]
mod router;
#[path = "approval_terminal.rs"]
mod terminal;
pub use router::{Liveness, Router};
#[cfg(all(test, unix))]
pub(crate) use terminal::tests::{run_noninteractive_process, run_pty_process};
pub(crate) use terminal::visible as visible_terminal_text;

/// Explicit request metadata prevents the TUI from guessing which grants
/// are allowed by parsing model/tool-controlled prompt text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalMode {
    Human,
    Tool,
    Persistent,
    ConfirmPersistent,
    ProviderRetry,
    Mcp,
}

impl ApprovalMode {
    pub(crate) fn normalize(self, answer: &str) -> Option<String> {
        let mut keys = answer.trim().chars();
        let key = keys.next()?.to_ascii_lowercase();
        (self.accepts(key) && keys.next().is_none()).then(|| key.to_string())
    }
    pub fn accepts(self, answer: char) -> bool {
        match self {
            Self::Human | Self::ConfirmPersistent | Self::ProviderRetry => {
                matches!(answer, 'y' | 'n')
            }
            Self::Mcp => matches!(answer, 'y' | 's' | 'p' | 'n'),
            Self::Tool => matches!(answer, 'y' | 'a' | 'n'),
            Self::Persistent => matches!(answer, 'y' | 'a' | 's' | 'p' | 'g' | 'n'),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanReviewKind {
    Checkpoint,
    StepResult,
    ChildCheckpoint,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HumanReview {
    pub kind: HumanReviewKind,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: String,
    pub manifest: Option<i64>,
    pub question: String,
    pub documents: Vec<crate::store::Artifact>,
}
#[derive(Clone, Debug)]
pub struct ApprovalPrompt {
    pub origin: Option<crate::approval_context::Origin>,
    pub live: crate::approval_prompt::Liveness,
    pub request_id: uuid::Uuid,
    pub review: Option<HumanReview>,
    pub content: String,
    pub mode: ApprovalMode,
    /// Exact shell command for presentation, not authorization matching.
    pub command: Option<String>,
}

/// A decision addresses one live prompt, including a separate grant confirmation.
#[derive(Clone, Debug)]
pub struct ApprovalReply {
    pub request_id: uuid::Uuid,
    pub answer: String,
}
impl ApprovalPrompt {
    pub fn reply(&self, answer: impl Into<String>) -> ApprovalReply {
        ApprovalReply {
            request_id: self.request_id,
            answer: answer.into(),
        }
    }
}

/// Human decision transport; callers retain tool and workflow authority.
#[derive(Clone)]
pub enum PromptDriver {
    Terminal,
    ScopedTerminal {
        scope: crate::approval_context::Context,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
    Tui {
        requests: Sender<ApprovalPrompt>,
        replies: crate::approval_prompt::Router,
        scope: Option<crate::approval_context::Context>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
}

impl PromptDriver {
    pub(crate) fn context(&self) -> Option<&crate::approval_context::Context> {
        match self {
            Self::ScopedTerminal { scope, .. } => Some(scope),
            Self::Tui { scope, .. } => scope.as_ref(),
            Self::Terminal => None,
        }
    }
    pub(crate) fn ask_with_command(
        &self,
        prompt: &str,
        mode: ApprovalMode,
        command: Option<&str>,
    ) -> Result<String> {
        self.ask_with_review(prompt, mode, command, None)
    }
    pub(crate) fn ask_with_review(
        &self,
        prompt: &str,
        mode: ApprovalMode,
        command: Option<&str>,
        review: Option<HumanReview>,
    ) -> Result<String> {
        let scope = match self {
            Self::Tui { scope, .. } => scope.as_ref(),
            Self::ScopedTerminal { scope, .. } => Some(scope),
            Self::Terminal => None,
        };
        let context = scope.map(|scope| scope.fork(None)).transpose()?;
        let binding = context.as_ref().map(|(context, _)| context.clone());
        let origin = binding.as_ref().map(|context| context.origin().clone());
        if let (Some(origin), Some(review)) = (&origin, &review) {
            if origin.session != review.session
                || origin.branch != review.branch
                || origin.step != review.step
                || origin.attempt != review.attempt
            {
                bail!("Human review does not match its approval context");
            }
        }
        match self {
            Self::Terminal => {
                println!("{prompt}");
                print!("> ");
                io::stdout().flush()?;
                let mut answer = String::new();
                if io::stdin().read_line(&mut answer)? == 0 {
                    bail!("stdin closed; request not authorized");
                }
                Ok(answer.trim().to_string())
            }
            Self::ScopedTerminal { stop, .. } => {
                let binding = binding
                    .as_ref()
                    .context("Missing terminal approval context")?;
                let label = binding.origin().label();
                let mut content = prompt.to_owned();
                if let Some(review) = &review {
                    for document in &review.documents {
                        content.push_str(&format!(
                            "\n--- Saved document: {} ---\n{}\n--- End saved document ---\n",
                            document.name, document.content
                        ));
                    }
                }
                terminal::ask(&label, &content, mode, || {
                    if !binding.is_live() || stop.load(std::sync::atomic::Ordering::SeqCst) {
                        bail!("Approval context expired or execution stopped; no decision was recorded");
                    }
                    Ok(())
                })
            }
            Self::Tui {
                requests,
                replies,
                stop,
                ..
            } => {
                let request_id = uuid::Uuid::new_v4();
                let pending = replies.register(request_id, mode, binding)?;
                requests
                    .send(ApprovalPrompt {
                        origin,
                        live: pending.live.clone(),
                        request_id,
                        review,
                        content: prompt.to_string(),
                        mode,
                        command: command.map(str::to_owned),
                    })
                    .context("TUI approval channel closed")?;
                loop {
                    if context.as_ref().is_some_and(|(scope, _)| !scope.is_live()) {
                        bail!("Approval context expired; no decision was recorded");
                    }
                    if stop.load(std::sync::atomic::Ordering::SeqCst) {
                        bail!("Execution stopped by user while waiting; no approval decision was recorded.");
                    }
                    match pending
                        .receiver
                        .recv_timeout(std::time::Duration::from_millis(50))
                    {
                        Ok(reply) => {
                            if context.as_ref().is_some_and(|(scope, _)| !scope.is_live()) {
                                bail!("Approval context expired; no decision was recorded");
                            }
                            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                                bail!("Execution stopped by user while waiting; no approval decision was recorded.");
                            }
                            if reply.request_id != request_id {
                                continue;
                            }
                            if let Some(answer) = mode.normalize(&reply.answer) {
                                return Ok(answer);
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(error) => {
                            return Err(error).context("TUI approval response channel closed")
                        }
                    }
                }
            }
        }
    }
}

impl PromptDriver {
    /// The caller retains the scope guard; this endpoint owns no execution lease.
    pub(crate) fn scoped(
        &self,
        context: crate::approval_context::Context,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        let mut endpoint = self.clone();
        endpoint.bind_context(Some(context));
        if let Self::Tui { stop: flag, .. } | Self::ScopedTerminal { stop: flag, .. } =
            &mut endpoint
        {
            *flag = stop;
        }
        endpoint
    }
    pub(crate) fn bind_context(&mut self, context: Option<crate::approval_context::Context>) {
        match self {
            Self::Tui { scope, .. } => *scope = context,
            _ => {
                *self = match context {
                    Some(scope) => Self::ScopedTerminal {
                        scope,
                        stop: Default::default(),
                    },
                    None => Self::Terminal,
                };
            }
        }
    }

    pub(crate) fn expire_context(&self) {
        match self {
            Self::Tui {
                scope: Some(context),
                ..
            }
            | Self::ScopedTerminal { scope: context, .. } => context.expire(),
            _ => {}
        }
    }

    /// Concurrent child waits require either addressed TUI mailboxes or a real terminal.
    pub(crate) fn supports_live_decisions(&self) -> bool {
        self.is_tui() || terminal::available()
    }

    pub fn is_tui(&self) -> bool {
        matches!(self, PromptDriver::Tui { .. })
    }

    pub fn ask_review(&mut self, message: &str, review: HumanReview) -> Result<bool> {
        let answer = self.ask_with_review(
            &format!("{message}\n[y] approve / [n] deny (default)"),
            ApprovalMode::Human,
            None,
            Some(review),
        )?;
        Ok(answer.trim().eq_ignore_ascii_case("y"))
    }

    pub fn ask_provider_retry(&self, message: &str) -> Result<bool> {
        let answer = self.ask_with_command(message, ApprovalMode::ProviderRetry, None)?;
        Ok(answer.trim().eq_ignore_ascii_case("y"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addressed_replies_cannot_answer_a_later_prompt_or_an_unavailable_option() {
        use std::{sync::mpsc, time::Duration};
        let (requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        let driver = PromptDriver::Tui {
            requests,
            replies: crate::approval_prompt::Router::new(received),
            scope: None,
            stop: Default::default(),
        };
        let worker = std::thread::spawn(move || {
            let first = driver
                .ask_with_command("First command", ApprovalMode::Tool, Some("cat first"))
                .unwrap();
            let second = driver
                .ask_with_command("Second command", ApprovalMode::Tool, Some("cat second"))
                .unwrap();
            done.send((first, second)).unwrap();
        });
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        answers.send(first.reply(" Y ")).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(first.request_id, second.request_id);
        answers.send(first.reply("a")).unwrap(); // Late/double decision for the first command.
        answers.send(second.reply("p")).unwrap();
        answers.send(second.reply("n\ny")).unwrap(); // Not an option in Tool mode.
        assert!(matches!(
            finished.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        answers.send(second.reply("n")).unwrap();
        assert_eq!(
            finished.recv_timeout(Duration::from_secs(5)).unwrap(),
            ("y".into(), "n".into())
        );
        worker.join().unwrap();
    }

    #[test]
    fn concurrent_prompt_endpoints_cancel_independently_and_cannot_consume_sibling_replies() {
        use std::{sync::mpsc, time::Duration};
        let (requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let first = PromptDriver::Tui {
            requests,
            replies: crate::approval_prompt::Router::new(received),
            scope: None,
            stop: cancel.clone(),
        };
        let mut second = first.clone();
        if let PromptDriver::Tui { stop, .. } = &mut second {
            *stop = Default::default();
        }
        let a = std::thread::spawn(move || {
            first.ask_with_command("Child A", ApprovalMode::Tool, Some("child-a"))
        });
        let b = std::thread::spawn(move || {
            second.ask_with_command("Child B", ApprovalMode::Tool, Some("child-b"))
        });
        let mut questions = [
            prompts.recv_timeout(Duration::from_secs(5)).unwrap(),
            prompts.recv_timeout(Duration::from_secs(5)).unwrap(),
        ];
        questions.sort_by(|a, b| a.command.cmp(&b.command));
        cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(a.join().unwrap().is_err());
        assert!(!questions[0].live.is_pending());
        assert!(questions[1].live.is_pending());
        answers.send(questions[0].reply("y")).unwrap();
        answers.send(questions[1].reply("n")).unwrap();
        assert_eq!(b.join().unwrap().unwrap(), "n");
        assert!(!questions[1].live.is_pending());
    }
}
