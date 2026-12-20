//! Presentation for an immutable grouped native-edit snapshot; no Store or commands.
use crate::{
    changes,
    edit_groups::{Review, Row, Source},
    resource_limits,
};
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

pub(super) fn read(
    application: &dyn crate::application::Application,
    session: &crate::store::Session,
) -> Result<Review> {
    use crate::application::{Query, Target, Value};
    let target = Target::from(session);
    let (_, value) = application
        .query(&target, Query::GroupedEdits)?
        .unpack(&target)?;
    let Value::GroupedEdits(review) = value else {
        bail!("Unexpected grouped edit snapshot")
    };
    if review.session.id != session.id || review.session.active_branch != session.active_branch {
        bail!("Grouped edit scope changed; reopen the selected branch")
    }
    Ok(*review)
}

impl Review {
    pub fn text(&self, by_step: bool, index: usize) -> Result<String> {
        let mut text = resource_limits::Text::new(self.limit);
        text.push_str(&format!("Grouped native edit review · {} · group {} of {}\nSession: {}\nSelected branch: {} · history through {}\nRead-only historical snapshot. Writes are already applied; no staging, permissions, verification or live disk validation. Shell/manual changes are outside this journal.\n\n",if by_step {"by step"} else {"by attempt"},if self.len(by_step)>0{index+1}else{0},self.len(by_step),self.session.id,self.session.active_branch,self.cutoff.map(|e|format!("#{e}")).unwrap_or_else(||"no records".into())));
        let groups = if by_step { &self.steps } else { &self.attempts };
        let Some(group) = groups.get(index) else {
            if groups.is_empty() {
                text.push_str("No native journal writes or restores visible in this snapshot.\n");
                return text
                    .finish()
                    .context("Grouped review exceeds the configured rendering budget");
            }
            bail!("Grouped review selection is unavailable");
        };
        let source = match &group.source {
            Source::Attempt(id) => format!("Recorded attempt {id}"),
            Source::Unattributed => {
                "Unattributed native writes; no durable attempt ID (may include legacy retries)"
                    .into()
            }
            Source::UserRerun(event) => format!("User-requested rerun · recorded marker #{event}"),
            Source::Restore(event) => {
                format!("Explicit workspace restore · event #{event}; not an agent attempt")
            }
            Source::Step => {
                "Recorded step writes across attempts; reruns/restores remain separate".into()
            }
        };
        text.push_str(&format!(
            "Step: {}\nSource branch: {}{}\n{}\n{} journal record(s)\n",
            if group.step.is_empty() {
                "not recorded"
            } else {
                &group.step
            },
            group.branch,
            if group.branch != self.session.active_branch {
                " (inherited)"
            } else {
                ""
            },
            source,
            group.rows.len()
        ));
        if group.source == Source::Step {
            let attempts: std::collections::BTreeSet<&str> = group
                .rows
                .iter()
                .filter_map(|index| {
                    if let Source::Attempt(id) = &self.rows[*index].source {
                        Some(id.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            let unknown = group
                .rows
                .iter()
                .filter(|index| self.rows[**index].source == Source::Unattributed)
                .count();
            text.push_str(&format!(
                "Durable attempt IDs: {}\nUnattributed journal records: {unknown}\n",
                if attempts.is_empty() {
                    "none recorded".into()
                } else {
                    attempts.into_iter().collect::<Vec<_>>().join(", ")
                }
            ));
        }
        let mut paths: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
        for index in &group.rows {
            let row = &self.rows[*index];
            paths.entry(&row.edit.path).or_default().push(row);
        }
        for (path, rows) in paths {
            text.push_str(&format!(
                "\nFile: {}\nJournal events: {}\n",
                path.escape_debug(),
                rows.iter()
                    .map(|r| format!("#{}", r.edit.event_id))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            let first = &rows[0].edit;
            let last = &rows[rows.len() - 1].edit;
            if self
                .latest
                .get(path)
                .is_some_and(|event| *event > last.event_id)
            {
                text.push_str("Later journal changes exist; this group is not the latest recorded file state.\n");
            }
            let continuous = rows
                .windows(2)
                .all(|pair| pair[0].edit.after == pair[1].edit.before);
            if continuous {
                text.push_str("Combined net recorded diff for this group:\n");
                append_diff(
                    &mut text,
                    path,
                    first.before.as_deref(),
                    last.after.as_deref(),
                );
            } else {
                text.push_str("History gap or intervening changes outside this group. No combined attribution; each recorded write follows separately.\n");
                for row in rows {
                    text.push_str(&format!("\nExact journal record #{}:\n", row.edit.event_id));
                    append_diff(
                        &mut text,
                        path,
                        row.edit.before.as_deref(),
                        row.edit.after.as_deref(),
                    );
                }
            }
        }
        text.finish().context(
            "Grouped review exceeds the configured rendering budget; no partial diff available",
        )
    }
}
fn append_diff(
    text: &mut resource_limits::Text,
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) {
    if before == after {
        text.push_str("No net content change within this continuous group.\n");
        return;
    }
    let mut diff = changes::unified(path, before, after.unwrap_or(""));
    if after.is_none() {
        diff = diff.replacen(&format!("+++ b/{path}\n"), "+++ /dev/null\n", 1);
    }
    text.push_str(&diff);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        application::{fixture::FakeApplication, Snapshot, Target, Value},
        edit_groups::Group,
        store::{Session, WorkspaceEdit},
    };
    #[test]
    fn application_grouped_inspection_renders_frozen_facts_and_rejects_wrong_scope_without_commands(
    ) {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "implement".into(),
            status: "blocked".into(),
        };
        let fake = FakeApplication::default();
        let group = |source| Group {
            branch: "branch".into(),
            step: "implement".into(),
            source,
            rows: vec![0],
        };
        let review = Review {
            session: session.clone(),
            cutoff: Some(12),
            rows: vec![Row {
                edit: WorkspaceEdit {
                    event_id: 11,
                    path: "clock.py".into(),
                    before: Some("before\n".into()),
                    after: Some("after\n".into()),
                },
                branch: "branch".into(),
                step: "implement".into(),
                source: Source::Attempt("attempt".into()),
            }],
            latest: BTreeMap::from([("clock.py".into(), 11)]),
            attempts: vec![group(Source::Attempt("attempt".into()))],
            steps: vec![group(Source::Step)],
            limit: 64 * 1024,
        };
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 12),
            value: Value::GroupedEdits(Box::new(review.clone())),
        }));
        let frozen = read(&fake, &session).unwrap();
        let text = frozen.text(false, 0).unwrap();
        assert!(text.contains("Recorded attempt attempt"));
        assert!(text.contains("-before") && text.contains("+after"));
        assert!(frozen
            .text(true, 0)
            .unwrap()
            .contains("Durable attempt IDs: attempt"));
        let mut wrong = review;
        wrong.session.active_branch = "foreign".into();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 13),
            value: Value::GroupedEdits(Box::new(wrong)),
        }));
        assert!(read(&fake, &session).is_err());
        assert_eq!(frozen.text(false, 0).unwrap(), text);
        assert!(fake.commands.borrow().is_empty());
        assert!(fake.workers.borrow().is_empty());
    }
}
