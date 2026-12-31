use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::fs;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderAuth {
    #[default]
    Bearer,
    None,
}
impl ProviderAuth {
    fn is_default(&self) -> bool {
        *self == Self::Bearer
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    #[serde(skip)]
    pub(crate) profile_name: Option<String>,
    #[serde(default, skip_serializing_if = "ProviderAuth::is_default")]
    pub auth: ProviderAuth,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    #[serde(default = "base_url")]
    pub base_url: String,
    #[serde(default = "api_key_env")]
    pub api_key_env: String,
    pub model: String,
    #[serde(default = "max_tokens")]
    pub max_tokens: u32,
    #[serde(default)]
    pub model_metadata: std::collections::BTreeMap<String, crate::usage::ModelMetadata>,
    #[serde(default = "pricing_discovery")]
    pub pricing_discovery: bool,
}
fn pricing_discovery() -> bool {
    true
}
fn base_url() -> String {
    "https://api.deepinfra.com/v1/openai".into()
}
fn api_key_env() -> String {
    "DEEPINFRA_API_KEY".into()
}
fn max_tokens() -> u32 {
    4096
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_inspection: Option<bool>,
    #[serde(default = "ask")]
    pub shell: String,
    #[serde(default = "ask")]
    pub write: String,
    #[serde(default = "allow")]
    pub read: String,
    #[serde(default = "ask")]
    pub web: String,
}
fn ask() -> String {
    "ask".into()
}
fn allow() -> String {
    "allow".into()
}
impl Default for Permissions {
    fn default() -> Self {
        Self {
            project_inspection: None,
            shell: ask(),
            write: ask(),
            read: allow(),
            web: ask(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SessionConfig {
    /// Legacy configuration field, accepted but no longer enforced.
    #[serde(default)]
    pub max_turns_per_attempt: usize,
    #[serde(default = "default_artifact_bytes")]
    pub max_artifact_bytes: usize,
    /// Full prepared coding conversation; execution pauses before exceeding this.
    #[serde(default = "default_conversation_bytes")]
    pub max_conversation_bytes: usize,
}
fn default_conversation_bytes() -> usize {
    256_000
}
fn default_artifact_bytes() -> usize {
    100_000
}
impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            max_turns_per_attempt: 0,
            max_artifact_bytes: default_artifact_bytes(),
            max_conversation_bytes: default_conversation_bytes(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Notifications {
    pub discord_webhook_env: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<crate::mcp::Project>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_compaction: Option<crate::context_controller::Config>,
    #[serde(skip)]
    pub(crate) original_provider: Option<ProviderConfig>,
    #[serde(default, skip_serializing_if = "ModelRoles::is_empty")]
    pub provider_roles: ModelRoles,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub checks: std::collections::BTreeMap<String, crate::verification_workspace::Recipe>,
    #[serde(default, skip_serializing_if = "ModelRoles::is_empty")]
    pub model_roles: ModelRoles,
    #[serde(default, skip_serializing_if = "crate::model_budget::Config::is_empty")]
    pub budgets: crate::model_budget::Config,
    #[serde(default)]
    pub limits: crate::resource_limits::Limits,
    pub provider: ProviderConfig,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub provider_profiles: std::collections::BTreeMap<String, ProviderConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
    #[serde(default)]
    pub session: SessionConfig,
    #[serde(default)]
    pub permissions: Permissions,
    #[serde(default)]
    pub notifications: Notifications,
    #[serde(default)]
    pub manager: ManagerConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summarizer: Option<SummarizerConfig>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelRoles {
    pub coding: Option<String>,
    pub verification: Option<String>,
    pub manager: Option<String>,
    pub summarizer: Option<String>,
}
impl ModelRoles {
    pub fn is_empty(&self) -> bool {
        self.coding.is_none()
            && self.verification.is_none()
            && self.manager.is_none()
            && self.summarizer.is_none()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SummarizerConfig {
    pub model: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManagerConfig {
    #[serde(default)]
    pub enabled: bool,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    pub id: String,
    pub title: String,
    pub start: String,
    pub steps: Vec<String>,
    #[serde(default)]
    pub defaults: StepDefaults,
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StepDefaults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
    pub model: Option<String>,
    /// Legacy configuration field, accepted but no longer enforced.
    pub max_turns: Option<usize>,
    pub tools: Option<Vec<String>>,
    pub verification: Option<Verify>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    #[serde(default)]
    pub required: Vec<String>,
    #[serde(default)]
    pub from: Vec<ArtifactSelector>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactSelector {
    pub source: String, // previous | session | step identifier
    #[serde(default = "all")]
    pub select: String, // all | required
}
fn all() -> String {
    "all".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Outputs {
    #[serde(default)]
    pub required: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Verify {
    None,
    Command { run: String },
    Workspace { recipe: String },
    Agent { prompt: String },
    Human,
    All { checks: Vec<Verify> },
    Any { checks: Vec<Verify> },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deviation {
    pub id: String,
    pub prompt: Option<String>,
    #[serde(default = "pause")]
    pub action: String, // pause | goto | retry
    pub target: Option<String>,
    pub max_retries: Option<u32>,
}
fn pause() -> String {
    "pause".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub success: Option<String>, // omitted = workflow completed
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
    pub id: String,
    #[serde(default = "agent")]
    pub kind: String, // agent | human | command | parallel_review | review_workflow
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<crate::parallel_review::Review>,
    pub command: Option<String>,
    pub model: Option<String>,
    /// Legacy configuration field, accepted but no longer enforced.
    pub max_turns: Option<usize>,
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub inputs: Inputs,
    #[serde(default)]
    pub outputs: Outputs,
    pub verification: Option<Verify>,
    #[serde(default)]
    pub deviations: Vec<Deviation>,
    #[serde(default)]
    pub transitions: Transition,
    #[serde(default)]
    pub prompt: String,
}
fn agent() -> String {
    "agent".into()
}

#[derive(Clone)]
pub struct LoadedWorkflow {
    pub definition: Workflow,
    pub steps: HashMap<String, Step>,
    pub folder: PathBuf,
}

pub(crate) fn read_config(root: &Path) -> Result<(PathBuf, String)> {
    let path = crate::paths::config_path(root)?;
    let text = crate::anchored_fs::Dir::open(root)?
        .read_string(
            path.strip_prefix(root)?,
            crate::resource_limits::Limits::default().source_bytes as u64,
        )
        .with_context(|| format!("reading {}", path.display()))?;
    Ok((path, text))
}
pub fn load_config(root: &Path) -> Result<Config> {
    let (_, text) = read_config(root)?;
    parse_config(&text)
}
pub(crate) fn parse_config(text: &str) -> Result<Config> {
    let mut cfg: Config = serde_yaml::from_str(text)?;
    if let Some(mcp) = &cfg.mcp {
        mcp.validate()?;
    }
    validate_provider(&cfg.provider)?;
    if cfg.provider_profiles.len() > 16 {
        bail!("At most 16 named provider profiles are supported");
    }
    let raw: serde_yaml::Value = if cfg.provider_profiles.is_empty() {
        serde_yaml::Value::Null
    } else {
        serde_yaml::from_str(text)?
    };
    for (name, profile) in &cfg.provider_profiles {
        if name == "default"
            || name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            bail!("Provider profile names must be short ASCII names; default is reserved");
        }
        let definition = &raw["provider_profiles"][name.as_str()];
        if definition.get("base_url").is_none()
            || definition.get("auth").is_none()
            || (profile.auth == ProviderAuth::Bearer && definition.get("api_key_env").is_none())
        {
            bail!("Provider profile {name} requires explicit base_url and auth; bearer profiles also require api_key_env");
        }
        let endpoint = reqwest::Url::parse(&profile.base_url)
            .with_context(|| format!("Provider profile {name} has invalid base_url"))?;
        if !matches!(endpoint.scheme(), "http" | "https")
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            bail!("Provider profile {name} requires an HTTP(S) base_url without credentials/query/fragment");
        }
        if profile.auth == ProviderAuth::Bearer && profile.api_key_env.trim().is_empty() {
            bail!("Provider profile {name} requires a nonempty api_key_env");
        }
        validate_provider(profile).with_context(|| format!("Invalid provider profile {name}"))?;
    }
    cfg.original_provider = Some(cfg.provider.clone());
    for name in [
        &cfg.provider_roles.coding,
        &cfg.provider_roles.verification,
        &cfg.provider_roles.manager,
        &cfg.provider_roles.summarizer,
    ]
    .into_iter()
    .flatten()
    {
        cfg.provider_config(Some(name))?;
    }
    if let Some(name) = &cfg.provider_profile {
        if name != "default" {
            cfg.provider = cfg
                .provider_profiles
                .get(name)
                .with_context(|| format!("Unknown provider profile {name}"))?
                .clone();
            cfg.provider.profile_name = Some(name.clone());
        }
    }
    if cfg.checks.len() > 32 {
        bail!("At most 32 named check recipes are supported");
    }
    for (name, recipe) in &cfg.checks {
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            bail!("check names must be short ASCII names");
        }
        recipe.validate()?;
    }
    cfg.limits.validate()?;
    cfg.budgets.session.validate()?;

    for model in [
        &cfg.model_roles.coding,
        &cfg.model_roles.verification,
        &cfg.model_roles.manager,
        &cfg.model_roles.summarizer,
    ]
    .into_iter()
    .flatten()
    {
        if model.trim().is_empty() {
            bail!("model_roles entries must not be empty");
        }
    }
    for value in [
        &cfg.permissions.shell,
        &cfg.permissions.write,
        &cfg.permissions.read,
        &cfg.permissions.web,
    ] {
        if !["ask", "allow", "deny"].contains(&value.as_str()) {
            bail!("permission must be ask, allow or deny: {value}");
        }
    }
    if cfg
        .manager
        .model
        .as_ref()
        .is_some_and(|v| v.trim().is_empty())
    {
        bail!("manager model must not be empty");
    }
    if cfg
        .summarizer
        .as_ref()
        .and_then(|s| s.model.as_ref())
        .is_some_and(|m| m.trim().is_empty())
    {
        bail!("summarizer model must not be empty");
    }
    if let Some(compaction) = &cfg.context_compaction {
        compaction.validate()?;
    }
    if cfg.session.max_conversation_bytes == 0 {
        bail!("max_conversation_bytes must be positive");
    }
    Ok(cfg)
}

impl Config {
    pub(crate) fn provider_config(&self, name: Option<&str>) -> Result<&ProviderConfig> {
        match name {
            None => Ok(&self.provider),
            Some("default") => Ok(self.original_provider.as_ref().unwrap_or(&self.provider)),
            Some(name) => self
                .provider_profiles
                .get(name)
                .with_context(|| format!("Unknown provider profile {name}")),
        }
    }
    pub(crate) fn role_provider(&self, purpose: &str) -> Option<&str> {
        match purpose {
            "manager" => self.provider_roles.manager.as_deref(),
            "summarizer" | crate::context_memory::PURPOSE => {
                self.provider_roles.summarizer.as_deref()
            }
            "verification" | "parallel-review" | "deviation-detector" => {
                self.provider_roles.verification.as_deref()
            }
            "coding" => self.provider_roles.coding.as_deref(),
            _ => None,
        }
    }
}

fn validate_provider(provider: &ProviderConfig) -> Result<()> {
    if provider.max_tokens == 0 {
        bail!("provider.max_tokens must be positive");
    }
    if provider.auth == ProviderAuth::None {
        let endpoint = reqwest::Url::parse(&provider.base_url)
            .context("Keyless provider requires an explicit HTTP(S) base_url")?;
        if !matches!(endpoint.scheme(), "http" | "https")
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || provider.base_url.trim_end_matches('/') == base_url()
        {
            bail!("Keyless provider requires an explicit HTTP(S) base_url without credentials/query/fragment, such as http://localhost:11434/v1");
        }
    }
    if provider
        .reasoning_effort
        .as_ref()
        .is_some_and(|v| v.trim().is_empty())
    {
        bail!("reasoning_effort must not be empty; omit it for the model default");
    }
    if provider.model.trim().is_empty() {
        bail!("provider model must be configured");
    }
    if provider
        .service_tier
        .as_deref()
        .is_some_and(|tier| tier != "priority")
    {
        bail!("service_tier supports priority; omit it for the provider default");
    }
    for metadata in provider.model_metadata.values() {
        metadata.validate()?;
    }
    Ok(())
}

/// Populate process environment variables from a `.env` file, if it exists.
/// Existing variables are never overridden, so shell exports and real
/// environment settings keep precedence over the file.
pub fn load_dotenv(path: &Path) -> Result<()> {
    crate::provider_trust::capture_environment();
    let text = match (|| -> Result<String> {
        let parent = path.parent().context("dotenv lacks parent")?;
        crate::anchored_fs::Dir::open(parent)?.read_string(
            Path::new(path.file_name().context("dotenv lacks name")?),
            crate::resource_limits::Limits::default().source_bytes as u64,
        )
    })() {
        Ok(text) => text,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(())
        }
        Err(error) => return Err(error.context("reading dotenv (fixed 1 MiB bootstrap limit)")),
    };
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let (key, value) = line
            .split_once('=')
            .with_context(|| format!("{}:{}: expected KEY=VALUE", path.display(), index + 1))?;
        let key = key.trim();
        if key.is_empty() {
            bail!("{}:{}: empty key", path.display(), index + 1);
        }
        let value = value.trim();
        let value = match value.as_bytes() {
            [b'"', .., b'"'] | [b'\'', .., b'\''] => &value[1..value.len() - 1],
            _ => value,
        };
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
            crate::credentials::record_dotenv(key, value, path);
        }
    }
    Ok(())
}

pub fn load_workflow(root: &Path, id: &str) -> Result<LoadedWorkflow> {
    load_workflow_inner(root, id, &[], WorkflowUse::Root)
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkflowUse {
    Root,
    ReviewImport,
    ExecutableChild,
}

pub(crate) fn load_workflow_inner(
    root: &Path,
    id: &str,
    ancestors: &[String],
    usage: WorkflowUse,
) -> Result<LoadedWorkflow> {
    crate::workflow_observation::Reader::native(root).load(id, ancestors, usage)
}
pub(crate) fn load_workflow_from(
    reader: &crate::workflow_observation::Reader<'_>,
    id: &str,
    ancestors: &[String],
    usage: WorkflowUse,
) -> Result<LoadedWorkflow> {
    let root = reader.root;
    let review_child = usage == WorkflowUse::ReviewImport;
    if ancestors.len() >= 4 || ancestors.iter().any(|parent| parent == id) {
        bail!("Review workflow import cycle or nesting limit exceeded at {id}");
    }
    let mut ancestry = ancestors.to_vec();
    ancestry.push(id.to_owned());
    if id.is_empty() || id.contains('/') || id.contains('\\') || id == ".." || id.starts_with('.') {
        bail!("invalid workflow name");
    }
    let folder = crate::paths::workflows_directory(root)?.join(id);
    let mut definition: Workflow =
        serde_yaml::from_str(&reader.read(&folder.join("workflow.yaml"))?)?;
    if definition.id != id {
        bail!("workflow id does not match directory");
    }
    if review_child
        && (definition.steps.len() != 1 || definition.steps.first() != Some(&definition.start))
    {
        bail!("Imported review workflow {id} must contain exactly one parallel_review step");
    }
    let mut steps = HashMap::new();
    for name in &definition.steps {
        if name.contains('/') || name.contains('\\') || name.contains("..") {
            bail!("invalid step filename {name}");
        }
        let source = reader
            .read(&folder.join(format!("{name}.md")))
            .with_context(|| format!("missing step {name}.md"))?;
        let (header, body) = frontmatter(&source)?;
        let mut step: Step = serde_yaml::from_str(header)?;
        step.prompt = body.to_string();
        if step.id != *name {
            bail!("step filename and id differ for {name}");
        }
        if step.provider_profile.is_none() {
            step.provider_profile = definition.defaults.provider_profile.clone();
        }
        if step.model.is_none() {
            step.model = definition.defaults.model.clone();
        }
        if step.tools.is_none() {
            step.tools = definition.defaults.tools.clone();
        }
        if step.max_turns.is_none() {
            step.max_turns = definition.defaults.max_turns;
        }
        if step.verification.is_none() {
            step.verification = definition.defaults.verification.clone();
        }
        if step.verification.is_none() {
            bail!("step {name} missing verification policy (including explicit none)");
        }
        if ![
            "agent",
            "human",
            "command",
            "parallel_review",
            "review_workflow",
            "child_workflow",
            "review",
        ]
        .contains(&step.kind.as_str())
        {
            bail!("unsupported kind for step {name}");
        }
        if matches!(step.kind.as_str(), "child_workflow" | "review")
            && usage != WorkflowUse::ExecutableChild
        {
            bail!(
                "child_workflow references are supported only inside executable child definitions"
            );
        }
        if step.workflow.is_some()
            && !matches!(step.kind.as_str(), "review_workflow" | "child_workflow")
        {
            bail!("workflow references require kind: review_workflow, or child_workflow inside an executable child definition");
        }
        if review_child
            && (step.command.is_some()
                || step.kind != "parallel_review"
                || !step.inputs.required.is_empty()
                || !step.inputs.from.is_empty()
                || !step.deviations.is_empty()
                || step.transitions.success.is_some())
        {
            bail!("Imported workflow {id} must be a review-only component without transitions, deviations or independent artifact inputs");
        }
        if step.kind == "parallel_review" {
            let review = step
                .review
                .as_mut()
                .context("parallel_review step requires review settings")?;
            review.validate_children()?;
            if review_child && review.tasks.iter().any(|task| task.agent.is_some()) {
                bail!("Review-only workflow imports cannot contain executable child agents");
            }
            for task in &mut review.tasks {
                crate::child_agent::resolve(reader, &ancestry, task)?;
            }
            for import in review.children.clone() {
                let child = reader.load(&import.workflow, &ancestry, WorkflowUse::ReviewImport)?;
                let child_step = child
                    .steps
                    .get(&child.definition.start)
                    .context("Missing imported review entry")?;
                let specification = child_step
                    .review
                    .as_ref()
                    .context("Imported workflow is not a review group")?;
                if review.tasks.len() + specification.tasks.len() > 4 {
                    bail!("Expanded review imports exceed the four-task group limit");
                }
                let prompt = reader.render(&child_step.prompt, &child.folder)?;
                for mut task in specification.tasks.clone() {
                    task.id = format!("{}--{}", import.namespace, task.id);
                    task.output = format!("{}/{}", import.namespace, task.output);
                    task.prompt=format!("Imported review workflow: {}\nGroup instructions:\n{}\nTask instructions:\n{}",import.workflow,prompt,task.prompt);
                    task.provider_profile = task
                        .provider_profile
                        .or_else(|| child_step.provider_profile.clone());
                    task.model = task.model.or_else(|| child_step.model.clone());
                    task.files.extend(specification.files.clone());
                    task.files.sort();
                    task.files.dedup();
                    review.tasks.push(task);
                }
            }
            review.validate()?;
            if !step.tools.as_deref().unwrap_or(&[]).is_empty()
                || !matches!(step.verification, Some(Verify::None))
            {
                bail!("parallel_review supports no tools and requires explicit verification: type: none");
            }
            if step
                .outputs
                .required
                .iter()
                .any(|name| !review.tasks.iter().any(|task| &task.output == name))
            {
                bail!("parallel_review required outputs must name its task reports");
            }
            for task in &review.tasks {
                if !step.outputs.required.contains(&task.output) {
                    step.outputs.required.push(task.output.clone());
                }
            }
        } else if step.kind == "review" {
            let review = step
                .review
                .as_ref()
                .context("Child review stage requires review settings")?;
            if !review.files.is_empty()
                || !review.children.is_empty()
                || review
                    .tasks
                    .iter()
                    .any(|task| task.agent.is_some() || !task.files.is_empty())
            {
                bail!("Child review groups support only tool-free tasks using supplied evidence; no files, imports or executable agents");
            }
            review.validate()?;
        } else if step.review.is_some() {
            bail!(
                "review settings require kind: parallel_review or an executable child review stage"
            );
        }
        if step.kind == "command" && step.command.is_none() {
            bail!("command step {name} missing command");
        }
        let allowed = ["shell", "read", "write", "web", "check", "prepare_check"];
        for tool in step.tools.as_deref().unwrap_or(&[]) {
            if tool.starts_with("mcp.") {
                crate::mcp::tool_name(tool)?;
                if usage != WorkflowUse::Root || step.kind != "agent" {
                    bail!("MCP tools require a root agent step");
                }
                continue;
            }
            if !allowed.contains(&tool.as_str()) {
                bail!("unknown tool {tool} in {name}");
            }
        }
        for d in &step.deviations {
            if !["pause", "goto", "retry"].contains(&d.action.as_str()) {
                bail!("unknown deviation action {}", d.action);
            }
            if d.action == "goto" && d.target.is_none() {
                bail!("goto deviation requires target");
            }
            if d.action == "retry" && d.max_retries.is_none() {
                bail!("retry requires max_retries");
            }
        }
        for s in &step.inputs.from {
            if s.select != "all" && s.select != "required" {
                bail!("unknown selector {}", s.select);
            }
        }
        steps.insert(name.clone(), step);
    }
    if !steps.contains_key(&definition.start) {
        bail!("unknown workflow start");
    }
    if steps.len() != definition.steps.len() {
        bail!("duplicate step name");
    }
    crate::review_workflow::expand(reader, &folder, &ancestry, &mut definition, &mut steps)?;
    let ids: HashSet<_> = steps.keys().collect();
    for step in steps.values() {
        if let Some(next) = &step.transitions.success {
            if !ids.contains(next) {
                bail!("step {} references unknown next step {next}", step.id);
            }
        }
        for d in &step.deviations {
            if let Some(target) = &d.target {
                if !ids.contains(target) {
                    bail!("unknown deviation target {target}");
                }
            }
        }
        for s in &step.inputs.from {
            if s.source != "previous" && s.source != "session" && !ids.contains(&s.source) {
                bail!("unknown artifact source {}", s.source);
            }
        }
    }
    let routing = crate::provider_routes::snapshot(&steps);
    if !routing.profiles.is_empty() {
        let cfg = load_config(root)?;
        for name in routing.profiles.values() {
            cfg.provider_config(Some(name))?;
        }
    }
    Ok(LoadedWorkflow {
        definition,
        steps,
        folder,
    })
}

pub fn frontmatter(src: &str) -> Result<(&str, &str)> {
    let text = src
        .strip_prefix("---\n")
        .context("step must begin with --- frontmatter")?;
    let (header, body) = text
        .split_once("\n---\n")
        .context("missing closing frontmatter ---")?;
    Ok((header, body))
}

pub fn render_includes(text: &str, root: &Path, folder: &Path) -> Result<String> {
    let limits = load_config(root)
        .map(|config| config.limits)
        .unwrap_or_default();
    render_includes_using(text, folder, &limits, |path, limit| {
        crate::paths::read_project_file_limit(root, path, limit)
    })
}
pub(crate) fn render_includes_using(
    text: &str,
    folder: &Path,
    limits: &crate::resource_limits::Limits,
    mut read: impl FnMut(&Path, usize) -> Result<String>,
) -> Result<String> {
    if text.len() > limits.expanded_prompt_bytes {
        bail!("Prompt exceeds limits.expanded_prompt_bytes; it was not truncated");
    }
    // Intentional restricted template syntax: includes only; no template expressions.
    let mut result = text.to_owned();
    for _ in 0..12 {
        let Some(start) = result.find("{{ include \"") else {
            return Ok(result);
        };
        let at = start + "{{ include \"".len();
        let end = result[at..].find("\" }}").context("unterminated include")? + at;
        let name = &result[at..end];
        let content = read(
            &folder.join(name),
            limits.source_bytes.min(limits.expanded_prompt_bytes),
        )
        .with_context(|| format!("missing include {name} or inaccessible project file"))?;
        let removed = end + "\" }}".len() - start;
        if result.len() - removed > limits.expanded_prompt_bytes.saturating_sub(content.len()) {
            bail!("Expanded prompt exceeds limits.expanded_prompt_bytes; it was not truncated");
        }
        result.replace_range(start..end + "\" }}".len(), &content);
    }
    if result.contains("{{ include \"") {
        bail!("include recursion limit exceeded");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_frontmatter() {
        let (h, b) = frontmatter("---\nid: demo\n---\nHello").unwrap();
        assert!(h.contains("demo"));
        assert_eq!(b, "Hello");
    }
    #[test]
    fn missing_frontmatter_rejected() {
        assert!(frontmatter("hello").is_err());
    }
    #[test]
    fn strict_verification_yaml() {
        let v: Verify = serde_yaml::from_str("type: none").unwrap();
        assert!(matches!(v, Verify::None));
    }
    #[test]
    fn new_config_takes_precedence_over_legacy() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("stepwright.yaml"),
            "provider:\n  model: old-model\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: new-model\n",
        )
        .unwrap();
        assert_eq!(
            load_config(root.path()).unwrap().provider.model,
            "new-model"
        );
    }

    #[test]
    fn legacy_config_still_loads() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("stepwright.yaml"),
            "provider:\n  model: old-model\n",
        )
        .unwrap();
        assert_eq!(
            load_config(root.path()).unwrap().provider.model,
            "old-model"
        );
    }

    #[test]
    fn dotenv_loads_without_overriding() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        std::fs::write(
            &path,
            "# comment\nGREENLIGHT_DOTENV_A=1\nexport GREENLIGHT_DOTENV_B=\"two words\"\nGREENLIGHT_DOTENV_C='three'\n",
        )
        .unwrap();
        std::env::remove_var("GREENLIGHT_DOTENV_A");
        std::env::remove_var("GREENLIGHT_DOTENV_B");
        std::env::set_var("GREENLIGHT_DOTENV_C", "preset");
        load_dotenv(&path).unwrap();
        assert_eq!(std::env::var("GREENLIGHT_DOTENV_A").unwrap(), "1");
        assert_eq!(std::env::var("GREENLIGHT_DOTENV_B").unwrap(), "two words");
        assert_eq!(std::env::var("GREENLIGHT_DOTENV_C").unwrap(), "preset");
    }
    #[test]
    fn dotenv_missing_file_is_ignored() {
        assert!(load_dotenv(Path::new("/nonexistent/greenlight/.env")).is_ok());
    }
    #[test]
    fn includes_keep_private_files_out_of_model_context() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("public.md"), "public").unwrap();
        fs::write(root.path().join(".env"), "fixture secret").unwrap();
        assert_eq!(
            render_includes("{{ include \"public.md\" }}", root.path(), root.path()).unwrap(),
            "public"
        );
        assert!(render_includes("{{ include \".env\" }}", root.path(), root.path()).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("outside.md"), "outside").unwrap();
            symlink(
                outside.path().join("outside.md"),
                root.path().join("escape.md"),
            )
            .unwrap();
            symlink(root.path().join(".env"), root.path().join("alias.md")).unwrap();
            for name in ["escape.md", "alias.md"] {
                assert!(render_includes(
                    &format!("{{{{ include \"{name}\" }}}}"),
                    root.path(),
                    root.path()
                )
                .is_err());
            }
        }
    }
    #[cfg(unix)]
    #[test]
    fn workflow_step_cannot_follow_a_private_alias() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(root.path().join(".env"), "fixture secret").unwrap();
        std::os::unix::fs::symlink(root.path().join(".env"), folder.join("work.md")).unwrap();
        assert!(load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .chain()
            .any(|cause| cause.to_string().contains("private")));
    }
}

#[cfg(test)]
mod resource_tests {
    use super::*;
    #[test]
    fn configured_source_and_expanded_include_limits_are_enforced_before_growth() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("greenlight.yaml"), "provider:\n  model: fixture\nlimits:\n  source_bytes: 100\n  expanded_prompt_bytes: 110\n").unwrap();
        let path = root.path().join("part.md");
        std::fs::write(&path, "x".repeat(100)).unwrap();
        assert_eq!(
            crate::paths::read_project_file(root.path(), &path)
                .unwrap()
                .len(),
            100
        );
        assert!(render_includes(
            "{{ include \"part.md\" }}{{ include \"part.md\" }}",
            root.path(),
            root.path()
        )
        .unwrap_err()
        .to_string()
        .contains("Expanded prompt"));
        std::fs::write(&path, "x".repeat(101)).unwrap();
        assert!(crate::paths::read_project_file(root.path(), &path).is_err());
        assert!(render_includes(&"é".repeat(56), root.path(), root.path()).is_err());
        std::fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: fixture\nlimits:\n  blob_bytes: 0\n",
        )
        .unwrap();
        assert!(load_config(root.path()).is_err());
    }
    #[test]
    fn keyless_provider_requires_explicit_endpoint_and_preserves_legacy_serialization() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("greenlight.yaml");
        fs::write(&path, "provider:\n  model: fixture\n").unwrap();
        let legacy = load_config(root.path()).unwrap();
        assert_eq!(legacy.provider.auth, ProviderAuth::Bearer);
        let serialized = serde_json::to_value(&legacy.provider).unwrap();
        assert!(serialized.get("auth").is_none());
        assert!(serialized.get("reasoning_effort").is_none());
        for extra in [
            "auth: none",
            "auth: none\n  base_url: file:///tmp/model",
            "auth: none\n  base_url: http://user:password@localhost:11434/v1",
            "auth: none\n  base_url: http://localhost:11434/v1?key=value",
            "auth: none\n  base_url: http://localhost:11434/v1#fragment",
            "auth: none\n  base_url: http://localhost:11434/v1\n  reasoning_effort: ''",
            "auth: unexpected",
        ] {
            fs::write(&path, format!("provider:\n  model: fixture\n  {extra}\n")).unwrap();
            assert!(load_config(root.path()).is_err());
        }
        fs::write(&path, "provider:\n  model: qwen3.5:9b\n  auth: none\n  base_url: http://localhost:11434/v1\n  reasoning_effort: none\n").unwrap();
        let local = load_config(root.path()).unwrap();
        assert_eq!(local.provider.auth, ProviderAuth::None);
        assert_eq!(local.provider.reasoning_effort.as_deref(), Some("none"));
    }
}

