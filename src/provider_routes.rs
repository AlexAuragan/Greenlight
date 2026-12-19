//! Typed routing projection shared by validation, run pinning and continuation identity.
use crate::{config::Step, parallel_review::Task};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub profiles: BTreeMap<String, String>,
    pub kinds: BTreeMap<String, String>,
}
pub(crate) fn snapshot(steps: &HashMap<String, Step>) -> Plan {
    let mut plan = Plan::default();
    for (id, step) in steps {
        let path = format!("step:{id}");
        plan.kinds.insert(path.clone(), step.kind.clone());
        if let Some(name) = &step.provider_profile {
            plan.profiles.insert(path.clone(), name.clone());
        }
        if let Some(review) = &step.review {
            tasks(&review.tasks, &path, &mut plan);
        }
    }
    plan
}
fn tasks(entries: &[Task], parent: &str, plan: &mut Plan) {
    for task in entries {
        let path = format!("{parent}/task:{}", task.id);
        plan.kinds.insert(
            path.clone(),
            if task.agent.is_some() {
                "agent"
            } else {
                "report"
            }
            .into(),
        );
        if let Some(name) = &task.provider_profile {
            plan.profiles.insert(path.clone(), name.clone());
        }
        if let Some(source) = task.agent.as_ref().and_then(|spec| spec.resolved.as_ref()) {
            for stage in &source.steps {
                let path = format!("{path}/stage:{}", stage.id);
                plan.kinds.insert(path.clone(), format!("{:?}", stage.kind));
                if let Some(name) = &stage.provider_profile {
                    plan.profiles.insert(path.clone(), name.clone());
                }
                if let Some(review) = &stage.review {
                    tasks(&review.tasks, &path, plan);
                }
            }
        }
    }
}
