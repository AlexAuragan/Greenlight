//! Artifact navigation and diff presentation; storage reads use the application port.
use crate::{
    application::{Application, Query, Target, Value},
    artifact_history::Version,
    store::Session,
};
use anyhow::{bail, Context, Result};

fn query(application: &dyn Application, session: &Session, query: Query) -> Result<Value> {
    let target = Target::from(session);
    Ok(application.query(&target, query)?.unpack(&target)?.1)
}
pub(super) fn metadata(
    application: &dyn Application,
    session: &Session,
    step: &str,
) -> Result<Vec<crate::store::ArtifactMetadata>> {
    let Value::Artifacts(artifacts) =
        query(application, session, Query::Artifacts { step: step.into() })?
    else {
        bail!("Unexpected artifact metadata snapshot")
    };
    Ok(artifacts)
}
pub(super) fn versions(
    application: &dyn Application,
    session: &Session,
    name: &str,
) -> Result<Vec<Version>> {
    let Value::ArtifactVersions(versions) = query(
        application,
        session,
        Query::ArtifactVersions { name: name.into() },
    )?
    else {
        bail!("Unexpected artifact versions snapshot")
    };
    if versions.iter().any(|version| version.name != name) {
        bail!("Artifact name changed")
    }
    Ok(versions)
}
pub(super) fn artifact(
    application: &dyn Application,
    session: &Session,
    name: &str,
    event: i64,
) -> Result<crate::store::Artifact> {
    let Value::Artifact(artifact) = query(
        application,
        session,
        Query::Artifact {
            name: name.into(),
            event,
        },
    )?
    else {
        bail!("Unexpected artifact snapshot")
    };
    if artifact.name != name || artifact.event_id != event {
        bail!("Artifact identity changed")
    }
    Ok(artifact)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Comments,
    Content,
    Provenance,
    Diff,
}
pub struct Browser {
    pub session: String,
    pub branch: String,
    pub name: String,
    pub versions: Vec<Version>,
    pub index: usize,
    pub reading: bool,
    pub mode: Mode,
    pub text: String,
    pub error: Option<String>,
}
impl Browser {
    pub fn open(application: &dyn Application, s: &Session, name: &str) -> Result<Self> {
        let versions = versions(application, s, name)?;
        if versions.is_empty() {
            bail!("No visible versions for {name}")
        }
        let mut browser = Self {
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            name: name.into(),
            versions,
            index: 0,
            reading: false,
            mode: Mode::Content,
            text: String::new(),
            error: None,
        };
        browser.load(application, s);
        Ok(browser)
    }
    pub fn load(&mut self, application: &dyn Application, s: &Session) {
        let result = (|| -> Result<String> {
            self.check_scope(s)?;
            let current = self
                .versions
                .get(self.index)
                .context("No version selected")?;
            match self.mode {
                Mode::Comments => match query(
                    application,
                    s,
                    Query::ArtifactComments {
                        name: self.name.clone(),
                        event: current.event_id,
                    },
                )? {
                    Value::ArtifactComments(text) => Ok(text),
                    _ => bail!("Unexpected artifact comments snapshot"),
                },
                Mode::Provenance => match query(
                    application,
                    s,
                    Query::ArtifactProvenance {
                        name: self.name.clone(),
                        event: current.event_id,
                    },
                )? {
                    Value::ArtifactProvenance(text) => Ok(text),
                    _ => bail!("Unexpected artifact provenance snapshot"),
                },
                Mode::Content => {
                    Ok(artifact(application, s, &self.name, current.event_id)?.content)
                }
                Mode::Diff => {
                    let previous = self
                        .versions
                        .get(self.index + 1)
                        .context("First visible version: no predecessor to compare")?;
                    let old = artifact(application, s, &self.name, previous.event_id)?;
                    let new = artifact(application, s, &self.name, current.event_id)?;
                    if old.content == new.content {
                        return Ok(format!(
                            "Events #{} → #{}: identical content",
                            previous.event_id, current.event_id
                        ));
                    }
                    // Avoid expensive diffs of arbitrarily large stored artifacts. Never diff clipped text.
                    if old.content.len() > 256 * 1024 || new.content.len() > 256 * 1024 {
                        bail!("Diff exceeds the 256 KiB per-version limit; export the original versions for an external comparison")
                    }
                    Ok(format!(
                        "Events #{} → #{}\n\n{}",
                        previous.event_id,
                        current.event_id,
                        crate::changes::unified(&self.name, Some(&old.content), &new.content)
                    ))
                }
            }
        })();
        match result {
            Ok(text) => {
                self.text = text;
                self.error = None;
            }
            Err(error) => {
                self.text.clear();
                self.error = Some(format!("{error:#}"));
            }
        }
    }
    fn check_scope(&self, session: &Session) -> Result<()> {
        if self.session != session.id || self.branch != session.active_branch {
            bail!("Artifact browser scope changed")
        }
        Ok(())
    }
    pub fn refresh(&mut self, application: &dyn Application, s: &Session) -> Result<()> {
        self.check_scope(s)?;
        let selected = self.versions.get(self.index).map(|v| v.event_id);
        let next = versions(application, s, &self.name)?;
        let next_index = selected
            .and_then(|id| next.iter().position(|v| v.event_id == id))
            .context("Selected artifact version is no longer visible")?;
        self.versions = next;
        self.index = next_index;
        // Content/diffs are immutable; provenance and comments can gain records.
        if matches!(self.mode, Mode::Provenance | Mode::Comments) {
            self.load(application, s);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::{fixture::FakeApplication, Snapshot};
    #[test]
    fn application_inspections_browser_diffs_exact_versions_and_preserves_selection_on_failed_refresh(
    ) {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "work".into(),
            status: "ready".into(),
        };
        let fake = FakeApplication::default();
        let version = |event_id| Version {
            event_id,
            name: "report.md".into(),
            step: "work".into(),
            branch: session.active_branch.clone(),
            timestamp: "recorded".into(),
            user_source: None,
            attempt: None,
            definition: None,
            blob: "unused".into(),
        };
        let push = |value| {
            fake.responses.borrow_mut().push_back(Ok(Snapshot {
                target: Target::from(&session),
                revision: (1, 1),
                value,
            }))
        };
        let body = |event_id, text: &str| {
            Value::Artifact(crate::store::Artifact {
                name: "report.md".into(),
                step: "work".into(),
                event_id,
                content: text.into(),
            })
        };
        push(Value::ArtifactVersions(vec![version(20), version(10)]));
        push(body(20, "new\n"));
        let mut browser = Browser::open(&fake, &session, "report.md").unwrap();
        assert_eq!(browser.text, "new\n");
        browser.mode = Mode::Diff;
        push(body(10, "old\n"));
        push(body(20, "new\n"));
        browser.load(&fake, &session);
        assert!(browser.error.is_none());
        assert!(browser.text.contains("-old") && browser.text.contains("+new"));
        assert!(matches!(
            &fake.queries.borrow()[2].1,
            Query::Artifact { event: 10, .. }
        ));
        assert!(matches!(
            &fake.queries.borrow()[3].1,
            Query::Artifact { event: 20, .. }
        ));
        push(Value::ArtifactVersions(vec![version(30)]));
        assert!(browser.refresh(&fake, &session).is_err());
        assert_eq!(browser.versions[browser.index].event_id, 20);
        // A wrong event body must never become the selected version's content.
        browser.mode = Mode::Content;
        push(body(30, "wrong body"));
        browser.load(&fake, &session);
        assert!(browser.text.is_empty());
        assert!(browser.error.as_ref().unwrap().contains("identity changed"));
        let mut changed = session.clone();
        changed.active_branch = "foreign".into();
        let count = fake.queries.borrow().len();
        assert!(browser.refresh(&fake, &changed).is_err());
        assert_eq!(fake.queries.borrow().len(), count);
        assert!(fake.commands.borrow().is_empty());
        assert!(fake.workers.borrow().is_empty());
    }
}