#[cfg(test)]
mod model_role_budget_tests {
    #[test]
    fn optional_roles_and_budget_limits_validate_without_changing_legacy_defaults() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("greenlight.yaml");
        std::fs::write(&path, "provider:\n  model: fixture\n").unwrap();
        let config = super::load_config(root.path()).unwrap();
        assert!(!config.budgets.session.enabled());
        assert!(config.model_roles.coding.is_none());
        let serialized = serde_yaml::to_value(&config).unwrap();
        assert!(serialized.get("model_roles").is_none());
        assert!(serialized.get("budgets").is_none());
        for extra in [
            "model_roles:\n  coding: ''\n",
            "model_roles:\n  unsupported: value\n",
            "budgets:\n  session:\n    requests: -1\n",
            "budgets:\n  session:\n    estimated_cost_usd: -.inf\n",
        ] {
            std::fs::write(&path, format!("provider:\n  model: fixture\n{extra}")).unwrap();
            assert!(super::load_config(root.path()).is_err());
        }
        std::fs::write(&path,"provider:\n  model: fixture\nmodel_roles:\n  coding: coder\n  verification: reviewer\nbudgets:\n  session:\n    requests: 0\n    output_tokens: 100\n    estimated_cost_usd: 0.5\n").unwrap();
        let config = super::load_config(root.path()).unwrap();
        assert_eq!(config.model_roles.verification.as_deref(), Some("reviewer"));
        assert_eq!(config.budgets.session.requests, Some(0));
    }
}

