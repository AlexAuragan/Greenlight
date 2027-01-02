//! Per-dispatch usage ledger. Reported counts, estimates and unknowns stay distinct.
use crate::{
    provider::Completion,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};
use uuid::Uuid;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<crate::context_measurement::Window>,
    pub tokenizer: Option<String>,
    pub pricing: Option<Pricing>,
    pub pricing_note: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pricing {
    pub input_per_million: Option<f64>,
    pub cached_input_per_million: Option<f64>,
    pub output_per_million: Option<f64>,
    pub currency: String,
    pub source: String,
    pub effective_date: Option<String>,
    pub retrieved_at: Option<String>,
    pub cache_creation: Option<CacheCreationPricing>,
    #[serde(default)]
    pub tiers: Vec<PricingTier>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CacheCreationPricing {
    pub default_per_million: Option<f64>,
    pub five_minute_per_million: Option<f64>,
    pub one_hour_per_million: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PricingTier {
    /// Above this inclusive-base boundary, replace ALL base rates for the request.
    pub above_input_tokens: u64,
    pub input_per_million: Option<f64>,
    pub cached_input_per_million: Option<f64>,
    pub output_per_million: Option<f64>,
    pub cache_creation: Option<CacheCreationPricing>,
}

impl Pricing {
    pub fn freshness(&self, at: chrono::DateTime<chrono::Utc>) -> String {
        let date = self
            .retrieved_at
            .as_deref()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .map(|v| v.with_timezone(&chrono::Utc))
            .or_else(|| {
                self.effective_date
                    .as_deref()
                    .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
                    .and_then(|v| v.and_hms_opt(0, 0, 0))
                    .map(|v| v.and_utc())
            });
        match date {
            None => "unknown pricing age".into(),
            Some(date) if date > at + chrono::Duration::minutes(5) => {
                "future-dated pricing; cost unavailable".into()
            }
            Some(date) if at.signed_duration_since(date) > chrono::Duration::days(30) => {
                "stale pricing (>30 days); estimate needs review".into()
            }
            Some(_) if self.retrieved_at.is_some() => {
                "recent provider catalog snapshot; not an invoice".into()
            }
            Some(_) => {
                "configured rates; freshness based on effective date, not live verification".into()
            }
        }
    }
}

impl ModelMetadata {
    pub fn validate(&self) -> Result<()> {
        if let Some(window) = &self.context_window {
            window.validate()?;
        }
        if self
            .tokenizer
            .as_deref()
            .is_some_and(|v| !matches!(v, "cl100k_base" | "o200k_base"))
        {
            bail!("tokenizer must be cl100k_base or o200k_base; counts remain estimates");
        }
        if let Some(p) = &self.pricing {
            let mut rates = vec![
                p.input_per_million,
                p.cached_input_per_million,
                p.output_per_million,
            ];
            let mut creation = vec![p.cache_creation.as_ref()];
            let mut previous = None;
            for tier in &p.tiers {
                if previous.is_some_and(|v| tier.above_input_tokens <= v) {
                    bail!("pricing tiers must have strictly increasing above_input_tokens");
                }
                previous = Some(tier.above_input_tokens);
                rates.extend([
                    tier.input_per_million,
                    tier.cached_input_per_million,
                    tier.output_per_million,
                ]);
                creation.push(tier.cache_creation.as_ref());
            }
            for c in creation.into_iter().flatten() {
                rates.extend([
                    c.default_per_million,
                    c.five_minute_per_million,
                    c.one_hour_per_million,
                ]);
            }
            for rate in rates.into_iter().flatten() {
                if !rate.is_finite() || rate < 0.0 {
                    bail!("model prices must be finite and nonnegative");
                }
            }
            if p.currency.len() != 3
                || !p.currency.bytes().all(|v| v.is_ascii_uppercase())
                || p.source.trim().is_empty()
            {
                bail!("pricing requires a three-letter uppercase currency and a source");
            }
            if let Some(date) = &p.effective_date {
                chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .context("pricing effective_date must be YYYY-MM-DD")?;
            }
            if let Some(date) = &p.retrieved_at {
                chrono::DateTime::parse_from_rfc3339(date)
                    .context("pricing retrieved_at must be RFC3339")?;
            }
            if p.effective_date.is_none() && p.retrieved_at.is_none() {
                bail!("pricing requires effective_date or retrieved_at provenance");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TokenCount {
    pub value: Option<u64>,
    pub source: String,
}
impl TokenCount {
    fn unknown() -> Self {
        Self {
            value: None,
            source: "unknown".into(),
        }
    }
    fn reported(value: u64) -> Self {
        Self {
            value: Some(value),
            source: "provider".into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Counts {
    pub input: TokenCount,
    pub cached_input: TokenCount,
    #[serde(default = "TokenCount::unknown")]
    pub cache_creation: TokenCount,
    pub output: TokenCount,
    pub reasoning: Option<u64>,
    pub raw: Option<Value>,
    pub notes: Vec<String>,
}

fn estimate(model: &str, metadata: &ModelMetadata, text: &str) -> TokenCount {
    static CL: OnceLock<Option<tiktoken_rs::CoreBPE>> = OnceLock::new();
    static O: OnceLock<Option<tiktoken_rs::CoreBPE>> = OnceLock::new();
    let name = model.rsplit('/').next().unwrap_or(model);
    let encoding = metadata.tokenizer.as_deref().unwrap_or_else(|| {
        if ["gpt-4o", "gpt-4.1", "gpt-5", "o1", "o3", "o4"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            "o200k_base"
        } else {
            "cl100k_base"
        }
    });
    let bpe = if encoding == "o200k_base" {
        O.get_or_init(|| tiktoken_rs::o200k_base().ok())
    } else {
        CL.get_or_init(|| tiktoken_rs::cl100k_base().ok())
    };
    TokenCount {
        value: bpe
            .as_ref()
            .map(|bpe| bpe.encode_ordinary(text).len() as u64),
        source: format!("estimated:tiktoken:{encoding}"),
    }
}

impl Counts {
    #[cfg(test)]
    pub fn estimated(model: &str, metadata: &ModelMetadata, messages: &[Value]) -> Self {
        Self::estimated_serialized(
            model,
            metadata,
            &serde_json::to_string(messages).unwrap_or_default(),
        )
    }
    pub(crate) fn estimated_serialized(
        model: &str,
        metadata: &ModelMetadata,
        messages: &str,
    ) -> Self {
        Self {input:estimate(model,metadata,messages),cached_input:TokenCount::unknown(),cache_creation:TokenCount::unknown(),output:TokenCount::unknown(),reasoning:None,raw:None,notes:vec!["Fallback counts tokenize serialized messages; model chat templates and billing may differ. Cache usage cannot be inferred.".into()]}
    }
    pub fn finish(&mut self, model: &str, metadata: &ModelMetadata, response: &Completion) {
        if let Ok(content) = &response.content {
            self.output = estimate(model, metadata, content);
        }
        self.raw = response.raw_usage.clone();
        let Some(raw) = &self.raw else { return };
        if let Some(created) = raw
            .get("cache_creation_input_tokens")
            .and_then(Value::as_u64)
        {
            self.cache_creation = TokenCount::reported(created);
        }
        let input = raw
            .get("prompt_tokens")
            .and_then(Value::as_u64)
            .or_else(|| raw.get("input_tokens").and_then(Value::as_u64));
        let output = raw
            .get("completion_tokens")
            .and_then(Value::as_u64)
            .or_else(|| raw.get("output_tokens").and_then(Value::as_u64));
        let cached = raw
            .pointer("/prompt_tokens_details/cached_tokens")
            .and_then(Value::as_u64)
            .or_else(|| {
                raw.pointer("/input_tokens_details/cached_tokens")
                    .and_then(Value::as_u64)
            })
            .or_else(|| raw.get("prompt_cache_hit_tokens").and_then(Value::as_u64))
            .or_else(|| raw.get("cached_tokens").and_then(Value::as_u64))
            .or_else(|| raw.get("cache_read_input_tokens").and_then(Value::as_u64));
        if let Some(input) = input {
            // Native Anthropic input_tokens excludes cached read/creation;
            // OpenAI-compatible prompt_tokens already includes cached input.
            let total = if raw.get("prompt_tokens").is_none()
                && (raw.get("cache_read_input_tokens").is_some()
                    || raw.get("cache_creation_input_tokens").is_some())
            {
                let component = |name: &str| raw.get(name).map_or(Some(0), Value::as_u64);
                component("cache_read_input_tokens")
                    .and_then(|read| input.checked_add(read))
                    .and_then(|v| {
                        component("cache_creation_input_tokens")
                            .and_then(|created| v.checked_add(created))
                    })
            } else {
                Some(input)
            };
            if let Some(total) = total {
                self.input = TokenCount::reported(total);
            } else {
                self.notes.push(
                    "Invalid or overflowing provider input total; fallback estimate retained."
                        .into(),
                );
            }
        }
        if let Some(output) = output {
            self.output = TokenCount::reported(output);
        }
        if let Some(cached) = cached {
            if self.input.source != "provider"
                || self.input.value.is_some_and(|input| cached <= input)
            {
                self.cached_input = TokenCount::reported(cached);
                if self.input.source != "provider"
                    && self.input.value.is_some_and(|input| cached > input)
                {
                    self.notes.push("Reported cached input exceeds the fallback input estimate; cost remains unavailable.".into());
                }
            } else {
                self.notes.push("Cached-input report cannot be reconciled with reported total input; cache usage remains unknown.".into());
            }
        }
        self.reasoning = raw
            .pointer("/completion_tokens_details/reasoning_tokens")
            .and_then(Value::as_u64);
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Call {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<crate::context_child::Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::context_measurement::Measurement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservation: Option<crate::model_budget::Reservation>,
    pub id: String,
    pub started_at_utc: String,
    pub created_event: Option<i64>,
    pub session: String,
    pub branch: String,
    pub attempt: Option<String>,
    pub step: String,
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager_snapshot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
    pub provider: String,
    pub model: String,
    pub response_id: Option<String>,
    pub response_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    pub status: String,
    pub counts: Counts,
    pub metadata: ModelMetadata,
    pub estimated_cost: Option<f64>,
}

impl Call {
    #[cfg(test)]
    pub fn new(
        s: &Session,
        step: &str,
        purpose: &str,
        model: &str,
        provider: &str,
        metadata: ModelMetadata,
        messages: &[Value],
    ) -> Self {
        let counts = Counts::estimated(model, &metadata, messages);
        Self::with_counts(s, step, purpose, model, provider, metadata, counts)
    }
    pub(crate) fn from_prepared(
        s: &Session,
        step: &str,
        purpose: &str,
        model: &str,
        provider: &str,
        metadata: ModelMetadata,
        input: &crate::prepared_input::PreparedInput<'_>,
    ) -> Self {
        let counts = Counts::estimated_serialized(model, &metadata, input.json());
        Self::with_counts(s, step, purpose, model, provider, metadata, counts)
    }
    fn with_counts(
        s: &Session,
        step: &str,
        purpose: &str,
        model: &str,
        provider: &str,
        metadata: ModelMetadata,
        mut counts: Counts,
    ) -> Self {
        if let Some(p) = &metadata.pricing {
            counts.notes.push(p.freshness(chrono::Utc::now()));
        }
        if let Some(note) = &metadata.pricing_note {
            counts.notes.push(note.clone());
        }
        Self {
            actor: None,
            context: None,
            reservation: None,
            id: Uuid::new_v4().to_string(),
            started_at_utc: chrono::Utc::now().to_rfc3339(),
            created_event: None,
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            attempt: None,
            step: step.into(),
            purpose: purpose.into(),
            manager_message_id: None,
            manager_snapshot_id: None,
            provider_profile: None,
            provider: provider.into(),
            model: model.into(),
            response_id: None,
            response_model: None,
            finish_reason: None,
            status: "started-or-interrupted".into(),
            counts,
            metadata,
            estimated_cost: None,
        }
    }
    pub fn finish(&mut self, response: &Completion) {
        self.status = if response.content.is_ok() {
            "response-received"
        } else {
            "failed-response"
        }
        .into();
        self.response_id = response.response_id.clone();
        self.response_model = response.response_model.clone();
        self.finish_reason = response.finish_reason.clone();
        self.counts.finish(&self.model, &self.metadata, response);
        if self
            .response_model
            .as_ref()
            .is_some_and(|model| model != &self.model)
        {
            self.counts.notes.push(
                "Returned model differs from requested model; configured price was not applied."
                    .into(),
            );
        }
        self.estimated_cost = self.cost();
    }
    fn cost(&self) -> Option<f64> {
        let p = self.metadata.pricing.as_ref()?;
        if self
            .response_model
            .as_ref()
            .is_some_and(|m| m != &self.model)
        {
            return None;
        }
        let input = self.counts.input.value?;
        let output = self.counts.output.value?;
        let at = chrono::DateTime::parse_from_rfc3339(&self.started_at_utc)
            .ok()?
            .with_timezone(&chrono::Utc);
        if p.freshness(at).starts_with("future") {
            return None;
        }
        // Context tiers apply to the whole request, never marginal token bands.
        // An estimated input count cannot safely select a paid context tier.
        if !p.tiers.is_empty() && self.counts.input.source != "provider" {
            return None;
        }
        let tier = p.tiers.iter().rev().find(|t| input > t.above_input_tokens);
        let (input_rate, cached_rate, output_rate, creation_rates) = match tier {
            Some(t) => (
                t.input_per_million?,
                t.cached_input_per_million,
                t.output_per_million?,
                t.cache_creation.as_ref(),
            ),
            None => (
                p.input_per_million?,
                p.cached_input_per_million,
                p.output_per_million?,
                p.cache_creation.as_ref(),
            ),
        };
        let (created, creation_cost) =
            cache_creation_cost(self.counts.raw.as_ref(), creation_rates)?;
        let cost = if let Some(cached) = self.counts.cached_input.value {
            (input.checked_sub(cached)?.checked_sub(created)? as f64) * input_rate
                + (cached as f64) * if cached == 0 { 0.0 } else { cached_rate? }
        } else if cached_rate == Some(input_rate) {
            (input.checked_sub(created)? as f64) * input_rate
        } else {
            return None;
        };
        let cost = (cost + creation_cost + (output as f64) * output_rate) / 1_000_000.0;
        cost.is_finite().then_some(cost)
    }
}

fn cache_creation_cost(
    raw: Option<&Value>,
    rates: Option<&CacheCreationPricing>,
) -> Option<(u64, f64)> {
    let Some(raw) = raw else {
        return Some((0, 0.0));
    };
    let field = |v: &Value, key: &str| v.get(key).map_or(Some(0), Value::as_u64);
    let created = field(raw, "cache_creation_input_tokens")?;
    let detail = raw.get("cache_creation");
    if let Some(detail) = detail.filter(|v| !v.is_null()) {
        if !detail.is_object() {
            return None;
        }
        let short = field(detail, "ephemeral_5m_input_tokens")?;
        let long = field(detail, "ephemeral_1h_input_tokens")?;
        if short.checked_add(long)? != created {
            return None;
        }
        let cost = |n, rate: Option<f64>| {
            if n == 0 {
                Some(0.0)
            } else {
                Some(n as f64 * rate?)
            }
        };
        return Some((
            created,
            cost(short, rates.and_then(|r| r.five_minute_per_million))?
                + cost(long, rates.and_then(|r| r.one_hour_per_million))?,
        ));
    }
    if created == 0 {
        Some((0, 0.0))
    } else {
        Some((created, created as f64 * rates?.default_per_million?))
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct TokenTotals {
    pub reported: u64,
    pub estimated: u64,
    pub estimated_requests: u64,
    pub unknown_requests: u64,
}
impl TokenTotals {
    fn add(&mut self, count: &TokenCount) {
        match count.value {
            Some(v) if count.source == "provider" => {
                self.reported = self.reported.saturating_add(v)
            }
            Some(v) => {
                self.estimated = self.estimated.saturating_add(v);
                self.estimated_requests += 1;
            }
            None => self.unknown_requests += 1,
        }
    }
    fn label(&self) -> String {
        format!(
            "{} reported + {} estimated; {} unknown",
            self.reported, self.estimated, self.unknown_requests
        )
    }
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Totals {
    pub requests: u64,
    pub input: TokenTotals,
    pub cached_input: TokenTotals,
    pub output: TokenTotals,
    #[serde(default)]
    pub cache_creation: TokenTotals,
    pub estimated_cost_by_currency: BTreeMap<String, f64>,
    pub incomplete_cost_requests: u64,
    #[serde(default)]
    pub stale_pricing_requests: u64,
}
impl Totals {
    fn add(&mut self, call: &Call) {
        self.requests += 1;
        self.input.add(&call.counts.input);
        self.cached_input.add(&call.counts.cached_input);
        self.output.add(&call.counts.output);
        self.cache_creation.add(&call.counts.cache_creation);
        if call
            .counts
            .notes
            .iter()
            .any(|n| n.starts_with("stale pricing"))
        {
            self.stale_pricing_requests += 1;
        }
        if let (Some(cost), Some(price)) = (call.estimated_cost, &call.metadata.pricing) {
            *self
                .estimated_cost_by_currency
                .entry(price.currency.clone())
                .or_default() += cost;
        } else {
            self.incomplete_cost_requests += 1;
        }
    }
    pub fn compact(&self) -> String {
        if self.requests == 0 {
            return "Usage: no recorded requests; historical calls are not backfilled".into();
        }
        let count = |t: &TokenTotals| {
            format!(
                "{}{}{}",
                t.reported.saturating_add(t.estimated),
                if t.estimated_requests > 0 { "~" } else { "" },
                if t.unknown_requests > 0 { "+?" } else { "" }
            )
        };
        format!(
            "Usage: in {} cache {} out {} | ~ estimate, ? unknown | usage command",
            count(&self.input),
            count(&self.cached_input),
            count(&self.output)
        )
    }
}

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Scope {
    Session,
    Branch,
    Visible,
}
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub scope: String,
    pub session: String,
    pub branch: String,
    pub totals: Totals,
    pub by_model: BTreeMap<String, Totals>,
    pub by_attempt: BTreeMap<String, Totals>,
    pub calls: Vec<Call>,
}
impl Report {
    pub fn display(&self) -> String {
        let costs = |total: &Totals| {
            let mut text = total
                .estimated_cost_by_currency
                .iter()
                .map(|(currency, cost)| format!("{currency} {cost:.8} estimated"))
                .collect::<Vec<_>>()
                .join(", ");
            if text.is_empty() {
                text = "unavailable".into();
            }
            format!(
                "{text}; {} incomplete-cost requests",
                total.incomplete_cost_requests
            )
        };
        let mut text=format!("Usage scope: {}\nSession: {}\nBranch: {}\nRequests: {}\nInput: {}\nCached input (subset of input): {}\nOutput: {}\n",self.scope,self.session,self.branch,self.totals.requests,self.totals.input.label(),self.totals.cached_input.label(),self.totals.output.label());
        text.push_str(&format!(
            "Cache creation (subset of input): {}\nRequests with stale pricing snapshots: {}\n",
            self.totals.cache_creation.label(),
            self.totals.stale_pricing_requests
        ));
        for (currency, cost) in &self.totals.estimated_cost_by_currency {
            text.push_str(&format!("Estimated cost subtotal: {currency} {cost:.8}\n"));
        }
        if self.totals.requests > 0 && self.totals.estimated_cost_by_currency.is_empty() {
            text.push_str(
                "Estimated cost: unavailable (missing usage/rates or unsupported billing rules).\n",
            );
        }
        text.push_str(&format!("Requests with incomplete/unknown cost: {}\nConfigured rates are snapshots, not live-verified prices or provider invoices.\nHistorical calls predating the ledger are not backfilled.\n",self.totals.incomplete_cost_requests));
        for (model, total) in &self.by_model {
            text.push_str(&format!(
                "Model {model}: {} requests; input [{}], cache [{}], output [{}]\n",
                total.requests,
                total.input.label(),
                total.cached_input.label(),
                total.output.label()
            ));
            text.push_str(&format!("  Cost subtotal: {}\n", costs(total)));
        }
        for (attempt, total) in &self.by_attempt {
            text.push_str(&format!("Attempt {attempt}: {} requests; input [{}], cache [{}], output [{}]\n  Cost subtotal: {}\n",total.requests,total.input.label(),total.cached_input.label(),total.output.label(),costs(total)));
        }
        let mut snapshots = BTreeSet::new();
        for call in &self.calls {
            if let Some(p) = &call.metadata.pricing {
                snapshots.insert(format!(
                    "{}: source {}; effective {}; retrieved {}; {}",
                    call.model,
                    p.source,
                    p.effective_date.as_deref().unwrap_or("unknown"),
                    p.retrieved_at.as_deref().unwrap_or("not retrieved"),
                    call.counts
                        .notes
                        .iter()
                        .filter(|n| n.contains("pricing")
                            || n.contains("catalog")
                            || n.contains("configured"))
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            } else if let Some(note) = &call.metadata.pricing_note {
                snapshots.insert(format!("{}: {note}", call.model));
            }
        }
        if !snapshots.is_empty() {
            text.push_str(
                "Pricing snapshots at dispatch (historical estimates are not repriced):\n",
            );
            for line in snapshots {
                text.push_str(&format!("  {line}\n"));
            }
        }
        text
    }
}

impl Store {
    pub fn begin_model_call(&self, s: &Session, call: &mut Call) -> Result<()> {
        // Manager questions observe an attempt but do not execute inside it.
        call.attempt = if call.purpose == "manager" {
            None
        } else {
            self.db.query_row("SELECT id FROM step_attempts WHERE session=?1 AND branch=?2 AND step=?3 ORDER BY start_event DESC LIMIT 1",params![s.id,s.active_branch,call.step],|r|r.get(0)).optional()?
        };
        let tx = if self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        let event = self.event(s, Some(&call.step), "model.call-started", &call.id)?;
        call.created_event = Some(event);
        self.db.execute("INSERT INTO model_calls(id,session,branch,created_event,payload) VALUES (?1,?2,?3,?4,?5)",params![call.id,s.id,s.active_branch,event,serde_json::to_string(call)?])?;
        if let Some(tx) = tx {
            tx.commit()?;
        }
        Ok(())
    }
    pub fn finish_model_call(&self, s: &Session, call: &Call) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        // One internal ID per actual dispatch; re-reporting never adds a charge.
        let changed = self.db.execute(
            "UPDATE model_calls SET payload=?2 WHERE id=?1 AND session=?3 AND branch=?4",
            params![call.id, serde_json::to_string(call)?, s.id, s.active_branch],
        )?;
        if changed != 1 {
            bail!("model usage request record is missing");
        }
        self.event(s, Some(&call.step), "model.usage", &call.id)?;
        tx.commit()?;
        Ok(())
    }
    /// Request-only enforcement reads ledger status, without materializing accounting reports.
    /// The caller holds the immediate dispatch transaction, including the subsequent insert.
    pub(crate) fn session_request_count(&self, s: &Session) -> Result<u64> {
        let (count, bytes, largest, requests, invalid): (usize, usize, usize, u64, usize) =
            self.db.query_row(
                "SELECT count(*), coalesce(sum(octet_length(payload)+96),0),
                 coalesce(max(octet_length(payload)),0),
                 coalesce(sum(CASE WHEN json_valid(payload) THEN
                   CASE WHEN json_type(payload,'$.status')='text'
                     THEN json_extract(payload,'$.status') != 'not-sent' ELSE 0 END
                   ELSE 0 END),0),
                 coalesce(sum(CASE WHEN json_valid(payload) THEN
                   CASE WHEN json_type(payload,'$.status')='text' THEN 0 ELSE 1 END
                   ELSE 1 END),0)
                 FROM model_calls WHERE session=?1",
                [&s.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;
        if count > self.limits.history_events || largest > self.limits.blob_bytes {
            bail!(
                "Usage exceeds limits.history_events/blob_bytes; no partial totals were computed"
            );
        }
        crate::resource_limits::Budget::new(self.limits.materialized_bytes).charge(bytes)?;
        if invalid != 0 {
            bail!("invalid persisted usage request status");
        }
        Ok(requests)
    }
    /// One validated ledger record at a time, in the same order as full accounting.
    /// No report groups or retained call vector are needed for enforcement/status.
    pub(crate) fn session_model_budget_totals(
        &self,
        s: &Session,
    ) -> Result<crate::model_budget::Totals> {
        self.check_session_usage_limits(s)?;
        let mut query = self
            .db
            .prepare("SELECT payload FROM model_calls WHERE session=?1 ORDER BY created_event")?;
        let mut rows = query.query([&s.id])?;
        let mut total = crate::model_budget::Totals::empty();
        while let Some(row) = rows.next()? {
            let payload = row.get_ref(0)?.as_str()?;
            let call: Call =
                serde_json::from_str(payload).context("invalid persisted usage record")?;
            total.add(&call);
        }
        Ok(total)
    }

    /// Shared policy preflight before any full ledger payload is materialized.
    pub(crate) fn check_session_usage_limits(&self, s: &Session) -> Result<()> {
        let (count, bytes, largest): (usize, usize, usize) = self.db.query_row(
            "SELECT count(*),coalesce(sum(octet_length(payload)+96),0),coalesce(max(octet_length(payload)),0) FROM model_calls WHERE session=?1", [&s.id],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        if count > self.limits.history_events || largest > self.limits.blob_bytes {
            bail!(
                "Usage exceeds limits.history_events/blob_bytes; no partial totals were computed"
            );
        }
        crate::resource_limits::Budget::new(self.limits.materialized_bytes).charge(bytes)?;
        Ok(())
    }
    pub fn usage_report(&self, s: &Session, scope: Scope) -> Result<Report> {
        let history = if matches!(scope, Scope::Visible) {
            Some(self.history(s)?)
        } else {
            None
        };
        self.usage_report_from_history(s, scope, history.as_deref().map_or(&[], Vec::as_slice))
    }
    pub(crate) fn usage_report_from_history(
        &self,
        s: &Session,
        scope: Scope,
        history: &[(i64, String, String, String)],
    ) -> Result<Report> {
        let visible = matches!(scope, Scope::Visible)
            .then(|| history.iter().map(|event| event.0).collect::<BTreeSet<_>>());
        self.check_session_usage_limits(s)?;
        let mut query=self.db.prepare("SELECT branch,created_event,payload FROM model_calls WHERE session=?1 ORDER BY created_event")?;
        let rows = query.query_map([&s.id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut report = Report {
            scope: match scope {
                Scope::Session => "session spending, all branches",
                Scope::Branch => "current branch spending only",
                Scope::Visible => {
                    "visible ancestry, includes inherited calls without adding charges"
                }
            }
            .into(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            totals: Totals::default(),
            by_model: BTreeMap::new(),
            by_attempt: BTreeMap::new(),
            calls: Vec::new(),
        };
        for row in rows {
            let (branch, event, payload) = row?;
            if matches!(scope, Scope::Branch) && branch != s.active_branch {
                continue;
            }
            if visible.as_ref().is_some_and(|v| !v.contains(&event)) {
                continue;
            }
            let call: Call =
                serde_json::from_str(&payload).context("invalid persisted usage record")?;
            report.totals.add(&call);
            report
                .by_model
                .entry(format!("{} / {}", call.provider, call.model))
                .or_default()
                .add(&call);
            report
                .by_attempt
                .entry(call.attempt.clone().unwrap_or_else(|| "unassigned".into()))
                .or_default()
                .add(&call);
            report.calls.push(call);
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::Engine, provider::Script};
    use serde_json::json;
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    fn metadata() -> ModelMetadata {
        ModelMetadata {
            context_window: None,
            pricing_note: None,
            tokenizer: Some("cl100k_base".into()),
            pricing: Some(Pricing {
                input_per_million: Some(2.0),
                cached_input_per_million: Some(0.5),
                output_per_million: Some(10.0),
                currency: "USD".into(),
                source: "test fixture, not actual provider prices".into(),
                effective_date: Some("2026-11-14".into()),
                retrieved_at: None,
                cache_creation: None,
                tiers: Vec::new(),
            }),
        }
    }
    fn call(s: &Session) -> Call {
        Call::new(
            s,
            "work",
            "coding",
            "fixture",
            "https://provider.invalid",
            metadata(),
            &[json!({"role":"user","content":"hello"})],
        )
    }
    fn response(raw: Value) -> Completion {
        Completion {
            failure: None,
            content: Ok("hello world".into()),
            raw_usage: Some(raw),
            response_id: Some("response-fixture".into()),
            response_model: None,
            finish_reason: None,
        }
    }
    fn usage() -> Value {
        json!({"prompt_tokens":100,"prompt_tokens_details":{"cached_tokens":40},"completion_tokens":20,"completion_tokens_details":{"reasoning_tokens":5}})
    }

    #[test]
    fn finish_reason_roundtrips_and_older_accounting_remains_readable() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "work").unwrap();
        let mut record = call(&session);
        let mut reply = response(usage());
        reply.finish_reason = Some("length".into());
        record.finish(&reply);
        let mut value = serde_json::to_value(&record).unwrap();
        assert_eq!(
            serde_json::from_value::<Call>(value.clone())
                .unwrap()
                .finish_reason
                .as_deref(),
            Some("length")
        );
        value.as_object_mut().unwrap().remove("finish_reason");
        assert!(serde_json::from_value::<Call>(value)
            .unwrap()
            .finish_reason
            .is_none());
    }

    #[test]
    fn reported_cached_tokens_are_a_subset_and_reasoning_is_not_added_twice() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut record = call(&s);
        record.finish(&response(usage()));
        assert_eq!(record.counts.input.value, Some(100));
        assert_eq!(record.counts.cached_input.value, Some(40));
        assert_eq!(record.counts.output.value, Some(20));
        assert_eq!(record.counts.reasoning, Some(5));
        assert_eq!(record.counts.input.source, "provider");
        assert!((record.estimated_cost.unwrap() - 0.00034).abs() < 1e-12);
    }

    #[test]
    fn fallback_tokenization_never_fabricates_cache_hits_or_free_usage() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut record = call(&s);
        record.finish(&Completion {
            failure: None,
            content: Ok("Bonjour 世界".into()),
            raw_usage: None,
            response_id: None,
            response_model: None,
            finish_reason: None,
        });
        assert!(record
            .counts
            .input
            .source
            .starts_with("estimated:tiktoken:"));
        assert!(record.counts.input.value.unwrap() > 0 && record.counts.output.value.unwrap() > 0);
        assert!(record.counts.cached_input.value.is_none());
        assert!(record.estimated_cost.is_none());
        record
            .metadata
            .pricing
            .as_mut()
            .unwrap()
            .cached_input_per_million = Some(2.0);
        assert!(record.cost().is_some()); // Cache uncertainty cannot affect identical rates.
    }

    #[test]
    fn provider_variations_and_invalid_cache_usage_are_explicit() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut record = call(&s);
        record.finish(&response(json!({"input_tokens":60,"cache_read_input_tokens":40,"cache_creation_input_tokens":10,"output_tokens":20})));
        assert_eq!(record.counts.input.value, Some(110));
        assert_eq!(record.counts.cached_input.value, Some(40));
        assert!(record.estimated_cost.is_none());
        let mut invalid = call(&s);
        invalid.finish(&response(
            json!({"prompt_tokens":10,"cached_tokens":100,"completion_tokens":20}),
        ));
        assert!(invalid.counts.cached_input.value.is_none());
        assert!(invalid.estimated_cost.is_none());
        assert!(invalid
            .counts
            .notes
            .iter()
            .any(|note| note.contains("cannot be reconciled")));
        let mut deepseek = call(&s);
        deepseek.finish(&response(
            json!({"prompt_tokens":100,"prompt_cache_hit_tokens":40,"completion_tokens":20}),
        ));
        assert_eq!(deepseek.counts.cached_input.value, Some(40));
        let mut responses_api = call(&s);
        responses_api.finish(&response(json!({"input_tokens":100,"input_tokens_details":{"cached_tokens":40},"output_tokens":20})));
        assert_eq!(responses_api.counts.input.value, Some(100));
        assert_eq!(responses_api.counts.cached_input.value, Some(40));
        let mut partial = call(&s);
        partial.finish(&response(
            json!({"cached_tokens":40,"completion_tokens":20}),
        ));
        assert_eq!(partial.counts.cached_input.value, Some(40));
        assert_eq!(partial.counts.cached_input.source, "provider");
        assert!(partial.counts.input.source.starts_with("estimated"));
    }

    #[test]
    fn bad_input_totals_do_not_discard_valid_output_or_apply_an_alias_price() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "work").unwrap();
        let mut record = call(&session);
        record.finish(&response(
            json!({"input_tokens":u64::MAX,"cache_read_input_tokens":40,"output_tokens":20}),
        ));
        assert!(record.counts.input.source.starts_with("estimated"));
        assert_eq!(record.counts.output.value, Some(20));
        assert_eq!(record.counts.output.source, "provider");
        let mut alias = call(&session);
        let mut reply = response(usage());
        reply.response_model = Some("different-model".into());
        alias.finish(&reply);
        assert!(alias.estimated_cost.is_none());
        let mut missing_rate = call(&session);
        missing_rate
            .metadata
            .pricing
            .as_mut()
            .unwrap()
            .output_per_million = None;
        missing_rate.finish(&response(usage()));
        assert!(missing_rate.estimated_cost.is_none());
    }

    #[test]
    fn configured_metadata_loads_and_missing_metadata_remains_unknown() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("greenlight.yaml");
        fs::write(&path,"provider:\n  model: fixture\n  model_metadata:\n    fixture:\n      tokenizer: cl100k_base\n      pricing:\n        input_per_million: 2\n        cached_input_per_million: 0.5\n        output_per_million: 10\n        currency: USD\n        source: test-fixture\n        effective_date: '2026-11-14'\n").unwrap();
        let cfg = crate::config::load_config(root.path()).unwrap();
        assert_eq!(
            cfg.provider.model_metadata["fixture"]
                .pricing
                .as_ref()
                .unwrap()
                .input_per_million,
            Some(2.0)
        );
        let text = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            text.replace("input_per_million: 2", "input_per_million: -2"),
        )
        .unwrap();
        assert!(crate::config::load_config(root.path()).is_err());
        ModelMetadata::default().validate().unwrap();
        let estimated = estimate("gpt-4o", &ModelMetadata::default(), "hello");
        assert!(estimated.source.contains("o200k_base"));
        assert!(estimated.value.unwrap() > 0);
    }

    #[test]
    fn usage_survives_api_errors_and_missing_response_content() {
        for status in [200, 429] {
            let raw = json!({"id":"fixture","usage":usage(),"error":{"message":"fixture error"}})
                .to_string();
            let parsed = Completion::parse(status, &raw).unwrap();
            assert!(parsed.content.is_err());
            let root = tempfile::tempdir().unwrap();
            let store = Store::open(root.path()).unwrap();
            let s = store.create("demo", "goal", "work").unwrap();
            let mut record = call(&s);
            record.finish(&parsed);
            assert_eq!(record.counts.output.value, Some(20));
            assert_eq!(record.status, "failed-response");
        }
        assert!(Completion::parse(502, "not-json").unwrap().content.is_err());
    }

    #[test]
    fn pricing_requires_valid_rates_and_provenance() {
        metadata().validate().unwrap();
        for rate in [-1.0, f64::INFINITY, f64::NAN] {
            let mut m = metadata();
            m.pricing.as_mut().unwrap().input_per_million = Some(rate);
            assert!(m.validate().is_err());
        }
        let mut m = metadata();
        m.pricing.as_mut().unwrap().effective_date = Some("yesterday".into());
        assert!(m.validate().is_err());
        let mut m = metadata();
        m.tokenizer = Some("invented".into());
        assert!(m.validate().is_err());
        let mut m = metadata();
        m.pricing.as_mut().unwrap().source = String::new();
        assert!(m.validate().is_err());
    }

    #[test]
    fn context_tiers_replace_whole_request_rates_and_cache_creation_is_not_double_billed() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let mut r = call(&s);
        r.metadata
            .pricing
            .as_mut()
            .unwrap()
            .tiers
            .push(PricingTier {
                above_input_tokens: 100,
                input_per_million: Some(4.0),
                cached_input_per_million: Some(1.0),
                output_per_million: Some(20.0),
                cache_creation: None,
            });
        r.finish(&response(
            json!({"prompt_tokens":100,"cached_tokens":0,"completion_tokens":10}),
        ));
        assert!((r.estimated_cost.unwrap() - 0.0003).abs() < 1e-12);
        r.finish(&response(
            json!({"prompt_tokens":101,"cached_tokens":0,"completion_tokens":10}),
        ));
        assert!((r.estimated_cost.unwrap() - 0.000604).abs() < 1e-12);
        let mut fallback = call(&s);
        fallback.metadata = r.metadata.clone();
        fallback.finish(&response(json!({"cached_tokens":0,"completion_tokens":10})));
        assert!(fallback.estimated_cost.is_none());
        let mut r = call(&s);
        r.metadata.pricing.as_mut().unwrap().cache_creation = Some(CacheCreationPricing {
            default_per_million: Some(3.0),
            five_minute_per_million: Some(3.0),
            one_hour_per_million: Some(4.0),
        });
        r.finish(&response(json!({"input_tokens":60,"cache_read_input_tokens":40,"cache_creation_input_tokens":10,"output_tokens":20})));
        assert_eq!(r.counts.input.value, Some(110));
        assert_eq!(r.counts.cache_creation.value, Some(10));
        assert!((r.estimated_cost.unwrap() - 0.00037).abs() < 1e-12);
        r.finish(&response(json!({"input_tokens":60,"cache_read_input_tokens":40,"cache_creation_input_tokens":10,"cache_creation":{"ephemeral_5m_input_tokens":6,"ephemeral_1h_input_tokens":4},"output_tokens":20})));
        assert!((r.estimated_cost.unwrap() - 0.000374).abs() < 1e-12);
        r.finish(&response(json!({"input_tokens":60,"cache_read_input_tokens":40,"cache_creation_input_tokens":10,"cache_creation":{"ephemeral_5m_input_tokens":6,"ephemeral_1h_input_tokens":5},"output_tokens":20})));
        assert!(r.estimated_cost.is_none());
        let mut p = r.metadata.clone();
        p.pricing.as_mut().unwrap().tiers = vec![
            PricingTier {
                above_input_tokens: 100,
                input_per_million: None,
                cached_input_per_million: None,
                output_per_million: None,
                cache_creation: None,
            },
            PricingTier {
                above_input_tokens: 100,
                input_per_million: None,
                cached_input_per_million: None,
                output_per_million: None,
                cache_creation: None,
            },
        ];
        assert!(p.validate().is_err());
    }

    #[test]
    fn freshness_is_automatic_and_old_ledgers_remain_readable() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-14T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let mut p = metadata().pricing.unwrap();
        assert!(p.freshness(now).contains("configured"));
        p.effective_date = Some("2026-09-01".into());
        assert!(p.freshness(now).starts_with("stale"));
        p.retrieved_at = Some("2026-11-14T10:00:00Z".into());
        assert!(p.freshness(now).contains("recent"));
        p.retrieved_at = Some("2026-12-01T00:00:00Z".into());
        assert!(p.freshness(now).starts_with("future"));
        let old = r#"{"tokenizer":null,"pricing":{"input_per_million":2.0,"cached_input_per_million":0.5,"output_per_million":10.0,"currency":"USD","source":"fixture","effective_date":"2026-11-14"}}"#;
        let m: ModelMetadata = serde_json::from_str(old).unwrap();
        m.validate().unwrap();
        assert!(m.pricing.unwrap().tiers.is_empty());
    }

    #[test]
    fn ledger_deduplicates_reporting_and_separates_fork_spending() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut s = store.create("demo", "goal", "work").unwrap();
        let parent = s.active_branch.clone();
        store
            .begin_attempt(&s, "work", "definition", "fixture")
            .unwrap();
        let mut first = call(&s);
        store.begin_model_call(&s, &mut first).unwrap();
        first.finish(&response(usage()));
        store.finish_model_call(&s, &first).unwrap();
        store.finish_model_call(&s, &first).unwrap();
        assert_eq!(
            store
                .usage_report(&s, Scope::Session)
                .unwrap()
                .totals
                .requests,
            1
        );
        let cutoff = store
            .event(&s, Some("work"), "step.completed", "done")
            .unwrap();
        store.fork(&mut s, cutoff, "work").unwrap();
        assert_eq!(
            store
                .usage_report(&s, Scope::Branch)
                .unwrap()
                .totals
                .requests,
            0
        );
        assert_eq!(
            store
                .usage_report(&s, Scope::Visible)
                .unwrap()
                .totals
                .requests,
            1
        );
        store
            .begin_attempt(&s, "work", "definition", "fixture")
            .unwrap();
        let mut second = call(&s);
        second.metadata.pricing.as_mut().unwrap().input_per_million = Some(4.0);
        store.begin_model_call(&s, &mut second).unwrap();
        second.finish(&response(usage()));
        store.finish_model_call(&s, &second).unwrap();
        assert_eq!(
            store
                .usage_report(&s, Scope::Branch)
                .unwrap()
                .totals
                .requests,
            1
        );
        assert_eq!(
            store
                .usage_report(&s, Scope::Session)
                .unwrap()
                .totals
                .requests,
            2
        );
        store.switch_branch(&mut s, &parent, "work").unwrap();
        assert_eq!(
            store
                .usage_report(&s, Scope::Visible)
                .unwrap()
                .totals
                .requests,
            1
        );
        drop(store);
        let store = Store::open(root.path()).unwrap();
        let report = store.usage_report(&s, Scope::Session).unwrap();
        assert_eq!(
            report.calls[0]
                .metadata
                .pricing
                .as_ref()
                .unwrap()
                .input_per_million,
            Some(2.0)
        );
        assert_eq!(
            report.calls[1]
                .metadata
                .pricing
                .as_ref()
                .unwrap()
                .input_per_million,
            Some(4.0)
        );
        assert_eq!(report.by_attempt.len(), 2);
        assert!((report.totals.estimated_cost_by_currency["USD"] - 0.00080).abs() < 1e-12);
    }

    #[test]
    fn interrupted_requests_remain_unknown_after_reopening() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        store.begin_model_call(&s, &mut call(&s)).unwrap();
        drop(store);
        let store = Store::open(root.path()).unwrap();
        let report = store.usage_report(&s, Scope::Session).unwrap();
        assert_eq!(report.totals.requests, 1);
        assert_eq!(report.totals.output.unknown_requests, 1);
        assert_eq!(report.totals.incomplete_cost_requests, 1);
        assert_eq!(report.calls[0].status, "started-or-interrupted");
    }

    #[tokio::test]
    async fn all_engine_call_purposes_and_protocol_errors_are_accounted_for() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(root.path().join("greenlight.yaml"),"provider:\n  model: fixture\n  base_url: https://user:fixture-password@example.invalid/v1?key=fixture-secret\n").unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(folder.join("work.md"),"---\nid: work\ntools: []\nverification:\n  type: agent\n  prompt: review.md\ndeviations:\n  - id: blocker\n    action: pause\n    prompt: review.md\n---\nFixture\n").unwrap();
        fs::write(folder.join("review.md"), "Review fixture").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        engine
            .cfg
            .provider
            .model_metadata
            .insert("fixture".into(), metadata());
        let responses = [
            "invalid protocol",
            "action: deviation\ndeviation_id: blocker\nsummary: fixture",
            "detected: false\nreason: unsupported",
            "action: artifact\nname: report.md\ncontent: evidence",
            "action: finish",
            "passed: true\nreason: supported",
        ];
        engine.provider.script = Some(Arc::new(Mutex::new(Script {
            responses: responses.into_iter().map(|s| Ok(s.into())).collect(),
            usages: (0..6).map(|_| Some(usage())).collect(),
            requests: Vec::new(),
            ..Default::default()
        })));
        let session = engine.store.create("demo", "goal", "work").unwrap();
        engine.run(&session.id, None, None).await.unwrap();
        let report = engine
            .store
            .usage_report(&engine.store.session(&session.id).unwrap(), Scope::Session)
            .unwrap();
        assert_eq!(report.totals.requests, 6);
        assert_eq!(report.totals.input.reported, 600);
        assert_eq!(report.totals.cached_input.reported, 240);
        assert_eq!(report.totals.output.reported, 120);
        assert_eq!(
            report
                .calls
                .iter()
                .filter(|c| c.purpose == "coding")
                .count(),
            4
        );
        assert_eq!(
            report
                .calls
                .iter()
                .filter(|c| c.purpose == "verification")
                .count(),
            1
        );
        assert_eq!(
            report
                .calls
                .iter()
                .filter(|c| c.purpose == "deviation-detector")
                .count(),
            1
        );
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(!serialized.contains("fixture-password"));
        assert!(!serialized.contains("fixture-secret"));
        assert_eq!(
            engine.store.session(&session.id).unwrap().status,
            "completed"
        );
    }

    #[tokio::test]
    async fn failed_model_requests_are_persisted_before_workflow_error_handling() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: fixture\n",
        )
        .unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(
            folder.join("work.md"),
            "---\nid: work\nverification:\n  type: none\n---\nFixture\n",
        )
        .unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        engine.provider.script = Some(Arc::new(Mutex::new(Script {
            responses: vec![Err("injected request failure".into())].into(),
            ..Default::default()
        })));
        let session = engine.store.create("demo", "goal", "work").unwrap();
        engine.run(&session.id, None, None).await.unwrap();
        let report = engine.store.usage_report(&session, Scope::Session).unwrap();
        assert_eq!(report.totals.requests, 1);
        assert_eq!(report.calls[0].status, "failed-or-unknown-billing");
        assert_eq!(report.totals.output.unknown_requests, 1);
        assert_eq!(engine.store.session(&session.id).unwrap().status, "blocked");
    }
}
