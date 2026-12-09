use crate::{
    approvals::{ApprovalStore, Scope},
    config::Permissions,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender},
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentAction {
    pub action: String, // tool | artifact | finish | deviation
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity_title: Option<crate::activity_titles::Title>,
    pub tool: Option<String>,
    pub input: Option<String>,
    pub path: Option<String>,
    pub content: Option<String>,
    pub name: Option<String>,
    pub summary: Option<String>,
    pub deviation_id: Option<String>,
}

pub fn parse_action(text: &str) -> Result<AgentAction> {
    let yaml = crate::action_envelope::yaml(text)?;
    let action: AgentAction =
        serde_yaml::from_str(yaml).context("model output must be a single YAML action")?;
    if !["tool", "artifact", "finish", "deviation"].contains(&action.action.as_str()) {
        if let Some(example) = crate::agent_protocol::tool_example(&action.action) {
            bail!("unknown action {}: this is a tool name, not an action. Syntax example (not a permission grant):\n{example}",action.action);
        }
        bail!(
            "unknown action {}. Valid action names: tool, artifact, deviation, finish",
            action.action
        );
    }
    let required = |field: Option<&str>, name: &str| -> Result<()> {
        if field.is_none_or(|s| s.trim().is_empty()) {
            bail!("{} requires nonempty {name}", action.action);
        }
        Ok(())
    };
    match action.action.as_str() {
        "tool" => {
            required(action.tool.as_deref(), "tool")?;
            match action.tool.as_deref().unwrap() {
                "read" => required(action.path.as_deref(), "path")?,
                "write" => {
                    required(action.path.as_deref(), "path")?;
                    if action.content.is_none() {
                        bail!("write requires content (an empty string is allowed)");
                    }
                }
                "shell" | "web" | "check" | "prepare_check" => required(action.input.as_deref(), "input")?,
                _ => bail!("unknown tool; supported tool names are read, write, shell, web, check, prepare_check"),
            }
        }
        "artifact" => {
            required(action.name.as_deref(), "name")?;
            if action.content.is_none() {
                bail!("artifact requires content (an empty string is allowed)");
            }
        }
        "deviation" => required(action.deviation_id.as_deref(), "deviation_id")?,
        _ => {}
    }
    Ok(action)
}

/// Explicit request metadata prevents the TUI from guessing which grants
/// are allowed by parsing model/tool-controlled prompt text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalMode {
    Human,
    Tool,
    Persistent,
    ConfirmPersistent,
    ProviderRetry,
}

