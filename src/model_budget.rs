//! Session-wide dispatch guards. Estimates/reservations are not provider billing caps.
use crate::{
    store::{Session, Store},
    usage::Call,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub session: Limits,
}
impl Config {
    pub fn is_empty(&self) -> bool {
        !self.session.enabled()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub requests: Option<u64>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub estimated_cost_usd: Option<f64>,
}
impl Limits {
    pub fn enabled(&self) -> bool {
        self.requests.is_some()
            || self.input_tokens.is_some()
            || self.output_tokens.is_some()
            || self.estimated_cost_usd.is_some()
    }
    pub fn validate(&self) -> Result<()> {
        if self
            .estimated_cost_usd
            .is_some_and(|v| !v.is_finite() || v < 0.0)
        {
            bail!("budgets.session.estimated_cost_usd must be finite and nonnegative");
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reservation {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost_usd: Option<f64>,
}
#[derive(Debug)]
pub struct Blocked(pub String);
impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f,"Session model budget blocked dispatch: {}. No model request sent. Review budgets.session in project configuration and restart/resume explicitly. All branches and request purposes share this budget; retries consume it too.",self.0)
    }
}
impl std::error::Error for Blocked {}
#[derive(Debug, PartialEq)]
pub(crate) struct Totals {
    requests: u64,
    input: Option<u64>,
    output: Option<u64>,
    cost: Option<f64>,
}
impl Totals {
    pub(crate) fn empty() -> Self {
        Self {
            requests: 0,
            input: Some(0),
            output: Some(0),
            cost: Some(0.0),
        }
    }

