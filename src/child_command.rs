//! Static sandbox commands with durable intent/result boundaries; no model-supplied command authority.
use crate::{
    approval_context::Context as ApprovalContext, child_agent::StageKind, engine::Engine,
    parallel_review::Job, store::Session, tools::Tools,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub(crate) const CONTEXT: &str = "Host-owned declared sandbox command stage. This saved context is not a model request; no model may change the configured command.";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Run {
    pub request: String,
    pub command: String,
    pub result: Option<CommandResult>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandResult {
    pub exit_code: i32,
    pub output: String,
}
pub(crate) struct Scope<'a> {
    pub context: ApprovalContext,
    pub stop: Arc<AtomicBool>,
    pub owner: &'a str,
    pub run: &'a str,
    pub started: i64,
}
impl Engine {
    /// A returned success is reused. A confirmed nonzero exit retries only when
    /// explicitly continued. Intent without a result must never silently replay.
    pub(crate) async fn child_command(
        &self,
        s: &Session,
        step: &str,
        parent_model: &str,
        job: &mut Job,
        scope: Scope<'_>,
    ) -> Result<()> {
        if self.cfg.session.max_artifact_bytes < "\n[output truncated by harness]".len() {
            bail!("Configured artifact capacity cannot hold a command output truncation marker; command not started");
        }
        let state = job.agent.as_ref().context("Missing command child state")?;
        if state.kind() != StageKind::Command {
            bail!("Child is not at a command stage");
        }
        if let Some(saved) = &state.command {
            match &saved.result {
                Some(result) if result.exit_code == 0 => return Ok(()),
                Some(_) => {}, // The prior explicit continuation stopped after this known failure.
                None => bail!("Child {} command outcome is uncertain (request {}). It will not be replayed. Inspect the conversation and sandbox recovery state, then use a fresh attempt after resolving uncertainty", job.id, saved.request),
            }
        }
        let command = state
            .source
            .as_ref()
            .and_then(|source| source.steps.get(state.completed.len()))
            .and_then(|stage| stage.command.clone())
            .context("Missing declared child command")?;
        if !scope.context.is_live() || scope.stop.load(Ordering::SeqCst) {
            bail!("Child command scope expired");
        }
        let mut policies = self.tools.policies.clone();
        policies.read = "deny".into();
        policies.write = "deny".into();
        policies.web = "deny".into();
        if policies.shell == "ask" && !self.tools.prompts.is_tui() {
            bail!("Child command permission waits require an attached TUI; CLI requires explicit shell allow/deny policy");
        }
        let mut tools = Tools::scoped_child(
            &self.tools,
            &s.id,
            &scope.context,
            scope.stop.clone(),
            policies,
        )?;
        let exact = command.clone();
        let mut authorization = tokio::task::spawn_blocking(move || {
            let result = tools.permission("shell", &exact);
            (tools, result)
        });
        let (mut tools, authorized) = tokio::select! {
            biased;
            signal=self.review_stopped(s,scope.owner,scope.run,scope.started,&scope.context)=> {
                scope.stop.store(true,Ordering::SeqCst);
                let result=authorization.await?;
                signal?;
                result
            },
            result=&mut authorization=>result?,
        };
        for decision in tools.decisions.drain(..) {
            self.store.event(
                s,
                Some(step),
                "permission.decision",
                &format!("child {} · {decision}", job.id),
            )?;
        }
        if !scope.context.is_live()
            || scope.stop.load(Ordering::SeqCst)
            || self.provider.retry_cancel.load(Ordering::SeqCst)
        {
            bail!(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled
            ));
        }
        authorized?;
        self.validate_pending_retry(s, crate::parallel_review::PURPOSE)?;
        #[cfg(test)]
        let scripted = !self.child_commands.borrow().is_empty();
        #[cfg(not(test))]
        let scripted = false;
        let sandbox = if scripted {
            None
        } else {
            Some(crate::sandbox::Sandbox::open(&self.root)?)
        };
        let request = uuid::Uuid::new_v4().to_string();
        job.agent.as_mut().unwrap().command = Some(Run {
            request: request.clone(),
            command: command.clone(),
            result: None,
        });
        self.save_child_turn(s,step,parent_model,job,"parallel.child-command-requested",json!({"job":job.id,"run":scope.run,"request":request,"command":command,"child_step":job.agent.as_ref().unwrap().source.as_ref().unwrap().step}))?;
        let execution = async {
            #[cfg(test)]
            if let Some(result) = self.child_commands.borrow_mut().pop_front() {
                return result.map_err(anyhow::Error::msg);
            }
            sandbox
                .as_ref()
                .context("Missing child sandbox")?
                .run_stoppable(&command, &scope.stop)
                .await
        };
        tokio::pin!(execution);
        let result = tokio::select! {
            biased;
            signal=self.review_stopped(s,scope.owner,scope.run,scope.started,&scope.context)=> {
                scope.stop.store(true,Ordering::SeqCst);
                let result=execution.await; // Always join owned processes and finish cleanup.
                signal?;
                result
            },
            result=&mut execution=>result,
        };
        let output = match result {
            Ok(output) => output,
            Err(error) => {
                self.store.event(s,Some(step),"parallel.child-command-uncertain",&json!({"job":job.id,"request":request,"error":format!("{error:#}"),"note":"No confirmed result; automatic replay is forbidden"}).to_string())?;
                return Err(
                    if scope.stop.load(Ordering::SeqCst)
                        || self.provider.retry_cancel.load(Ordering::SeqCst)
                    {
                        error.context(crate::provider_failure::Failure::local(
                            crate::provider_failure::Kind::Cancelled,
                        ))
                    } else {
                        error
                    },
                );
            }
        };
        let exit_code = output.status.code().unwrap_or(-1);
        let mut body = format!(
            "exit_code: {exit_code}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let cap = self.cfg.session.max_artifact_bytes.min(24_000);
        if body.len() > cap {
            const MARKER: &str = "\n[output truncated by harness]";
            let mut end = cap.saturating_sub(MARKER.len());
            while !body.is_char_boundary(end) {
                end -= 1;
            }
            body.truncate(end);
            body.push_str(MARKER);
        }
        job.agent.as_mut().unwrap().command.as_mut().unwrap().result = Some(CommandResult {
            exit_code,
            output: body.clone(),
        });
        self.save_child_turn(
            s,
            step,
            parent_model,
            job,
            "parallel.child-command-returned",
            json!({"job":job.id,"request":request,"exit_code":exit_code,"output":body}),
        )?;
        if scope.stop.load(Ordering::SeqCst)
            || self.provider.retry_cancel.load(Ordering::SeqCst)
            || !scope.context.is_live()
        {
            bail!(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled
            ));
        }
        if exit_code != 0 {
            bail!("Child {} command exited {exit_code}. Result saved; explicit continuation retries this command, keeping completed sibling work",job.id);
        }
        Ok(())
    }
}