#[cfg(test)]
mod provider_profile_tests {
    use super::*;
    fn write(root: &Path, selected: &str, profile: &str) {
        fs::write(root.join("greenlight.yaml"), format!("provider:\n  model: hosted\n  api_key_env: DEFAULT_KEY\nprovider_profiles:\n  local:\n{profile}\n{selected}")).unwrap();
    }
    const LOCAL: &str = "    model: qwen3.5:9b\n    base_url: http://localhost:11434/v1\n    auth: none\n    pricing_discovery: false\n";
    #[test]
    fn profiles_select_effective_settings_without_inheriting_defaults() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "provider_profile: local", LOCAL);
        let cfg = load_config(root.path()).unwrap();
        assert_eq!(cfg.provider.model, "qwen3.5:9b");
        assert_eq!(cfg.provider.auth, ProviderAuth::None);
        assert_eq!(cfg.provider.profile_name.as_deref(), Some("local"));
        assert!(!cfg.provider.pricing_discovery);
        assert!(cfg.provider.model_metadata.is_empty());
        assert_eq!(
            crate::credentials::Credential::for_provider(&cfg.provider)
                .summary
                .masked,
            "[not required; auth: none]"
        );
        write(root.path(), "", LOCAL);
        assert_eq!(load_config(root.path()).unwrap().provider.model, "hosted");
        write(root.path(), "provider_profile: default", LOCAL);
        assert_eq!(load_config(root.path()).unwrap().provider.model, "hosted");
        fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: legacy\n",
        )
        .unwrap();
        let cfg = load_config(root.path()).unwrap();
        let value = serde_yaml::to_value(cfg).unwrap();
        assert!(value.get("provider_profile").is_none());
        assert!(value.get("provider_profiles").is_none());
        assert!(value["provider"].get("profile_name").is_none());
    }
    #[test]
    fn profiles_reject_implicit_auth_endpoints_unknown_names_and_invalid_dormant_settings() {
        let root = tempfile::tempdir().unwrap();
        for profile in [
            "    model: local\n    auth: none",
            "    model: local\n    base_url: http://localhost:11434/v1",
            "    model: local\n    base_url: https://example.invalid/v1\n    auth: bearer",
            "    model: local\n    base_url: https://user:secret@example.invalid/v1\n    auth: none",
            "    model: local\n    base_url: http://localhost:11434/v1\n    auth: none\n    max_tokens: 0",
            "    model: local\n    base_url: http://localhost:11434/v1\n    auth: none\n    model_metadata:\n      local:\n        tokenizer: unsupported",
        ] {
            write(root.path(), "", profile);
            assert!(load_config(root.path()).is_err(), "{profile}");
        }
        write(root.path(), "provider_profile: absent", LOCAL);
        assert!(load_config(root.path())
            .unwrap_err()
            .to_string()
            .contains("Unknown provider profile"));
        write(root.path(), "provider_profile: ''", LOCAL);
        assert!(load_config(root.path()).is_err());
        write(root.path(), "", LOCAL);
        let path = root.path().join("greenlight.yaml");
        fs::write(
            &path,
            fs::read_to_string(&path)
                .unwrap()
                .replace("  local:", "  default:"),
        )
        .unwrap();
        assert!(load_config(root.path()).is_err());
    }
}