    pub(crate) fn add(&mut self, call: &Call) {
        if call.status == "not-sent" {
            return;
        }
        self.requests = self.requests.saturating_add(1);
        let reserve = call.reservation.as_ref();
        let complete = call.status == "response-received";
        let input = if complete {
            call.counts.input.value
        } else {
            reserve
                .map(|r| r.input_tokens.max(call.counts.input.value.unwrap_or(0)))
                .or(call.counts.input.value)
        };
        let output = if complete {
            call.counts.output.value
        } else {
            reserve.map(|r| r.output_tokens.max(call.counts.output.value.unwrap_or(0)))
        };
        let compatible = call
            .metadata
            .pricing
            .as_ref()
            .is_some_and(|p| p.currency == "USD")
            && call
                .response_model
                .as_ref()
                .is_none_or(|m| m == &call.model)
            && !call
                .counts
                .notes
                .iter()
                .any(|n| n.starts_with("Requested service_tier:"));
        let cost = if !compatible {
            None
        } else if complete {
            call.estimated_cost
        } else {
            match (
                call.estimated_cost,
                reserve.and_then(|r| r.estimated_cost_usd),
            ) {
                (Some(actual), Some(reserved)) => Some(actual.max(reserved)),
                (_, reserved) => reserved,
            }
        };
        self.input = self.input.zip(input).and_then(|(a, b)| a.checked_add(b));
        self.output = self.output.zip(output).and_then(|(a, b)| a.checked_add(b));
        self.cost = self.cost.zip(cost).and_then(|(a, b)| {
            let sum = a + b;
            sum.is_finite().then_some(sum)
        });
    }
}
#[cfg(test)]
fn totals(calls: &[Call]) -> Totals {
    let mut total = Totals::empty();
    for call in calls {
        total.add(call);
    }
    total
}
fn reserve_cost(call: &Call, input: u64, output: u64, priority: bool) -> Option<f64> {
    if priority {
        return None;
    }
    let p = call.metadata.pricing.as_ref()?;
    let age = p.freshness(chrono::Utc::now());
    if p.currency != "USD"
        || age.starts_with("future")
        || age.starts_with("stale")
        || age.starts_with("unknown")
    {
        return None;
    }
    let mut input_rate = p.input_per_million?.max(p.cached_input_per_million?);
    let mut output_rate = p.output_per_million?;
    // Reserve the highest configured context/cache rates, without predicting cache hits.
    for tier in &p.tiers {
        input_rate = input_rate
            .max(tier.input_per_million?)
            .max(tier.cached_input_per_million?);
        output_rate = output_rate.max(tier.output_per_million?);
    }
    for creation in std::iter::once(p.cache_creation.as_ref())
        .chain(p.tiers.iter().map(|t| t.cache_creation.as_ref()))
        .flatten()
    {
        for rate in [
            creation.default_per_million,
            creation.five_minute_per_million,
            creation.one_hour_per_million,
        ]
        .into_iter()
        .flatten()
        {
            input_rate = input_rate.max(rate);
        }
    }
    let cost = (input as f64 * input_rate + output as f64 * output_rate) / 1_000_000.0;
    (cost.is_finite() && cost >= 0.0).then_some(cost)
}
impl Store {
    /// Called under the same immediate transaction that publishes the dispatch.
    pub(crate) fn reserve_model_budget(
        &self,
        s: &Session,
        config: &Config,
        call: &mut Call,
        max_output: u32,
        priority: bool,
    ) -> Result<()> {
        let limits = &config.session;
        let Some(input) = call.counts.input.value else {
            if limits.enabled() {
                return Err(Blocked("input token estimate unavailable".into()).into());
            }
            return Ok(());
        };
        let output = u64::from(max_output);
        let cost = reserve_cost(call, input, output, priority);
        call.reservation = Some(Reservation {
            input_tokens: input,
            output_tokens: output,
            estimated_cost_usd: cost,
        });
        if !limits.enabled() {
            return Ok(());
        }
        let total = if limits.input_tokens.is_none()
            && limits.output_tokens.is_none()
            && limits.estimated_cost_usd.is_none()
        {
            Totals {
                requests: self.session_request_count(s).map_err(|error| {
                    Blocked(format!("session accounting unavailable: {error:#}"))
                })?,
                input: None,
                output: None,
                cost: None,
            }
        } else {
            self.session_model_budget_totals(s)
                .map_err(|error| Blocked(format!("session accounting unavailable: {error:#}")))?
        };
        if limits.requests.is_some_and(|limit| total.requests >= limit) {
            return Err(Blocked(format!(
                "request limit reached ({} reserved/sent)",
                total.requests
            ))
            .into());
        }
        for (label, used, next, limit) in [
            (
                "input tokens",
                total.input,
                Some(input),
                limits.input_tokens,
            ),
            (
                "output tokens",
                total.output,
                Some(output),
                limits.output_tokens,
            ),
        ] {
            if let Some(limit) = limit {
                let projected = used.zip(next).and_then(|(a, b)| a.checked_add(b));
                if projected.is_none_or(|v| v > limit) {
                    return Err(Blocked(format!("{label}: prior usage/reservations plus this request exceed {limit}, or historical usage is unknown. This request reserves {input} estimated input and {output} maximum output tokens; provider.max_tokens controls the output reservation")).into());
                }
            }
        }
        if let Some(limit) = limits.estimated_cost_usd {
            let projected = total.cost.zip(cost).map(|(a, b)| a + b);
            if projected.is_none_or(|v| !v.is_finite() || v > limit) {
                return Err(Blocked(format!("estimated USD cost exceeds {limit}, or complete recent USD pricing/historical cost is unavailable (priority-tier prices are unsupported)")).into());
            }
        }
        Ok(())
    }
    pub fn model_budget_status(&self, s: &Session, config: &Config) -> Result<String> {
        if !config.session.enabled() {
            return Ok("Session model budgets: disabled".into());
        }
        let total = self.session_model_budget_totals(s)?;
        Ok(format!("Session model budgets · all branches/purposes\nLimits: requests {} · input {} · output {} · estimated USD {}\nReserved/accounted: {} requests · input {} · output {} · estimated USD {}\nPending/failed requests retain reservations. Unknown history is not zero. Limits are a policy snapshot; restart active workers after changing configuration. Tokenization/pricing are estimates, not provider billing guarantees. Cached input is part of input, not added again.",config.session.requests.map(|v|v.to_string()).unwrap_or_else(||"disabled".into()),config.session.input_tokens.map(|v|v.to_string()).unwrap_or_else(||"disabled".into()),config.session.output_tokens.map(|v|v.to_string()).unwrap_or_else(||"disabled".into()),config.session.estimated_cost_usd.map(|v|format!("{v:.8}")).unwrap_or_else(||"disabled".into()),total.requests,total.input.map(|n|n.to_string()).unwrap_or_else(||"unknown".into()),total.output.map(|n|n.to_string()).unwrap_or_else(||"unknown".into()),total.cost.map(|n|format!("{n:.8}")).unwrap_or_else(||"unknown".into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{ModelMetadata, Scope};
    use serde_json::json;
    fn metadata() -> ModelMetadata {
        serde_json::from_value(json!({"pricing":{
            "input_per_million":2.0,"cached_input_per_million":0.2,"output_per_million":3.0,
            "currency":"USD","source":"fixture","effective_date":chrono::Utc::now().format("%Y-%m-%d").to_string()
        }})).unwrap()
    }
    fn pending(s: &Session) -> Call {
        Call::new(
            s,
            "work",
            "coding",
            "fixture",
            "https://fixture.invalid",
            metadata(),
            &[json!({"role":"user","content":"hello"})],
        )
    }
    fn register(
        store: &Store,
        s: &Session,
        call: &mut Call,
        limits: Limits,
        max: u32,
    ) -> Result<()> {
        let tx = rusqlite::Transaction::new_unchecked(
            &store.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        store.reserve_model_budget(s, &Config { session: limits }, call, max, false)?;
        store.begin_model_call(s, call)?;
        tx.commit()?;
        Ok(())
    }
    #[test]
    fn pending_failed_and_cross_branch_calls_consume_budget_without_double_counting_cache() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut s = store.create("demo", "goal", "work").unwrap();
        let limits = Limits {
            requests: Some(1),
            ..Default::default()
        };
        let mut first = pending(&s);
        register(&store, &s, &mut first, limits.clone(), 100).unwrap();
        let original = s.clone();
        let cutoff = store.history(&s).unwrap().last().unwrap().0;
        store.fork(&mut s, cutoff, "work").unwrap();
        let mut next = pending(&s);
        assert!(register(&store, &s, &mut next, limits, 100).is_err());
        let used = totals(&store.usage_report(&s, Scope::Session).unwrap().calls);
        assert_eq!(used.requests, 1);
        assert_eq!(used.output, Some(100));
        first.status = "failed-response".into();
        store.finish_model_call(&original, &first).unwrap();
        assert!(register(
            &store,
            &s,
            &mut next,
            Limits {
                output_tokens: Some(199),
                ..Default::default()
            },
            100
        )
        .is_err());
        let response=crate::provider::Completion::parse(200,r#"{"choices":[{"message":{"content":"done"}}],"usage":{"prompt_tokens":10,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":8}}}"#).unwrap();
        first.finish(&response);
        let used = totals(&[first]);
        assert_eq!(used.input, Some(10));
        assert_eq!(used.output, Some(2));
        assert!((used.cost.unwrap() - 0.0000116).abs() < 1e-12);
    }
    #[test]
    fn request_count_matches_accounting_across_statuses_retries_and_branches() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut s = store.create("demo", "goal", "work").unwrap();
        for status in [
            "pending",
            "failed-response",
            "response-received",
            "not-sent",
            "future-status",
        ] {
            let mut call = pending(&s);
            call.status = status.into();
            store.begin_model_call(&s, &mut call).unwrap();
            store.finish_model_call(&s, &call).unwrap();
            store.finish_model_call(&s, &call).unwrap();
            let expected = totals(&store.usage_report(&s, Scope::Session).unwrap().calls).requests;
            assert_eq!(store.session_request_count(&s).unwrap(), expected);
            let cutoff = store.history(&s).unwrap().last().unwrap().0;
            store.fork(&mut s, cutoff, "work").unwrap();
            for limit in [expected, expected + 1] {
                let mut next = pending(&s);
                let tx = rusqlite::Transaction::new_unchecked(
                    &store.db,
                    rusqlite::TransactionBehavior::Immediate,
                )
                .unwrap();
                let result = store.reserve_model_budget(
                    &s,
                    &Config {
                        session: Limits {
                            requests: Some(limit),
                            ..Default::default()
                        },
                    },
                    &mut next,
                    100,
                    false,
                );
                assert_eq!(result.is_ok(), expected < limit);
                tx.rollback().unwrap();
            }
        }
    }

    #[test]
    fn request_count_rejects_invalid_status_and_preserves_resource_limits() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        assert_eq!(store.session_request_count(&s).unwrap(), 0);
        let mut call = pending(&s);
        store.begin_model_call(&s, &mut call).unwrap();
        let original = store.limits.clone();
        store.limits.history_events = 0;
        assert!(store.session_request_count(&s).is_err());
        store.limits = original.clone();
        store.limits.blob_bytes = 1;
        assert!(store.session_request_count(&s).is_err());
        store.limits = original.clone();
        store.limits.materialized_bytes = 1;
        assert!(store.session_request_count(&s).is_err());
        store.limits = original;
        for payload in ["{", "{}", "null", r#"{"status":null}"#, r#"{"status":3}"#] {
            store
                .db
                .execute(
                    "UPDATE model_calls SET payload=?1 WHERE id=?2",
                    rusqlite::params![payload, call.id],
                )
                .unwrap();
            assert!(store.session_request_count(&s).is_err(), "{payload}");
        }
        // Request-only policy deliberately needs no token/pricing payload.
        store
            .db
            .execute(
                "UPDATE model_calls SET payload=?1 WHERE id=?2",
                rusqlite::params![r#"{"status":"pending"}"#, call.id],
            )
            .unwrap();
        assert_eq!(store.session_request_count(&s).unwrap(), 1);
        assert!(store.usage_report(&s, Scope::Session).is_err());
    }

    #[test]
    fn streamed_totals_match_full_accounting_and_exact_budget_boundaries() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut s = store.create("demo", "goal", "work").unwrap();
        assert_eq!(
            store.session_model_budget_totals(&s).unwrap(),
            Totals::empty()
        );
        for (status, input, output, cost) in [
            ("failed-response", 20, 4, 0.5),
            ("response-received", 11, 7, 0.125),
            ("not-sent", u64::MAX, u64::MAX, f64::MAX),
        ] {
            let mut call = pending(&s);
            call.status = status.into();
            call.counts.input.value = Some(input);
            call.counts.output.value = Some(output);
            call.estimated_cost = Some(cost);
            call.reservation = Some(Reservation {
                input_tokens: 10,
                output_tokens: 100,
                estimated_cost_usd: Some(0.25),
            });
            store.begin_model_call(&s, &mut call).unwrap();
            store.finish_model_call(&s, &call).unwrap();
            store.finish_model_call(&s, &call).unwrap();
            let cutoff = store.history(&s).unwrap().last().unwrap().0;
            store.fork(&mut s, cutoff, "work").unwrap();
        }
        // Unrelated sessions must never contribute to this budget.
        let other = store.create("demo", "other", "work").unwrap();
        store
            .begin_model_call(&other, &mut pending(&other))
            .unwrap();
        let expected = Totals {
            requests: 2,
            input: Some(31),
            output: Some(107),
            cost: Some(0.625),
        };
        assert_eq!(store.session_model_budget_totals(&s).unwrap(), expected);
        assert_eq!(
            totals(&store.usage_report(&s, Scope::Session).unwrap().calls),
            expected
        );
        let next = pending(&s);
        let input = next.counts.input.value.unwrap();
        let cost = reserve_cost(&next, input, 100, false).unwrap();
        for (limits, allowed) in [
            (
                Limits {
                    input_tokens: Some(31 + input),
                    ..Default::default()
                },
                true,
            ),
            (
                Limits {
                    input_tokens: Some(30 + input),
                    ..Default::default()
                },
                false,
            ),
            (
                Limits {
                    output_tokens: Some(207),
                    ..Default::default()
                },
                true,
            ),
            (
                Limits {
                    output_tokens: Some(206),
                    ..Default::default()
                },
                false,
            ),
            (
                Limits {
                    estimated_cost_usd: Some(0.625 + cost),
                    ..Default::default()
                },
                true,
            ),
            (
                Limits {
                    estimated_cost_usd: Some(0.625),
                    ..Default::default()
                },
                false,
            ),
            (
                Limits {
                    requests: Some(2),
                    input_tokens: Some(31 + input),
                    ..Default::default()
                },
                false,
            ),
        ] {
            let tx = rusqlite::Transaction::new_unchecked(
                &store.db,
                rusqlite::TransactionBehavior::Immediate,
            )
            .unwrap();
            let result = store.reserve_model_budget(
                &s,
                &Config { session: limits },
                &mut next.clone(),
                100,
                false,
            );
            assert_eq!(result.is_ok(), allowed, "{result:?}");
            tx.rollback().unwrap();
        }
        let status = store
            .model_budget_status(
                &s,
                &Config {
                    session: Limits {
                        input_tokens: Some(1000),
                        ..Default::default()
                    },
                },
            )
            .unwrap();
        assert!(status.contains("2 requests · input 31 · output 107 · estimated USD 0.62500000"));
    }

    #[test]
    fn streamed_totals_keep_unknown_overflow_and_invalid_history_failures() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut call = pending(&s);
        call.status = "response-received".into();
        call.counts.input.value = Some(10);
        call.counts.output.value = Some(2);
        call.estimated_cost = Some(0.5);
        store.begin_model_call(&s, &mut call).unwrap();
        for case in 0..6 {
            let mut changed = call.clone();
            match case {
                0 => changed.counts.input.value = None,
                1 => changed.counts.output.value = None,
                2 => changed.metadata.pricing.as_mut().unwrap().currency = "EUR".into(),
                3 => changed.response_model = Some("other-model".into()),
                4 => changed
                    .counts
                    .notes
                    .push("Requested service_tier: priority".into()),
                _ => {
                    changed.status = "failed-response".into();
                    changed.reservation = None;
                }
            }
            store.finish_model_call(&s, &changed).unwrap();
            let streamed = store.session_model_budget_totals(&s).unwrap();
            assert_eq!(
                streamed,
                totals(&store.usage_report(&s, Scope::Session).unwrap().calls)
            );
            let limits = match case {
                0 => Limits {
                    input_tokens: Some(u64::MAX),
                    ..Default::default()
                },
                1 | 5 => Limits {
                    output_tokens: Some(u64::MAX),
                    ..Default::default()
                },
                _ => Limits {
                    estimated_cost_usd: Some(f64::MAX),
                    ..Default::default()
                },
            };
            assert!(register(&store, &s, &mut pending(&s), limits, 100).is_err());
        }
        call.counts.input.value = Some(u64::MAX);
        call.counts.output.value = Some(u64::MAX);
        call.estimated_cost = Some(f64::MAX);
        store.finish_model_call(&s, &call).unwrap();
        let mut second = call.clone();
        second.id = uuid::Uuid::new_v4().to_string();
        store.begin_model_call(&s, &mut second).unwrap();
        assert_eq!(
            store.session_model_budget_totals(&s).unwrap(),
            Totals {
                requests: 2,
                input: None,
                output: None,
                cost: None,
            }
        );
        assert!(register(
            &store,
            &s,
            &mut pending(&s),
            Limits {
                input_tokens: Some(u64::MAX),
                ..Default::default()
            },
            100
        )
        .is_err());
        let original = store.limits.clone();
        for axis in 0..3 {
            match axis {
                0 => store.limits.history_events = 0,
                1 => store.limits.blob_bytes = 1,
                _ => store.limits.materialized_bytes = 1,
            }
            assert!(store.session_model_budget_totals(&s).is_err());
            store.limits = original.clone();
        }
        for payload in ["{", "{}", r#"{"status":"not-sent"}"#] {
            store
                .db
                .execute(
                    "UPDATE model_calls SET payload=?1 WHERE id=?2",
                    rusqlite::params![payload, call.id],
                )
                .unwrap();
            let error = store.session_model_budget_totals(&s).unwrap_err();
            assert!(error.to_string().contains("invalid persisted usage record"));
            assert!(register(
                &store,
                &s,
                &mut pending(&s),
                Limits {
                    output_tokens: Some(u64::MAX),
                    ..Default::default()
                },
                100
            )
            .is_err());
        }
    }

    #[test]
    fn two_connections_cannot_overbook_token_or_cost_reservations() {
        for axis in 0..3 {
            let root = tempfile::tempdir().unwrap();
            let store = Store::open(root.path()).unwrap();
            let s = store.create("demo", "goal", "work").unwrap();
            let call = pending(&s);
            let input = call.counts.input.value.unwrap();
            let limits = match axis {
                0 => Limits {
                    input_tokens: Some(input),
                    ..Default::default()
                },
                1 => Limits {
                    output_tokens: Some(100),
                    ..Default::default()
                },
                _ => Limits {
                    estimated_cost_usd: reserve_cost(&call, input, 100, false),
                    ..Default::default()
                },
            };
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let mut threads = Vec::new();
            for _ in 0..2 {
                let root = root.path().to_path_buf();
                let id = s.id.clone();
                let limits = limits.clone();
                let barrier = barrier.clone();
                threads.push(std::thread::spawn(move || {
                    let store = Store::open(&root).unwrap();
                    let s = store.session(&id).unwrap();
                    barrier.wait();
                    register(&store, &s, &mut pending(&s), limits, 100).is_ok()
                }));
            }
            assert_eq!(
                threads
                    .into_iter()
                    .map(|t| t.join().unwrap())
                    .filter(|ok| *ok)
                    .count(),
                1
            );
            assert_eq!(store.session_model_budget_totals(&s).unwrap().requests, 1);
        }
    }

    #[test]
    fn reservations_use_maximum_rates_and_unknown_cost_currency_and_history_fail_closed() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut call = pending(&s);
        let limits = Limits {
            estimated_cost_usd: Some(0.0),
            ..Default::default()
        };
        assert!(register(&store, &s, &mut call, limits.clone(), 100).is_err());
        assert!(store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .calls
            .is_empty());
        call.metadata.pricing.as_mut().unwrap().currency = "EUR".into();
        assert!(register(
            &store,
            &s,
            &mut call,
            Limits {
                estimated_cost_usd: Some(1.0),
                ..Default::default()
            },
            100
        )
        .is_err());
        call.metadata = metadata();
        call.metadata.pricing.as_mut().unwrap().tiers = vec![crate::usage::PricingTier {
            above_input_tokens: 1_000_000,
            input_per_million: Some(10.0),
            cached_input_per_million: Some(1.0),
            output_per_million: Some(20.0),
            cache_creation: None,
        }];
        store
            .reserve_model_budget(&s, &Config::default(), &mut call, 100, false)
            .unwrap();
        let reserve = call.reservation.as_ref().unwrap();
        let expected = (reserve.input_tokens as f64 * 10.0 + 100.0 * 20.0) / 1_000_000.0;
        assert!((reserve.estimated_cost_usd.unwrap() - expected).abs() < 1e-12);
        let mut legacy = pending(&s);
        legacy.reservation = None;
        store.begin_model_call(&s, &mut legacy).unwrap();
        assert!(register(
            &store,
            &s,
            &mut call,
            Limits {
                output_tokens: Some(10000),
                ..Default::default()
            },
            100
        )
        .is_err());
        assert!(register(
            &store,
            &s,
            &mut call,
            Limits {
                estimated_cost_usd: Some(1000.0),
                ..Default::default()
            },
            100
        )
        .is_err());
        assert!(register(
            &store,
            &s,
            &mut call,
            Limits {
                requests: Some(2),
                ..Default::default()
            },
            100
        )
        .is_ok());
    }
    #[test]
    fn historical_non_usd_or_priority_cost_is_not_treated_as_usd_and_old_json_still_loads() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut call = pending(&s);
        call.status = "response-received".into();
        call.estimated_cost = Some(0.5);
        call.metadata.pricing.as_mut().unwrap().currency = "EUR".into();
        assert!(totals(&[call.clone()]).cost.is_none());
        call.metadata = metadata();
        call.counts
            .notes
            .push("Requested service_tier: priority".into());
        assert!(totals(&[call.clone()]).cost.is_none());
        let mut raw = serde_json::to_value(&call).unwrap();
        raw.as_object_mut().unwrap().remove("reservation");
        assert!(serde_json::from_value::<Call>(raw)
            .unwrap()
            .reservation
            .is_none());
        assert!(reserve_cost(&call, 10, 100, true).is_none());
        call.status = "not-sent".into();
        assert_eq!(totals(&[call]).requests, 0);
    }
    #[test]
    fn two_connections_cannot_overbook_a_session_request_reservation() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut threads = Vec::new();
        for _ in 0..2 {
            let root = root.path().to_path_buf();
            let id = s.id.clone();
            let barrier = barrier.clone();
            threads.push(std::thread::spawn(move || {
                let store = Store::open(&root).unwrap();
                let s = store.session(&id).unwrap();
                let mut call = pending(&s);
                barrier.wait();
                register(
                    &store,
                    &s,
                    &mut call,
                    Limits {
                        requests: Some(1),
                        ..Default::default()
                    },
                    100,
                )
                .is_ok()
            }));
        }
        assert_eq!(
            threads
                .into_iter()
                .map(|t| t.join().unwrap())
                .filter(|ok| *ok)
                .count(),
            1
        );
        assert_eq!(
            store.usage_report(&s, Scope::Session).unwrap().calls.len(),
            1
        );
    }
}
