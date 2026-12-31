//! Independent frozen report requests inside one child; completion is a local bundle barrier.
use crate::{
    continuation::Frame,
    engine::{Engine, ModelRequest},
    parallel_review::{ChildRun, Job, PURPOSE},
    resource_limits::Text,
    store::Session,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
pub(crate) const CONTEXT:&str="Host-coordinated frozen review group. This saved context is not itself a model request. Reviewers receive independent supplied-evidence-only Markdown requests and have no tools.";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Group {
    pub members: Vec<Member>,
    pub bundle: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Member {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
    pub id: String,
    pub stage: String,
    pub output: String,
    pub model: String,
    pub messages: Vec<Value>,
    pub report: Option<String>,
    pub error: Option<String>,
}
impl Member {
    async fn run(
        &self,
        engine: &Engine,
        s: &Session,
        step: &str,
        parent_model: &str,
        job: &str,
        scope: &ChildRun<'_>,
    ) -> Result<()> {
        if !scope.context.is_live() || scope.stop.load(Ordering::SeqCst) {
            bail!(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled
            ));
        }
        engine.validate_pending_retry(s, PURPOSE)?;
        let mut transport = engine.transport(self.provider_profile.as_deref())?;
        transport.retry_cancel = scope.stop.clone();
        transport.live = None;
        let Frame::ParallelReview { jobs, .. } = engine.frame.borrow().clone() else {
            bail!("Missing child supervisor");
        };
        let parent = jobs
            .iter()
            .find(|saved| saved.id == job)
            .context("Missing frozen member parent")?;
        let captured = engine.record_child_context(
            s,
            step,
            crate::context_child::Snapshot {
                job: parent,
                run: scope,
                transcript: &crate::context_plan::Transcript::default(),
                member: Some(self),
            },
        )?;
        let returned = engine
            .dispatch_prepared_call(
                s,
                step,
                PURPOSE,
                &self.model,
                ModelRequest {
                    actor: Some(captured.actor()),
                    input: crate::prepared_input::Input::Prepared(captured.input()),
                    interaction: None,
                },
                &transport,
            )
            .await
            .and_then(|text| {
                if text.len() > engine.cfg.session.max_artifact_bytes {
                    bail!(
                        "Child review task {} exceeded the artifact capacity",
                        self.id
                    )
                } else {
                    Ok(text)
                }
            });
        // No await between reading the latest frame and its atomic replacement:
        // an independently returning member/sibling cannot be overwritten.
        let Frame::ParallelReview { jobs, .. } = engine.frame.borrow().clone() else {
            bail!("Missing child supervisor");
        };
        let mut current = jobs
            .into_iter()
            .find(|saved| saved.id == job && saved.report.is_none())
            .context("Child review target changed")?;
        let state = current
            .agent
            .as_mut()
            .context("Missing review child state")?;
        if state.source.as_ref().map(|source| source.step.as_str()) != Some(self.stage.as_str()) {
            bail!("Review stage changed before result admission");
        }
        let saved = state
            .review
            .as_mut()
            .context("Missing frozen child review group")?
            .members
            .iter_mut()
            .find(|member| member.id == self.id)
            .context("Missing child reviewer")?;
        if saved.messages != self.messages || saved.model != self.model || saved.report.is_some() {
            bail!("Frozen child reviewer changed before result admission");
        }
        let (kind, data) = match &returned {
            Ok(text) => {
                saved.report = Some(text.clone());
                saved.error = None;
                saved
                    .messages
                    .push(json!({"role":"assistant","content":text}));
                (
                    "parallel.child-review-returned",
                    json!({"job":job,"child_step":self.stage,"reviewer":self.id,"output":self.output,"model":self.model,"note":"Model-authored advice retained; no tools executed"}),
                )
            }
            Err(error) => {
                saved.error = Some(format!("{error:#}"));
                (
                    "parallel.child-review-failed",
                    json!({"job":job,"child_step":self.stage,"reviewer":self.id,"error":format!("{error:#}")}),
                )
            }
        };
        engine.save_child_turn(s, step, parent_model, &current, kind, data)?;
        returned
            .map(|_| ())
            .with_context(|| format!("Child {job} reviewer {} failed", self.id))
    }
}
impl Engine {
    pub(crate) async fn child_review(
        &self,
        s: &Session,
        step: &str,
        parent_model: &str,
        job: &mut Job,
        scope: ChildRun<'_>,
    ) -> Result<()> {
        let job_id = job.id.clone();
        if job
            .agent
            .as_ref()
            .context("Missing child state")?
            .review
            .is_none()
        {
            let state = job.agent.as_ref().unwrap();
            let stage = state
                .source
                .as_ref()
                .and_then(|source| source.steps.get(state.completed.len()))
                .context("Missing child review stage")?;
            let definition = stage
                .review
                .as_ref()
                .context("Missing declared child review group")?;
            let mut members = Vec::new();
            for task in &definition.tasks {
                let mut packet: Value = serde_json::from_str(
                    job.messages[1]["content"]
                        .as_str()
                        .context("Missing child context")?,
                )?;
                packet["group_prompt"] = packet["task"].clone();
                packet["task"] = task.prompt.clone().into();
                packet["review_task"] = task.id.clone().into();
                packet["review_group_output"] = stage.output.clone().into();
                packet["output"] = task.output.clone().into();
                let mut messages = vec![
                    json!({"role":"system","content":crate::parallel_review::SYSTEM}),
                    json!({"role":"user","content":packet.to_string()}),
                ];
                messages.extend(job.messages.iter().skip(2).cloned());
                let route = task
                    .provider_profile
                    .as_deref()
                    .or(job.provider_profile.as_deref())
                    .or(self.cfg.role_provider(PURPOSE));
                members.push(Member {
                    provider_profile: route.map(str::to_owned),
                    id: task.id.clone(),
                    stage: stage.id.clone(),
                    output: task.output.clone(),
                    model: task
                        .model
                        .clone()
                        .or_else(|| self.cfg.model_roles.verification.clone())
                        .unwrap_or(if route.is_some() {
                            self.cfg.provider_config(route)?.model.clone()
                        } else {
                            parent_model.to_owned()
                        }),
                    messages,
                    report: None,
                    error: None,
                });
            }
            job.agent.as_mut().unwrap().review = Some(Group {
                members,
                bundle: None,
            });
            self.save_child_turn(s,step,parent_model,job,"parallel.child-review-prepared",json!({"job":job.id,"run":scope.run,"note":"Independent immutable tool-free review requests prepared"}))?;
        }
        if job
            .agent
            .as_ref()
            .unwrap()
            .review
            .as_ref()
            .unwrap()
            .bundle
            .is_some()
        {
            return Ok(());
        }
        let pending: Vec<_> = job
            .agent
            .as_ref()
            .unwrap()
            .review
            .as_ref()
            .unwrap()
            .members
            .iter()
            .filter(|member| member.report.is_none())
            .cloned()
            .collect();
        let execution = async {
            for batch in pending.chunks(2) {
                if scope.stop.load(Ordering::SeqCst) || !scope.context.is_live() {
                    bail!(crate::provider_failure::Failure::local(
                        crate::provider_failure::Kind::Cancelled
                    ));
                }
                let results = if batch.len() == 2 {
                    let (a, b) = tokio::join!(
                        batch[0].run(self, s, step, parent_model, &job_id, &scope),
                        batch[1].run(self, s, step, parent_model, &job_id, &scope)
                    );
                    vec![a, b]
                } else {
                    vec![
                        batch[0]
                            .run(self, s, step, parent_model, &job_id, &scope)
                            .await,
                    ]
                };
                // Every in-flight member reaches its own saved response boundary.
                for result in results {
                    result?;
                }
            }
            Ok(())
        };
        tokio::pin!(execution);
        let result = tokio::select! {
            biased;
            signal=self.review_stopped(s,scope.owner,scope.run,scope.started,&scope.context)=> {
                scope.stop.store(true,Ordering::SeqCst);
                let result=execution.await;
                signal?;
                result
            },
            result=&mut execution=>result,
        };
        result?;
        if scope.stop.load(Ordering::SeqCst)
            || !scope.context.is_live()
            || self.provider.retry_cancel.load(Ordering::SeqCst)
        {
            bail!(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled
            ));
        }
        self.validate_pending_retry(s, PURPOSE)?;
        let Frame::ParallelReview { jobs, .. } = self.frame.borrow().clone() else {
            bail!("Missing child supervisor");
        };
        let mut current = jobs
            .into_iter()
            .find(|saved| saved.id == job.id)
            .context("Missing review child")?;
        let group = current.agent.as_mut().unwrap().review.as_mut().unwrap();
        let mut bundle = Text::new(self.cfg.session.max_artifact_bytes);
        bundle.push_str("# Review group\n\nModel-authored advice; no reviewer tools or tests were executed.\n\n");
        for member in &group.members {
            bundle.push_str(&format!(
                "## {} · {} · model {}\n\n",
                member.id, member.output, member.model
            ));
            bundle.push_str(
                member
                    .report
                    .as_deref()
                    .context("Child review group remains incomplete")?,
            );
            bundle.push_str("\n\n");
        }
        group.bundle = Some(bundle.finish().map_err(|_|anyhow::anyhow!("Child review bundle exceeds session.max_artifact_bytes; confirmed reports remain saved for inspection. Adjust capacity and use a fresh attempt"))?);
        self.save_child_turn(s,step,parent_model,&current,"parallel.child-review-completed",json!({"job":job.id,"run":scope.run,"note":"All required reviewer reports bundled; not a verification verdict"}))?;
        *job = current;
        Ok(())
    }
}