impl ApprovalMode {
    pub fn accepts(self, answer: char) -> bool {
        match self {
            Self::Human | Self::ConfirmPersistent | Self::ProviderRetry => {
                matches!(answer, 'y' | 'n')
            }
            Self::Tool => matches!(answer, 'y' | 'a' | 'n'),
            Self::Persistent => matches!(answer, 'y' | 'a' | 's' | 'p' | 'g' | 'n'),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanReviewKind {
    Checkpoint,
    StepResult,
}
#[derive(Clone, Debug)]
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
    pub live: crate::approval_router::Liveness,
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

/// All human decisions flow through the same harness permission logic.
#[derive(Clone)]
pub enum PromptDriver {
    Terminal,
    Tui {
        requests: Sender<ApprovalPrompt>,
        replies: crate::approval_router::Router,
        scope: Option<crate::approval_context::Context>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    },
}

impl PromptDriver {
    fn ask_with_command(
        &self,
        prompt: &str,
        mode: ApprovalMode,
        command: Option<&str>,
    ) -> Result<String> {
        self.ask_with_review(prompt, mode, command, None)
    }
    fn ask_with_review(
        &self,
        prompt: &str,
        mode: ApprovalMode,
        command: Option<&str>,
        review: Option<HumanReview>,
    ) -> Result<String> {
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
            Self::Tui {
                requests,
                replies,
                scope,
                stop,
            } => {
                let request_id = uuid::Uuid::new_v4();
                let context = scope.as_ref().map(|scope| scope.fork(None)).transpose()?;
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
                let pending = match binding {
                    Some(context) => replies.register_scoped(request_id, mode, Some(context))?,
                    None => replies.register(request_id, mode)?,
                };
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
                            let answer = reply.answer.trim().to_ascii_lowercase();
                            let mut keys = answer.chars();
                            if keys.next().is_some_and(|key| mode.accepts(key))
                                && keys.next().is_none()
                            {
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

pub struct Tools {
    directory: crate::anchored_fs::Dir,
    pub root: PathBuf,
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub policies: Permissions,
    approved: HashSet<String>,
    pub approvals: ApprovalStore,
    pub decisions: Vec<String>,
    pub client: reqwest::Client,
    prompt_driver: PromptDriver,
    prompt_context: Option<String>,
    user_requested: bool,
}
impl Tools {
    pub fn new(root: PathBuf, policies: Permissions) -> Result<Self> {
        let root = root.canonicalize()?;
        let approvals = ApprovalStore::open(&root)?;
        Ok(Self {
            directory: crate::anchored_fs::Dir::open(&root)?,
            root,
            stop: Default::default(),
            policies,
            approved: HashSet::new(),
            approvals,
            decisions: Vec::new(),
            client: reqwest::Client::new(),
            prompt_driver: PromptDriver::Terminal,
            prompt_context: None,
            user_requested: false,
        })
    }
    pub fn use_tui(&mut self, requests: Sender<ApprovalPrompt>, answers: Receiver<ApprovalReply>) {
        self.prompt_driver = PromptDriver::Tui {
            requests,
            replies: crate::approval_router::Router::new(answers),
            scope: None,
            stop: self.stop.clone(),
        };
    }

    pub(crate) fn bind_approval_context(
        &mut self,
        context: Option<crate::approval_context::Context>,
    ) {
        if let PromptDriver::Tui { scope, .. } = &mut self.prompt_driver {
            *scope = context;
        }
    }

    pub(crate) fn expire_approval_context(&self) {
        if let PromptDriver::Tui {
            scope: Some(context),
            ..
        } = &self.prompt_driver
        {
            context.expire();
        }
    }

    pub fn is_tui(&self) -> bool {
        matches!(&self.prompt_driver, PromptDriver::Tui { .. })
    }

    pub fn ask_review(&mut self, message: &str, review: HumanReview) -> Result<bool> {
        let answer = self.prompt_driver.ask_with_review(
            &format!("{message}\n[y] approve / [n] deny (default)"),
            ApprovalMode::Human,
            None,
            Some(review),
        )?;
        Ok(answer.trim().eq_ignore_ascii_case("y"))
    }

    pub fn ask_provider_retry(&self, message: &str) -> Result<bool> {
        let answer =
            self.prompt_driver
                .ask_with_command(message, ApprovalMode::ProviderRetry, None)?;
        Ok(answer.trim().eq_ignore_ascii_case("y"))
    }

    pub fn permission(&mut self, kind: &str, detail: &str) -> Result<()> {
        if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
            bail!("Execution stopped by user before tool authorization/execution");
        }
        if self.user_requested {
            self.decisions.push(format!(
                "{kind}: explicitly authorized by user-requested rerun"
            ));
            return Ok(());
        }
        let policy = match kind {
            "shell" => &self.policies.shell,
            "read" => &self.policies.read,
            "write" => &self.policies.write,
            "web" => &self.policies.web,
            _ => bail!("unknown tool"),
        }
        .clone();
        if policy == "deny" {
            self.decisions
                .push(format!("{kind}: denied by configuration"));
            bail!("{kind} forbidden by policy");
        }
        if policy == "allow" {
            self.decisions
                .push(format!("{kind}: authorized by configuration"));
            return Ok(());
        }
        let process_key = if kind == "shell" {
            format!("shell:{detail}")
        } else {
            kind.to_string()
        };
        if self.approved.contains(&process_key) {
            self.decisions
                .push(format!("{kind}: authorized for this process"));
            return Ok(());
        }
        if let Some(scope) = self.approvals.matched_scope(kind, detail) {
            self.decisions
                .push(format!("{kind}: authorized by {scope:?} whitelist"));
            return Ok(());
        }
        let mut prompt = format!("[approval required: {kind}]\n{detail}\n");
        if let Some(context) = self.prompt_context.take() {
            prompt.push_str(&context);
            prompt.push('\n');
        }
        match kind {
            "shell" => {
                prompt
                    .push_str("Shell is isolated: read-only project, no network, private HOME.\n");
                prompt.push_str("Scope: this exact command (including arguments and operators).\n");
                prompt.push_str("[y] once / [a] this process / [s] this session / [p] this project / [g] globally / [n] deny (default)");
            }
            "write" => {
                prompt.push_str("Scope: ANY native write (not just the shown path).\n");
                prompt.push_str("[y] once / [a] this process / [s] this session / [p] all writes in project / [g] globally / [n] deny (default)");
            }
            _ => prompt.push_str("[y] once / [a] this process / [n] deny (default)"),
        }
        let mode = if matches!(kind, "shell" | "write") {
            ApprovalMode::Persistent
        } else {
            ApprovalMode::Tool
        };
        let answer = self.prompt_driver.ask_with_command(
            &prompt,
            mode,
            (kind == "shell").then_some(detail),
        )?;
        match answer.trim().to_lowercase().as_str() {
            "y" => {
                self.decisions
                    .push(format!("{kind}: approved once — {detail}"));
                Ok(())
            }
            "a" => {
                self.approved.insert(process_key);
                self.decisions
                    .push(format!("{kind}: approved for this process — {detail}"));
                Ok(())
            }
            "s" | "p" | "g" if kind == "shell" || kind == "write" => {
                let scope = if answer.trim().eq_ignore_ascii_case("s") {
                    Scope::Session
                } else if answer.trim().eq_ignore_ascii_case("p") {
                    Scope::Project
                } else {
                    Scope::Global
                };
                let coverage = if kind == "write" {
                    "ALL permitted native writes, not just this file"
                } else {
                    "this exact shell command, including arguments and operators"
                };
                let location = match scope {
                    Scope::Session => {
                        "this session only (all steps and branches, including after restart)".into()
                    }
                    Scope::Project => format!("this project ({})", self.root.display()),
                    Scope::Global => "ALL projects using this user account".into(),
                };
                self.decisions.push(format!(
                    "{kind}: requested {scope:?} grant — confirmation pending"
                ));
                let confirmation = format!("Confirm persistent {kind} grant\nScope: {coverage}\nApplies to: {location}\nRequest: {detail}\nFuture matching requests may run without asking, subject to configured deny policies.\n[y] save grant and allow / [n] cancel grant and deny this request (default)");
                let confirmed = match self.prompt_driver.ask_with_command(
                    &confirmation,
                    ApprovalMode::ConfirmPersistent,
                    (kind == "shell").then_some(detail),
                ) {
                    Ok(answer) => answer,
                    Err(error) => {
                        self.decisions
                            .push(format!("{kind}: confirmation interrupted; no grant saved"));
                        return Err(error);
                    }
                };
                if !confirmed.trim().eq_ignore_ascii_case("y") {
                    self.decisions.push(format!(
                        "{kind}: persistent grant cancelled; request denied"
                    ));
                    bail!("persistent grant cancelled; {kind} was not authorized");
                }
                // Do not run the tool if saving the grant failed.
                if let Err(error) = self.approvals.grant(scope, kind, detail) {
                    self.decisions.push(format!(
                        "{kind}: grant persistence failed; request not authorized"
                    ));
                    return Err(error);
                }
                self.decisions.push(format!(
                    "{kind}: approved in {scope:?} whitelist — {detail}"
                ));
                Ok(())
            }
            "n" => {
                self.decisions
                    .push(format!("{kind}: denied by user — {detail}"));
                bail!("user denied {kind}")
            }
            _ => {
                self.decisions
                    .push(format!("{kind}: no affirmative authorization — {detail}"));
                bail!("{kind} was not authorized")
            }
        }
    }
    fn safe_path(&self, relative: &str) -> Result<PathBuf> {
        let p = Path::new(relative);
        if p.as_os_str().is_empty()
            || p.is_absolute()
            || p.components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            bail!("only paths beneath project root are allowed");
        }
        if crate::paths::is_private_path(p) {
            bail!("agent file access to sensitive internal path is denied");
        }
        let root = self.root.canonicalize()?;
        let candidate = root.join(p);
        let resolved = if candidate.exists() {
            candidate.canonicalize()?
        } else {
            // A dangling final symlink must not be treated as a new file:
            // writing it could create its target outside the checked parent.
            if std::fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.file_type().is_symlink())
            {
                bail!("dangling symlink is not an allowed file target");
            }
            let parent = candidate
                .parent()
                .context("invalid file path")?
                .canonicalize()
                .context("parent directory must exist")?;
            parent.join(candidate.file_name().context("invalid file path")?)
        };
        let relative = resolved
            .strip_prefix(&root)
            .context("path escapes project root via symlink")?;
        // Check the resolved target too, including canonical parents of new
        // files. An innocently named alias cannot expose secrets or state.
        if crate::paths::is_private_path(relative) {
            bail!("agent file access to sensitive internal path is denied");
        }
        Ok(resolved)
    }
    fn check_recipe(&self, input: &str) -> Result<(String, crate::verification_workspace::Recipe)> {
        let (name, expected) = input
            .split_once('@')
            .map_or((input, None), |(name, hash)| (name, Some(hash)));
        let config = crate::config::load_config(&self.root)?;
        let recipe = config.checks.get(name).context(
            "Unknown named check; configure host-owned checks in .greenlight/config.yaml",
        )?;
        if expected.is_some_and(|hash| hash != recipe.fingerprint()) {
            bail!("Named check recipe changed; no authority expansion occurred");
        }
        Ok((name.into(), recipe.clone()))
    }
    pub(crate) async fn prepare_check(
        &mut self,
        input: &str,
        store: &crate::store::Store,
        session: &crate::store::Session,
        step: &str,
        user_requested: bool,
    ) -> Result<String> {
        let (name, recipe) = self.check_recipe(input)?;
        if self.policies.web == "deny" {
            bail!("Dependency downloads forbidden by web policy");
        }
        let root = self.root.clone();
        let stop = self.stop.clone();
        let result = crate::check_dependencies::prepare(crate::verification_workspace::Request { root:&root, store, session, step, name:&name, recipe:&recipe, stop:&stop }, || {
            let preparation = recipe.preparation.as_ref().context("No dependency preparation configured")?;
            let key = format!("dependencies:{}",recipe.fingerprint());
            if !user_requested && !self.approved.contains(&key) {
                let answer = self.prompt_driver.ask_with_command(&format!("[approval required: pinned dependency fetch]\nRecipe: {name}\n{}\nRecipe fingerprint: {}\n[y] once / [a] this exact manifest for this process / [n] deny",preparation.description(),recipe.fingerprint()), ApprovalMode::Tool, None)?;
                match answer.trim().to_lowercase().as_str() { "y"=>{}, "a"=>{ self.approved.insert(key); }, _=>bail!("Dependency fetch declined; no request sent") }
            }
            self.decisions.push(format!("dependencies: {} — {name} · {}",if user_requested {"explicit user request"} else {"approved pinned fetch"},recipe.fingerprint()));
            Ok(())
        }).await;
        if let Err(error) = &result {
            store.event(
                session,
                Some(step),
                "dependency.failed",
                &format!("Recipe fingerprint: {}\n{error:#}", recipe.fingerprint()),
            )?;
        }
        result.with_context(|| {
            format!(
                "Dependency preparation failed.\nRecipe fingerprint: {}\n",
                recipe.fingerprint()
            )
        })
    }
    fn authorize_check(
        &mut self,
        name: &str,
        recipe: &crate::verification_workspace::Recipe,
    ) -> Result<()> {
        if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
            bail!("Check stopped before authorization");
        }
        if let Some(command) = recipe.preparation.as_ref().and_then(|p| p.run.as_deref()) {
            let key = format!("bootstrap:{}", recipe.fingerprint());
            if !self.approved.contains(&key) {
                let answer = self.prompt_driver.ask_with_command(&format!("[approval required: offline dependency installation]\nRecipe: {name}\n{command}\nOnly disposable source/cache writes; /deps read-only; no network, host HOME or host execution.\nRecipe fingerprint: {}\n[y] once / [a] this exact bootstrap for this process / [n] deny",recipe.fingerprint()),ApprovalMode::Tool,Some(command))?;
                match answer.trim().to_lowercase().as_str() {
                    "y" => {}
                    "a" => {
                        self.approved.insert(key);
                    }
                    _ => bail!("Offline dependency installation declined; check not started"),
                }
                self.decisions.push(format!(
                    "bootstrap: approved isolated offline installation — {}",
                    recipe.fingerprint()
                ));
            }
        }
        let key = format!("check:{}", recipe.fingerprint());
        if !self.approved.contains(&key) {
            // Independent profile approval: ordinary shell/write grants do not
            // authorize writable-copy execution, including shell=allow.
            let answer = self.prompt_driver.ask_with_command(
                &format!("[approval required: verification workspace]\n{}\n[y] once / [a] this recipe for this process / [n] deny", recipe.description(name)),
                ApprovalMode::Tool, Some(&recipe.command))?;
            match answer.trim().to_lowercase().as_str() {
                "y" => {}
                "a" => {
                    self.approved.insert(key);
                }
                _ => bail!("Verification workspace declined; check not launched"),
            }
            self.decisions.push(format!(
                "check: authorized isolated profile — {name} · {}",
                recipe.fingerprint()
            ));
        }
        Ok(())
    }
    pub(crate) async fn check(
        &mut self,
        name: &str,
        store: &crate::store::Store,
        session: &crate::store::Session,
        step: &str,
        user_requested: bool,
    ) -> Result<crate::verification_workspace::Receipt> {
        let (name, recipe) = self.check_recipe(name)?;
        if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
            bail!("Check stopped before authorization");
        }
        if self.policies.shell == "deny" {
            bail!("Check execution denied by shell policy");
        }
        let root = self.root.clone();
        let stop = self.stop.clone();
        let receipt = crate::verification_workspace::run(
            crate::verification_workspace::Request {
                root: &root,
                store,
                session,
                step,
                name: &name,
                recipe: &recipe,
                stop: &stop,
            },
            || {
                if user_requested {
                    self.decisions.push(format!(
                        "check: explicitly requested by user — {name} · {}",
                        recipe.fingerprint()
                    ));
                    Ok(())
                } else {
                    self.authorize_check(&name, &recipe)
                }
            },
        )
        .await?;
        store.event(
            session,
            Some(step),
            "verification.diagnostic",
            &receipt.diagnostic,
        )?;
        let report = receipt.report();
        store.event(session, Some(step), "verification.workspace", &report)?;
        let diff = receipt.diff();
        if !receipt.edits.is_empty() && diff.len() <= 100_000 {
            store.add_artifact(
                session,
                step,
                &format!("verification-{}.patch", receipt.id),
                &diff,
            )?;
        }
        Ok(receipt)
    }
    pub async fn shell(&mut self, command: &str) -> Result<String> {
        if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
            bail!("Execution stopped by user before tool authorization/execution");
        }
        let exact_grant = self.approved.contains(&format!("shell:{command}"))
            || self.approvals.matched_scope("shell", command).is_some();
        let inspection = if !self.user_requested
            && !exact_grant
            && self.policies.shell == "ask"
            && self.policies.read == "allow"
            && self.policies.project_inspection.unwrap_or(true)
        {
            crate::project_inspection::parse(&self.root, command)
        } else {
            None
        };
        let view = if let Some(plan) = &inspection {
            self.decisions.push(format!("shell: auto-approved project inspection — {command}; filtered snapshot, no shell expansion"));
            Some(plan.snapshot(&self.root)?)
        } else {
            self.permission("shell", command)?;
            None
        };
        let sandbox = if let Some(view) = &view {
            crate::sandbox::Sandbox::project_inspection(view, &self.root)?
        } else {
            crate::sandbox::Sandbox::open(&self.root)?
        };
        let (output, pipeline_summary) =
            if let Some(plan) = inspection.as_ref().filter(|p| p.is_pipeline()) {
                let result = sandbox.inspect_pipeline(plan, &self.stop).await?;
                (result.output, Some(result.summary))
            } else {
                let output = if let Some(plan) = &inspection {
                    sandbox.inspect_stoppable(plan, &self.stop).await?
                } else {
                    sandbox.run_stoppable(command, &self.stop).await?
                };
                (output, None)
            };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut result = format!(
            "exit_code: {}\nstdout:\n{}\nstderr:\n{}",
            output.status.code().unwrap_or(-1),
            stdout,
            stderr
        );
        if result.len() > 24_000 {
            let cut = result
                .char_indices()
                .take_while(|(i, _)| *i <= 24_000)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(0);
            result.truncate(cut);
            result.push_str("\n[output truncated by harness]");
        }
        if let Some(summary) = pipeline_summary {
            result.push('\n');
            result.push_str(&summary);
        }
        if inspection.is_some() {
            result.push_str("\n[Project inspection: filtered private snapshot; sensitive/generated paths and symlinks excluded. Supported argv only; no shell expansion. Files may have changed since capture.]\n");
        }
        Ok(result)
    }
    #[cfg(test)]
    pub async fn call(&mut self, action: &AgentAction) -> Result<String> {
        self.call_inner(action, None).await
    }
    pub async fn call_journaled(
        &mut self,
        action: &AgentAction,
        store: &crate::store::Store,
        session: &crate::store::Session,
        step: &str,
    ) -> Result<String> {
        self.call_inner(action, Some((store, session, step))).await
    }
    /// Only for an explicit rerun of an immutable recorded call, never model output.
    pub async fn call_user_requested(
        &mut self,
        action: &AgentAction,
        store: &crate::store::Store,
        session: &crate::store::Session,
        step: &str,
    ) -> Result<String> {
        self.user_requested = true;
        let result = self.call_journaled(action, store, session, step).await;
        self.user_requested = false;
        result
    }
    async fn call_inner(
        &mut self,
        action: &AgentAction,
        journal: Option<(&crate::store::Store, &crate::store::Session, &str)>,
    ) -> Result<String> {
        let tool = action.tool.as_deref().context("missing tool")?;
        match tool {
            "prepare_check" => {
                let (store, session, step) = journal
                    .context("Dependency preparation requires journaled session ownership")?;
                self.prepare_check(
                    action
                        .input
                        .as_deref()
                        .context("prepare_check input requires recipe name")?,
                    store,
                    session,
                    step,
                    self.user_requested,
                )
                .await
            }
            "check" => {
                let (store, session, step) =
                    journal.context("Named checks require a journaled workflow/session")?;
                let receipt = self
                    .check(
                        action
                            .input
                            .as_deref()
                            .context("check input requires a recipe name")?,
                        store,
                        session,
                        step,
                        self.user_requested,
                    )
                    .await?;
                Ok(receipt.report())
            }
            "shell" => {
                self.shell(action.input.as_deref().context("shell input is required")?)
                    .await
            }
            "read" => {
                let path = action.path.as_deref().context("read path required")?;
                self.permission("read", path)?;
                let file = if matches!(path, "." | "./") {
                    self.root.canonicalize()?
                } else {
                    self.safe_path(path.strip_prefix("./").unwrap_or(path))?
                };
                let relative = file
                    .strip_prefix(&self.root)
                    .context("read escapes project root")?;
                if self.directory.open_dir(relative).is_ok() {
                    return crate::file_discovery::list_anchored(
                        &self.directory,
                        relative,
                        action.input.as_deref(),
                    );
                }
                if action
                    .input
                    .as_ref()
                    .is_some_and(|filter| !filter.is_empty())
                {
                    bail!("read input filters apply to directories, not file contents");
                }
                self.directory.read_string(relative, 100_000)
                    .with_context(||format!("Could not read {path:?}; read only supports regular UTF-8 files up to 100KB; use read path: . to discover project files"))
            }

            "write" => {
                let path = action.path.as_deref().context("write path required")?;
                let content = action
                    .content
                    .as_deref()
                    .context("write content required")?;
                let file = self.safe_path(path)?;
                if content.len() > 100_000 {
                    bail!("write exceeds 100KB limit");
                }
                let root = self.root.canonicalize()?;
                let relative = file
                    .strip_prefix(&root)?
                    .to_str()
                    .context("non-UTF-8 write path")?;
                let before = crate::restore::snapshot(&root, relative)?;
                if before.as_deref() == Some(content) {
                    return Ok(format!("unchanged {path}"));
                }
                let preview = crate::changes::unified(path, before.as_deref(), content);
                if !self.is_tui() {
                    println!("\n[proposed write: {path}]\n{preview}");
                }
                self.prompt_context = Some(format!("[proposed write: {path}]\n{preview}"));
                let approval =
                    self.permission("write", &format!("path: {path}\nbytes: {}", content.len()));
                self.prompt_context = None;
                approval?;
                // Recheck to avoid overwriting changes made while approval was pending.
                let current = crate::restore::snapshot(&root, relative)?;
                if current != before {
                    bail!("file changed during write approval; edit not applied");
                }
                let (store, session, step) =
                    journal.context("native writes require a durable session journal")?;
                store.apply_native_write(
                    &root,
                    session,
                    step,
                    relative,
                    before.as_deref(),
                    content,
                )?;
                Ok(format!("wrote {path} ({} bytes)", content.len()))
            }
            "web" => {
                let query = action.input.as_deref().context("web query required")?;
                self.permission("web", query)?;
                let key = std::env::var("BRAVE_SEARCH_API_KEY")
                    .context("set BRAVE_SEARCH_API_KEY for web search")?;
                let (status, body) = tokio::select! {
                    biased;
                    _ = crate::provider_failure::cancelled(&self.stop) => {
                        bail!("Web request stopped by user; remote processing may have started.");
                    }
                    result = async {
                        let response = self
                            .client
                            .get("https://api.search.brave.com/res/v1/web/search")
                            .header("X-Subscription-Token", key)
                            .query(&[("q", query), ("count", "5")])
                            .send()
                            .await?;
                        let status = response.status();
                        let body = response.text().await?;
                        Ok::<_, anyhow::Error>((status, body))
                    } => result?,
                };
                if !status.is_success() {
                    bail!("search HTTP {status}: {body}");
                }
                let value: serde_json::Value = serde_json::from_str(&body)?;
                let results = value["web"]["results"]
                    .as_array()
                    .context("web results missing")?;
                let text = results
                    .iter()
                    .map(|item| {
                        format!(
                            "{}\n{}\n{}",
                            item["title"].as_str().unwrap_or(""),
                            item["url"].as_str().unwrap_or(""),
                            item["description"].as_str().unwrap_or("")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                Ok(text)
            }
            _ => bail!("unknown tool {tool}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_or_invalid_permission_answers_are_not_recorded_as_explicit_denials() {
        for answer in ["", "invalid", "n"] {
            let root = tempfile::tempdir().unwrap();
            let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
            tools.policies.read = "ask".into();
            tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
            let (requests, prompts) = std::sync::mpsc::channel();
            let (answers, responses) = std::sync::mpsc::channel();
            tools.use_tui(requests, responses);
            let worker = std::thread::spawn(move || {
                let result = tools.permission("read", "file.txt");
                (result, tools)
            });
            let prompt = prompts
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            answers.send(prompt.reply(answer)).unwrap();
            drop(answers);
            let (result, tools) = worker.join().unwrap();
            assert!(result.is_err());
            assert_eq!(
                tools.decisions.iter().any(|d| d.contains("denied by user")),
                answer == "n"
            );
        }
    }

    #[tokio::test]
    async fn oversized_preimages_fail_before_write_approval_or_mutation() {
        let root = tempfile::tempdir().unwrap();
        let file = std::fs::File::create(root.path().join("large.txt")).unwrap();
        file.set_len(1024 * 1024 * 1024).unwrap();
        let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
        let action =
            parse_action("action: tool\ntool: write\npath: large.txt\ncontent: replacement\n")
                .unwrap();
        let error = tools.call(&action).await.unwrap_err();
        assert!(error.to_string().contains("20 MiB"));
        assert!(tools.decisions.is_empty());
        assert_eq!(file.metadata().unwrap().len(), 1024 * 1024 * 1024);
    }

    #[test]
    fn closed_terminal_input_is_not_a_human_denial() {
        const MARKER: &str = "GREENLIGHT_TEST_CLOSED_APPROVAL_INPUT";
        if std::env::var_os(MARKER).is_some() {
            let error = PromptDriver::Terminal
                .ask_with_command("fixture", ApprovalMode::Tool, None)
                .unwrap_err();
            assert!(error.to_string().contains("stdin closed"));
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tools::tests::closed_terminal_input_is_not_a_human_denial",
            ])
            .env(MARKER, "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn addressed_replies_cannot_answer_a_later_prompt_or_an_unavailable_option() {
        use std::{sync::mpsc, time::Duration};
        let (requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        let driver = PromptDriver::Tui {
            requests,
            replies: crate::approval_router::Router::new(received),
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
        answers.send(first.reply("y")).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(first.request_id, second.request_id);
        answers.send(first.reply("a")).unwrap(); // Late/double decision for the first command.
        answers.send(second.reply("p")).unwrap(); // Not an option in Tool mode.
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
            replies: crate::approval_router::Router::new(received),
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

    #[test]
    fn expired_child_context_refuses_matching_reply_without_grant_or_denial() {
        use std::{sync::mpsc, time::Duration};
        let root = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let owner = store.claim_execution(&s.id, None).unwrap();
        store
            .begin_attempt(&s, "work", "fixture", "fixture")
            .unwrap();
        let (parent, parent_guard) = store.approval_context(&s, "work").unwrap();
        let (child, child_guard) = parent.fork(Some("security")).unwrap();
        let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
        tools.policies.read = "ask".into();
        let (requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        tools.use_tui(requests, received);
        tools.bind_approval_context(Some(child));
        let mismatched = HumanReview {
            kind: HumanReviewKind::Checkpoint,
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: "work".into(),
            attempt: "different-attempt".into(),
            manifest: None,
            question: "Mismatch".into(),
            documents: vec![],
        };
        assert!(tools.ask_review("Mismatch", mismatched).is_err());
        assert!(prompts.try_recv().is_err());
        let worker = std::thread::spawn(move || {
            let result = tools.permission("read", "README.md");
            (result, tools)
        });
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let origin = prompt.origin.as_ref().unwrap();
        assert_eq!(origin.child.as_deref(), Some("security"));
        assert_eq!(origin.session, s.id);
        assert_eq!(origin.branch, s.active_branch);
        assert_eq!(origin.step, "work");
        drop(child_guard);
        assert!(!prompt.live.is_pending());
        assert!(parent.is_live());
        answers.send(prompt.reply("y")).unwrap();
        let (result, tools) = worker.join().unwrap();
        assert!(result.unwrap_err().to_string().contains("context expired"));
        assert!(tools.decisions.is_empty());
        drop(parent_guard);
        store.finish_execution(&s.id, &owner, None).unwrap();
    }

    #[test]
    fn original_request_reply_cannot_confirm_a_persistent_grant() {
        use std::{sync::mpsc, time::Duration};
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
        tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
        let (requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let (done, finished) = mpsc::channel();
        tools.use_tui(requests, received);
        let worker = std::thread::spawn(move || {
            done.send(tools.permission("write", "path: fixture").is_ok())
                .unwrap();
        });
        let original = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        answers.send(original.reply("p")).unwrap();
        let confirmation = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(confirmation.mode, ApprovalMode::ConfirmPersistent);
        assert_ne!(original.request_id, confirmation.request_id);
        answers.send(original.reply("y")).unwrap();
        assert!(matches!(
            finished.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(ApprovalStore::isolated(root.path())
            .unwrap()
            .matched_scope("write", "")
            .is_none());
        answers.send(confirmation.reply("n")).unwrap();
        assert!(!finished.recv_timeout(Duration::from_secs(5)).unwrap());
        worker.join().unwrap();
        assert!(ApprovalStore::isolated(root.path())
            .unwrap()
            .matched_scope("write", "")
            .is_none());
    }

    #[test]
    fn persistent_grants_require_a_separate_confirmation() {
        for scope in ['s', 'p', 'g'] {
            for confirmed in [true, false] {
                let root = tempfile::tempdir().unwrap();
                let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
                tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
                tools
                    .approvals
                    .bind_session("00000000-0000-0000-0000-000000000001")
                    .unwrap();
                let (prompt_tx, prompts) = std::sync::mpsc::channel();
                let (answers, answer_rx) = std::sync::mpsc::channel();
                tools.use_tui(prompt_tx, answer_rx);
                let worker = std::thread::spawn(move || {
                    let result = tools.permission("write", "path: file.txt");
                    (result, tools)
                });
                let prompt = prompts
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                assert_eq!(prompt.mode, ApprovalMode::Persistent);
                answers.send(prompt.reply(scope.to_string())).unwrap();
                let question = prompts
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                assert_eq!(question.mode, ApprovalMode::ConfirmPersistent);
                assert!(question.content.contains("ALL permitted native writes"));
                assert!(question.content.contains(if scope == 'g' {
                    "ALL projects"
                } else if scope == 's' {
                    "this session only"
                } else {
                    "this project"
                }));
                assert!(ApprovalStore::isolated(root.path())
                    .unwrap()
                    .matched_scope("write", "")
                    .is_none());
                answers
                    .send(question.reply(if confirmed { "y" } else { "n" }))
                    .unwrap();
                let (result, tools) = worker.join().unwrap();
                assert_eq!(result.is_ok(), confirmed);
                assert_eq!(
                    tools.approvals.matched_scope("write", "").is_some(),
                    confirmed
                );
            }
        }
    }

    #[test]
    fn saved_session_permissions_obey_deny_and_do_not_follow_session_switches() {
        let root = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
        tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
        tools.approvals.bind_session(&id).unwrap();
        tools
            .approvals
            .grant(Scope::Session, "shell", "fixture-command")
            .unwrap();
        tools.approvals.grant(Scope::Session, "write", "").unwrap();
        // Reopen like a fresh TUI worker or CLI resume; do not inherit process grants.
        tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
        tools.approvals.bind_session(&id).unwrap();
        let (requests, prompts) = std::sync::mpsc::channel();
        let (answers, responses) = std::sync::mpsc::channel();
        tools.use_tui(requests, responses);
        tools.permission("shell", "fixture-command").unwrap();
        tools.permission("write", "another.txt").unwrap();
        assert!(prompts.try_recv().is_err());
        assert!(tools.decisions.last().unwrap().contains("Session"));
        tools.policies.shell = "deny".into();
        assert!(tools.permission("shell", "fixture-command").is_err());
        tools.policies.shell = "ask".into();
        tools
            .approvals
            .bind_session(&uuid::Uuid::new_v4().to_string())
            .unwrap();
        let worker = std::thread::spawn(move || tools.permission("shell", "fixture-command"));
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(prompt.mode, ApprovalMode::Persistent);
        answers.send(prompt.reply("n")).unwrap();
        assert!(worker.join().unwrap().is_err());
    }

    #[test]
    fn disconnected_confirmation_never_saves_a_grant() {
        for choice in ['s', 'p'] {
            let root = tempfile::tempdir().unwrap();
            let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
            tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
            let id = uuid::Uuid::new_v4().to_string();
            tools.approvals.bind_session(&id).unwrap();
            let (prompt_tx, prompts) = std::sync::mpsc::channel();
            let (answers, answer_rx) = std::sync::mpsc::channel();
            tools.use_tui(prompt_tx, answer_rx);
            let worker = std::thread::spawn(move || tools.permission("shell", "cargo test"));
            let prompt = prompts
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            answers.send(prompt.reply(choice.to_string())).unwrap();
            let confirmation = prompts
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            assert!(confirmation.content.contains("this exact shell command"));
            drop(answers);
            assert!(worker.join().unwrap().is_err());
            let mut saved = ApprovalStore::isolated(root.path()).unwrap();
            saved.bind_session(&id).unwrap();
            assert!(saved.matched_scope("shell", "cargo test").is_none());
            assert!(!root.path().join("session-approvals").exists());
        }
    }
    #[test]
    fn failed_grant_save_does_not_authorize_the_request() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(root.path().into(), Permissions::default()).unwrap();
        tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
        let (pt, prompts) = std::sync::mpsc::channel();
        let (answers, rx) = std::sync::mpsc::channel();
        tools.use_tui(pt, rx);
        let worker = std::thread::spawn(move || {
            let result = tools.permission("write", "path: file.txt");
            (result, tools)
        });
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        answers.send(prompt.reply("p")).unwrap();
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        std::fs::create_dir(root.path().join("project-grants.yaml")).unwrap();
        answers.send(prompt.reply("y")).unwrap();
        let (result, tools) = worker.join().unwrap();
        assert!(result.is_err());
        assert!(tools.approvals.matched_scope("write", "").is_none());
        assert!(tools
            .decisions
            .iter()
            .any(|d| d.contains("request not authorized")));
    }
    #[tokio::test]
    async fn native_tool_writes_are_journaled_before_returning() {
        let root = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "edit").unwrap();
        let policies = Permissions {
            write: "allow".into(),
            ..Default::default()
        };
        let mut tools = Tools::new(root.path().to_path_buf(), policies).unwrap();
        let action =
            parse_action("action: tool\ntool: write\npath: file.txt\ncontent: new contents")
                .unwrap();
        tools
            .call_journaled(&action, &store, &session, "edit")
            .await
            .unwrap();
        let changes = store.changes(&session).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].before, None);
        assert_eq!(changes[0].after, "new contents");
        store.ensure_no_pending_writes().unwrap();
        tools
            .call_journaled(&action, &store, &session, "edit")
            .await
            .unwrap();
        assert_eq!(store.changes(&session).unwrap().len(), 1);
        tools.policies.write = "deny".into();
        let denied =
            parse_action("action: tool\ntool: write\npath: file.txt\ncontent: forbidden").unwrap();
        assert!(tools
            .call_journaled(&denied, &store, &session, "edit")
            .await
            .is_err());
        assert_eq!(
            std::fs::read_to_string(root.path().join("file.txt")).unwrap(),
            "new contents"
        );
        assert_eq!(store.changes(&session).unwrap().len(), 1);
        store.ensure_no_pending_writes().unwrap();
    }
    #[test]
    fn tui_permission_decision_uses_the_same_policy() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        let (question_tx, question_rx) = std::sync::mpsc::channel();
        let (answer_tx, answer_rx) = std::sync::mpsc::channel();
        tools.use_tui(question_tx, answer_rx);
        let worker = std::thread::spawn(move || tools.permission("web", "example query"));
        let prompt = question_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(prompt.content.contains("[approval required: web]"));
        assert_eq!(prompt.mode, ApprovalMode::Tool);
        answer_tx.send(prompt.reply("n")).unwrap();
        assert!(worker.join().unwrap().is_err());
    }

    #[test]
    fn shell_command_metadata_survives_initial_and_persistent_confirmation() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        tools.approvals = ApprovalStore::isolated(root.path()).unwrap();
        let command = "ls -la ./src | head -50\nprintf 'second line'";
        let (question_tx, question_rx) = std::sync::mpsc::channel();
        let (answer_tx, answer_rx) = std::sync::mpsc::channel();
        tools.use_tui(question_tx, answer_rx);
        let worker = std::thread::spawn(move || tools.permission("shell", command));
        let prompt = question_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert_eq!(prompt.command.as_deref(), Some(command));
        assert_eq!(prompt.mode, ApprovalMode::Persistent);
        answer_tx.send(prompt.reply("p")).unwrap();
        let confirmation = question_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert_eq!(confirmation.command.as_deref(), Some(command));
        assert_eq!(confirmation.mode, ApprovalMode::ConfirmPersistent);
        answer_tx.send(confirmation.reply("n")).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert!(ApprovalStore::isolated(root.path())
            .unwrap()
            .matched_scope("shell", command)
            .is_none());
    }

    #[test]
    fn typed_approval_modes_restrict_persistent_choices() {
        assert!(ApprovalMode::Persistent.accepts('g'));
        assert!(!ApprovalMode::Tool.accepts('g'));
        assert!(!ApprovalMode::Human.accepts('a'));
        assert!(ApprovalMode::Human.accepts('n'));
    }

    #[test]
    fn parse_yaml_action() {
        let a = parse_action("```yaml\naction: finish\nsummary: Done\n```").unwrap();
        assert_eq!(a.summary.as_deref(), Some("Done"));
    }
    #[test]
    fn reject_invalid_action() {
        assert!(parse_action("action: break_everything").is_err());
    }
    #[test]
    fn reject_path_traversal() {
        let d = tempfile::tempdir().unwrap();
        let tools = Tools::new(d.path().to_path_buf(), Permissions::default()).unwrap();
        assert!(tools.safe_path("../secret").is_err());
        assert!(tools.safe_path(".greenlight/state/history.db").is_err());
        assert!(tools.safe_path(".stepwright/state/history.db").is_err());
    }

    #[test]
    fn project_settings_and_credentials_are_inaccessible_even_through_aliases() {
        let root = tempfile::tempdir().unwrap();
        crate::project::init(root.path()).unwrap();
        let tools = Tools::new(root.path().to_owned(), Permissions::default()).unwrap();
        for path in [
            ".greenlight/config.yaml",
            ".greenlight/.env",
            ".greenlight/.env.local",
            "greenlight.yaml",
            "stepwright.yaml",
            "src/.env.production",
        ] {
            assert!(tools.safe_path(path).is_err(), "{path}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                root.path().join(".greenlight/config.yaml"),
                root.path().join("alias.yaml"),
            )
            .unwrap();
            assert!(tools.safe_path("alias.yaml").is_err());
        }
        assert!(tools.safe_path(".greenlight/instructions.md").is_ok());
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn sensitive_symlink_targets_are_denied_for_reads_and_writes() {
        use std::{fs, os::unix::fs::symlink};
        let root = tempfile::tempdir().unwrap();
        let policies = Permissions {
            write: "allow".into(),
            ..Default::default()
        };
        let mut tools = Tools::new(root.path().to_path_buf(), policies).unwrap();
        fs::write(root.path().join(".env"), "fixture secret").unwrap();
        fs::create_dir(root.path().join(".git")).unwrap();
        symlink(".env", root.path().join("notes.txt")).unwrap();
        symlink(".git", root.path().join("metadata")).unwrap();
        symlink(".greenlight/state", root.path().join("runtime")).unwrap();
        for path in ["notes.txt", "metadata/config", "runtime/approvals.yaml"] {
            for tool in ["read", "write"] {
                let action = parse_action(&format!(
                    "action: tool\ntool: {tool}\npath: {path}\ncontent: replacement"
                ))
                .unwrap();
                assert!(tools.call(&action).await.is_err(), "{tool} allowed {path}");
            }
        }
        assert_eq!(
            fs::read_to_string(root.path().join(".env")).unwrap(),
            "fixture secret"
        );
        assert!(!root.path().join(".git/config").exists());
        assert!(!root
            .path()
            .join(".greenlight/state/approvals.yaml")
            .exists());
    }

    #[cfg(unix)]
    #[test]
    fn safe_paths_preserve_normal_symlinks_but_reject_dangling_targets() {
        use std::{fs, os::unix::fs::symlink};
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let tools = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        fs::create_dir(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/file.txt"), "source").unwrap();
        symlink("src", root.path().join("alias")).unwrap();
        symlink(outside.path().join("new.txt"), root.path().join("dangling")).unwrap();
        assert_eq!(
            tools.safe_path("alias/file.txt").unwrap(),
            root.path().join("src/file.txt")
        );
        assert_eq!(
            tools.safe_path("alias/new.txt").unwrap(),
            root.path().join("src/new.txt")
        );
        assert!(tools.safe_path("dangling").is_err());
        assert!(tools.safe_path("").is_err());
    }
    #[test]
    fn deny_policy_overrides_persistent_approval() {
        let d = tempfile::tempdir().unwrap();
        let policy = Permissions {
            shell: "deny".into(),
            ..Default::default()
        };
        let mut tools = Tools::new(d.path().to_path_buf(), policy).unwrap();
        tools
            .approvals
            .grant(Scope::Project, "shell", "ls")
            .unwrap();
        assert!(tools.permission("shell", "ls").is_err());
    }
    #[test]
    fn project_grants_skip_interactive_permission_prompts() {
        let d = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(d.path().to_path_buf(), Permissions::default()).unwrap();
        tools
            .approvals
            .grant(Scope::Project, "shell", "ls -la")
            .unwrap();
        tools.approvals.grant(Scope::Project, "write", "").unwrap();
        assert!(tools.permission("shell", "ls -la").is_ok());
        assert!(tools.permission("write", "path: calculator.py").is_ok());
        assert_eq!(tools.decisions.len(), 2);
        assert!(tools.decisions[0].contains("Project whitelist"));
        assert!(tools.decisions[1].contains("Project whitelist"));
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    #[tokio::test]
    async fn directory_reads_use_read_permissions_and_keep_file_write_guards() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("notes.txt"), "file body").unwrap();
        let mut tools = Tools::new(
            root.path().to_owned(),
            Permissions {
                shell: "deny".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let list = parse_action("action: tool\ntool: read\npath: .\ninput: notes").unwrap();
        let text = tools.call(&list).await.unwrap();
        assert!(text.contains("notes.txt"));
        assert!(!text.contains("file body"));
        assert!(
            tools.safe_path(".").is_err(),
            "writes must still reject the root"
        );
        assert!(tools
            .call(&parse_action("action: tool\ntool: read\npath: ./notes.txt").unwrap())
            .await
            .unwrap()
            .contains("file body"));
        assert_eq!(
            tools
                .call(
                    &parse_action("action: tool\ntool: read\npath: notes.txt\ninput: ''").unwrap()
                )
                .await
                .unwrap(),
            "file body"
        );
        let large = std::fs::File::create(root.path().join("large.txt")).unwrap();
        large.set_len(1024 * 1024 * 1024).unwrap();
        assert!(tools
            .call(&parse_action("action: tool\ntool: read\npath: large.txt").unwrap())
            .await
            .unwrap_err()
            .to_string()
            .contains("100KB"));
        tools.policies.read = "deny".into();
        assert!(
            format!("{:#}", tools.call(&list).await.unwrap_err()).contains("forbidden by policy")
        );
        assert!(!tools.decisions.iter().any(|d| d.starts_with("shell:")));
    }
}

#[cfg(test)]
mod project_read_scope_tests {
    use super::*;
    #[tokio::test]
    async fn allowed_reads_cannot_cross_the_selected_project_boundary() {
        let project = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join(".greenlight")).unwrap();
        std::fs::create_dir(other.path().join(".greenlight")).unwrap();
        std::fs::write(project.path().join("inside.txt"), "PROJECT_CONTENT").unwrap();
        std::fs::write(other.path().join("outside.txt"), "OUTSIDE_CONTENT").unwrap();
        let mut tools = Tools::new(project.path().to_owned(), Permissions::default()).unwrap();
        let request = |path: &str| {
            parse_action(
                &serde_json::json!({"action":"tool","tool":"read","path":path}).to_string(),
            )
            .unwrap()
        };
        assert_eq!(
            tools.call(&request("inside.txt")).await.unwrap(),
            "PROJECT_CONTENT"
        );
        assert!(tools
            .call(&request("."))
            .await
            .unwrap()
            .contains("inside.txt"));
        let traversal = format!(
            "../{}/outside.txt",
            other.path().file_name().unwrap().to_str().unwrap()
        );
        for path in [
            other.path().join("outside.txt").to_str().unwrap(),
            traversal.as_str(),
        ] {
            assert!(
                format!("{:#}", tools.call(&request(path)).await.unwrap_err())
                    .contains("project root")
            );
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                other.path().join("outside.txt"),
                project.path().join("outside-link.txt"),
            )
            .unwrap();
            std::os::unix::fs::symlink(other.path(), project.path().join("outside-dir")).unwrap();
            for path in ["outside-link.txt", "outside-dir", "outside-dir/outside.txt"] {
                assert!(
                    format!("{:#}", tools.call(&request(path)).await.unwrap_err())
                        .contains("project root")
                );
            }
            let listing = tools.call(&request(".")).await.unwrap();
            assert!(!listing.contains("outside-link") && !listing.contains("outside-dir"));
        }
    }
}

#[cfg(test)]
mod stop_tests {
    use super::*;
    #[test]
    fn dependency_fetch_install_and_check_grants_are_independent() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(
            root.path().to_path_buf(),
            Permissions {
                shell: "allow".into(),
                web: "allow".into(),
                ..Permissions::default()
            },
        )
        .unwrap();
        let recipe = crate::verification_workspace::Recipe {
            command: "check".into(),
            requires: vec![],
            git: false,
            preparation: Some(crate::check_dependencies::Preparation {
                artifacts: vec![],
                run: Some("offline setup".into()),
            }),
        };
        tools
            .approved
            .insert(format!("dependencies:{}", recipe.fingerprint()));
        tools.approved.insert("web".into());
        let (requests, prompts) = std::sync::mpsc::channel();
        let (answers, responses) = std::sync::mpsc::channel();
        tools.use_tui(requests, responses);
        let worker = std::thread::spawn(move || {
            assert!(tools.authorize_check("tests", &recipe).is_err());
            // The installation process grant survived, but did not authorize
            // the separately declined check. Only check approval is asked now.
            tools.authorize_check("tests", &recipe).unwrap();
            let mut changed = recipe;
            changed.preparation.as_mut().unwrap().run = Some("changed setup".into());
            assert!(tools.authorize_check("tests", &changed).is_err());
        });
        let install = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(install.content.contains("offline dependency installation"));
        answers.send(install.reply("a")).unwrap();
        let check = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(check.content.contains("verification workspace"));
        answers.send(check.reply("n")).unwrap();
        let check = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(check.content.contains("verification workspace"));
        answers.send(check.reply("y")).unwrap();
        let changed = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(changed.content.contains("changed setup"));
        answers.send(changed.reply("n")).unwrap();
        worker.join().unwrap();
    }
    #[test]
    fn dependency_fetch_does_not_inherit_web_allow_and_denial_keeps_replay_fingerprint() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().to_path_buf();
        std::fs::write(path.join("greenlight.yaml"),format!("provider:\n  model: unused\nchecks:\n  tests:\n    command: true\n    preparation:\n      artifacts:\n        - name: pinned.bin\n          url: https://artifacts.example.com/pinned.bin\n          sha256: '{}'\n", "0".repeat(64))).unwrap();
        let (requests, prompts) = std::sync::mpsc::channel();
        let (answers, responses) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let store = crate::store::Store::open(&path).unwrap();
                let session = store.create("demo", "deps", "verify").unwrap();
                let owner = store
                    .claim_tool_execution(&session.id, &session.active_branch)
                    .unwrap();
                let mut tools = Tools::new(
                    path.clone(),
                    Permissions {
                        web: "allow".into(),
                        ..Permissions::default()
                    },
                )
                .unwrap();
                tools.approved.insert("web".into());
                tools.use_tui(requests, responses);
                let fingerprint =
                    crate::config::load_config(&path).unwrap().checks["tests"].fingerprint();
                let error = tools
                    .prepare_check("tests", &store, &session, "verify", false)
                    .await
                    .unwrap_err();
                let body = format!("{error:#}");
                assert_eq!(
                    body.lines()
                        .find_map(|line| line.strip_prefix("Recipe fingerprint: ")),
                    Some(fingerprint.as_str())
                );
                assert!(!store
                    .history(&session)
                    .unwrap()
                    .iter()
                    .any(|e| e.2 == "dependency.download"));
                store
                    .finish_execution(&session.id, &owner, Some(&error))
                    .unwrap();
            });
        });
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(prompt.content.contains("pinned dependency fetch"));
        assert!(prompt
            .content
            .contains("https://artifacts.example.com/pinned.bin"));
        answers.send(prompt.reply("n")).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn check_profile_grants_are_separate_from_shell_and_bound_to_recipe_authority() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(
            root.path().to_path_buf(),
            Permissions {
                shell: "allow".into(),
                ..Permissions::default()
            },
        )
        .unwrap();
        tools.approved.insert("shell:fixture".into());
        let (requests, prompts) = std::sync::mpsc::channel();
        let (answers, responses) = std::sync::mpsc::channel();
        tools.use_tui(requests, responses);
        let worker = std::thread::spawn(move || {
            let mut recipe = crate::verification_workspace::Recipe {
                command: "fixture".into(),
                requires: vec![],
                git: false,
                preparation: None,
            };
            tools.authorize_check("tests", &recipe).unwrap();
            tools.authorize_check("tests", &recipe).unwrap(); // exact recipe process grant
            recipe.git = true;
            assert!(tools.authorize_check("tests", &recipe).is_err());
        });
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert_eq!(prompt.mode, ApprovalMode::Tool);
        assert!(prompt.content.contains("disposable writable"));
        answers.send(prompt.reply("a")).unwrap();
        let changed = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(changed.content.contains("synthetic all-files"));
        answers.send(changed.reply("n")).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn stop_interrupts_an_unanswered_prompt_without_denial_or_grant() {
        let root = tempfile::tempdir().unwrap();
        let mut tools = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        tools.policies.shell = "ask".into();
        let stop = tools.stop.clone();
        let (requests, prompts) = std::sync::mpsc::channel();
        let (answers, responses) = std::sync::mpsc::channel();
        tools.use_tui(requests, responses);
        let worker = std::thread::spawn(move || {
            let result = tools.permission("shell", "echo test");
            assert!(result.unwrap_err().to_string().contains("stopped by user"));
            assert!(tools.decisions.is_empty());
        });
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = answers.send(prompt.reply("y"));
        worker.join().unwrap();
    }
    #[tokio::test]
    async fn project_inspection_does_not_prompt_but_policy_opt_out_and_compound_commands_do() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("notes"), "fixture data").unwrap();
        for (command, policy, prompts_expected) in [
            ("cat notes", Permissions::default(), false),
            ("cat notes | grep fixture", Permissions::default(), false),
            ("ls . | head -n 1", Permissions::default(), false),
            (
                "cat notes",
                Permissions {
                    project_inspection: Some(false),
                    ..Default::default()
                },
                true,
            ),
            (
                "cat notes",
                Permissions {
                    read: "ask".into(),
                    ..Default::default()
                },
                true,
            ),
            ("cat notes | ./danger.sh", Permissions::default(), true),
        ] {
            let mut tools = Tools::new(root.path().to_path_buf(), policy).unwrap();
            let (sent, requests) = std::sync::mpsc::channel();
            let (answers, received) = std::sync::mpsc::channel();
            tools.use_tui(sent, received);
            let worker = std::thread::spawn(move || {
                let result = tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(tools.shell(command));
                (result, tools)
            });
            if prompts_expected {
                let prompt = requests
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                assert_eq!(prompt.command.as_deref(), Some(command));
                answers.send(prompt.reply("n")).unwrap();
            }
            let (result, tools) = worker.join().unwrap();
            if prompts_expected {
                assert!(result.is_err());
            } else {
                assert!(requests.try_recv().is_err());
                assert!(tools
                    .decisions
                    .iter()
                    .any(|d| d.contains("auto-approved project inspection")));
            }
            // A failed namespace setup must remain an error, never host execution.
            assert!(!root.path().join("danger-ran").exists());
        }
        let mut denied = Tools::new(
            root.path().to_path_buf(),
            Permissions {
                shell: "deny".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(denied
            .shell("cat notes")
            .await
            .unwrap_err()
            .to_string()
            .contains("forbidden"));
        let mut rerun = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        rerun.user_requested = true;
        let _ = rerun.shell("cat notes").await;
        assert!(rerun
            .decisions
            .iter()
            .any(|d| d.contains("explicitly authorized by user-requested rerun")));
        assert!(!rerun
            .decisions
            .iter()
            .any(|d| d.contains("auto-approved project inspection")));
        let mut granted = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        granted
            .approvals
            .grant(Scope::Project, "shell", "cat notes")
            .unwrap();
        let _ = granted.shell("cat notes").await;
        assert!(granted.decisions.iter().any(|d| d.contains("whitelist")));
        assert!(!granted
            .decisions
            .iter()
            .any(|d| d.contains("auto-approved project inspection")));
        let mut stopped = Tools::new(root.path().to_path_buf(), Permissions::default()).unwrap();
        stopped
            .stop
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(stopped.shell("cat notes").await.is_err());
        assert!(stopped.decisions.is_empty());
    }
}
