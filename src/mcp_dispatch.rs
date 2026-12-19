//! Existing tool boundary owns approval and ledger authority; MCP owns transport.
use crate::{
    approval_prompt::ApprovalMode,
    approvals::Scope,
    mcp_journal::{Authorization, State},
    store::{Session, Store},
    tools::{AgentAction, Tools},
};
use anyhow::{bail, Context, Result};
use serde_json::json;
use std::sync::atomic::Ordering;
impl Tools {
    pub(crate) async fn call_mcp(
        &mut self,
        action: &AgentAction,
        store: &Store,
        session: &Session,
        step: &str,
    ) -> Result<String> {
        crate::mcp::validate_call(action)?;
        let alias = action.tool.as_deref().context("Missing MCP alias")?;
        let arguments = action.arguments.as_ref().context("Missing MCP arguments")?;
        let context =
            self.prompts.context().cloned().context(
                "MCP execution requires a live root approval context; no server contacted",
            )?;
        let origin = context.origin();
        if origin.session != session.id
            || origin.branch != session.active_branch
            || origin.step != step
            || origin.child.is_some()
            || !context.is_live()
            || self.stop.load(Ordering::SeqCst)
        {
            bail!("MCP execution context changed or stopped before authorization");
        }
        let runtime = self
            .mcp
            .as_ref()
            .context("MCP execution is not prepared; no server contacted")?;
        runtime.revalidate(&self.root, session, alias, arguments)?;
        let key = runtime.key(alias)?;
        if self.user_requested {
            if !context.is_tool_rerun() {
                bail!("MCP rerun requires its own live execution owner");
            }
            let source = store.mcp_rerun_origin(
                session,
                self.mcp_request
                    .context("MCP rerun requires a fresh recorded request")?,
            )?;
            if source.tool != key || source.arguments != *arguments {
                bail!("MCP tool identity or recorded arguments changed; old authority cannot be rerun");
            }
        }
        let intent = store.prepare_mcp_call(
            &context,
            key.clone(),
            arguments.clone(),
            Authorization::Pending,
            self.mcp_request,
        )?;
        let decision = (|| -> Result<Option<Authorization>> {
            if self.user_requested {
                return Ok(Some(Authorization::UserRerun));
            }
            let detail = serde_json::to_string(&key)?;
            let answer = match self.approvals.matched_scope("mcp", &detail) {
                Some(Scope::Session) => return Ok(Some(Authorization::Session)),
                Some(Scope::Project) => return Ok(Some(Authorization::Project)),
                _ => self.prompts.ask_with_command(
                    &runtime.summary(alias, arguments)?,
                    ApprovalMode::Mcp,
                    None,
                )?,
            };
            let authorization = match answer.as_str() {
                "y" => Authorization::Once,
                "s" => Authorization::Session,
                "p" => Authorization::Project,
                _ => return Ok(None),
            };
            if matches!(
                authorization,
                Authorization::Session | Authorization::Project
            ) {
                let prompt=format!("Confirm MCP tool grant\nTool: {alias}\nScope: {}\nCovers ANY schema-valid arguments for this registered tool, not other tools. Data leaves Greenlight; remote effects cannot be reverted through native Edits.\n[y] save and allow / [n] cancel and deny",if matches!(authorization,Authorization::Session){"this workflow session, including branches and restart"}else{"this project across workflow sessions"});
                if self
                    .prompts
                    .ask_with_command(&prompt, ApprovalMode::ConfirmPersistent, None)?
                    != "y"
                {
                    return Ok(None);
                }
            }
            if self.stop.load(Ordering::SeqCst) || !context.is_live() {
                bail!("MCP stopped before authorization completed");
            }
            runtime.revalidate(&self.root, session, alias, arguments)?;
            if matches!(
                authorization,
                Authorization::Session | Authorization::Project
            ) {
                self.approvals.grant(
                    if matches!(authorization, Authorization::Session) {
                        Scope::Session
                    } else {
                        Scope::Project
                    },
                    "mcp",
                    &detail,
                )?;
            }
            Ok(Some(authorization))
        })();
        let authorization = match decision {
            Ok(Some(auth)) => auth,
            Ok(None) => {
                store.transition_mcp_call(&context, &intent.id, State::Denied, None)?;
                self.decisions
                    .push(format!("{alias}: denied by user; no external call sent"));
                bail!("User denied MCP tool {alias}; no external request sent");
            }
            Err(error) => {
                store.transition_mcp_call(
                    &context,
                    &intent.id,
                    State::NotSent,
                    Some(json!({"error":error.to_string().chars().take(4096).collect::<String>()})),
                )?;
                return Err(error);
            }
        };
        // Saved grants and allow-once decisions never bypass live identity/schema/stop checks.
        if self.stop.load(Ordering::SeqCst) || !context.is_live() {
            store.transition_mcp_call(&context, &intent.id, State::NotSent, None)?;
            bail!("MCP stopped before dispatch");
        }
        if let Err(error) = runtime.revalidate(&self.root, session, alias, arguments) {
            store.transition_mcp_call(&context, &intent.id, State::NotSent, None)?;
            return Err(error);
        }
        store.authorize_mcp_call(&context, &intent.id, authorization)?;
        self.decisions.push(format!("{alias}: authorized by {authorization:?}; registered server/tool across schema-valid arguments"));
        // Committed before even queuing the SDK call: the send/crash window is uncertain.
        store.transition_mcp_call(&context, &intent.id, State::Dispatched, None)?;
        let result = self
            .mcp
            .as_mut()
            .context("MCP runtime unavailable")?
            .call(alias, arguments, &context, &self.stop)
            .await;
        match result {
            Ok(value) => {
                let state = if value["isError"] == true {
                    State::ToolError
                } else {
                    State::ResultReceived
                };
                store.transition_mcp_call(&context, &intent.id, state, Some(value.clone()))?;
                Ok(value.to_string())
            }
            Err(error) => {
                store.transition_mcp_call(&context,&intent.id,State::OutcomeUnknown,Some(json!({"error":error.to_string(),"incomplete":true,"remote_outcome":"unknown","automatic_retry":false})))?;
                Err(error.context("MCP remote outcome is uncertain; inspect recorded outcome before explicit recovery"))
            }
        }
    }
}
