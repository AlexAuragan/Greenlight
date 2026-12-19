//! Offline MCP trust/configuration contracts. No transport, secrets or execution.
use anyhow::{bail, Context, Result};
use serde::{
    de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
};
#[path = "mcp_discovery.rs"]
mod discovery;
pub(crate) use discovery::discover;
pub(crate) use discovery::runtime::{capture_environment, Runtime};

const REGISTRY_BYTES: u64 = 64 * 1024;
const ARGUMENT_BYTES: usize = 16 * 1024;

pub(crate) fn tool_name(name: &str) -> Result<(&str, &str)> {
    if name.len() > 101 {
        bail!("MCP tool alias is too long");
    }
    let parts: Vec<_> = name.split('.').collect();
    if parts.len() != 3 || parts[0] != "mcp" || !alias(parts[1]) || !alias(parts[2]) {
        bail!("MCP tool must be mcp.SERVER.TOOL with lowercase ASCII aliases (1..48 bytes, starting with a letter; then letters/digits/_/-)");
    }
    Ok((parts[1], parts[2]))
}
fn alias(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}
fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && (name.as_bytes()[0].is_ascii_alphabetic() || name.starts_with('_'))
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
// Maps must not silently overwrite an earlier server/alias/header binding.
fn unique_map<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, T>, D::Error> {
    struct Unique<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Unique<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a map with unique string keys")
        }
        fn visit_map<M: MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut out = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, T>()? {
                if out.insert(key, value).is_some() {
                    return Err(de::Error::custom("duplicate MCP binding"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Unique(std::marker::PhantomData))
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Project {
    #[serde(default)]
    pub tools: Vec<String>,
}
impl Project {
    pub fn validate(&self) -> Result<()> {
        if self.tools.len() > 16 {
            bail!("At most 16 project MCP tool requests are supported");
        }
        let mut names = BTreeSet::new();
        for name in &self.tools {
            tool_name(name)?;
            if !names.insert(name) {
                bail!("Duplicate project MCP tool request");
            }
        }
        Ok(())
    }
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registry {
    #[serde(deserialize_with = "unique_map")]
    servers: BTreeMap<String, Server>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    transport: Transport,
    url: String,
    auth: Auth,
    #[serde(deserialize_with = "unique_map")]
    tools: BTreeMap<String, String>,
    #[serde(default)]
    timeouts: Timeouts,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Transport {
    StreamableHttp,
}
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Auth {
    None(NoAuth),
    Bearer(Bearer),
    Headers(Headers),
}
#[derive(Debug, Deserialize)]
enum NoAuth {
    #[serde(rename = "none")]
    None,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bearer {
    bearer_env: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Headers {
    #[serde(deserialize_with = "unique_map")]
    env_headers: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Timeouts {
    startup_ms: u64,
    catalog_ms: u64,
    call_ms: u64,
}
impl Default for Timeouts {
    fn default() -> Self {
        Self {
            startup_ms: 30000,
            catalog_ms: 10000,
            call_ms: 120000,
        }
    }
}
impl Server {
    fn credential_sources(&self) -> Result<Vec<&str>> {
        let names = match &self.auth {
            Auth::None(_) => vec![],
            Auth::Bearer(auth) => vec![auth.bearer_env.as_str()],
            Auth::Headers(auth) => {
                if auth.env_headers.is_empty() || auth.env_headers.len() > 8 {
                    bail!("MCP header auth requires 1..8 environment-backed headers");
                }
                let mut seen = BTreeSet::new();
                for name in auth.env_headers.keys() {
                    let lower = name.to_ascii_lowercase();
                    if name.is_empty()
                        || name.len() > 64
                        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                        || !seen.insert(lower.clone())
                        || lower.starts_with("proxy-")
                        || lower.starts_with("mcp-")
                        || lower.starts_with("x-forwarded-")
                        || [
                            "forwarded",
                            "host",
                            "connection",
                            "content-length",
                            "transfer-encoding",
                            "upgrade",
                            "accept",
                            "content-type",
                            "cookie",
                            "set-cookie",
                            "te",
                            "trailer",
                            "keep-alive",
                        ]
                        .contains(&lower.as_str())
                    {
                        bail!("Invalid/reserved/duplicate MCP authentication header");
                    }
                }
                auth.env_headers.values().map(String::as_str).collect()
            }
        };
        if names.iter().any(|name| !env_name(name)) {
            bail!("Invalid MCP credential environment identifier");
        }
        Ok(names)
    }
    fn endpoint(&self) -> Result<reqwest::Url> {
        let url = reqwest::Url::parse(&self.url).context("Invalid MCP endpoint URL")?;
        if url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            bail!("MCP endpoint requires HTTPS without userinfo, query or fragment; credentials belong in environment-backed auth");
        }
        Ok(url)
    }
}
impl Registry {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            bail!("MCP registry path must be absolute");
        }
        let parent = path.parent().context("MCP registry parent required")?;
        let text = crate::anchored_fs::Dir::open(parent)?
            .read_string(
                Path::new(path.file_name().context("MCP registry filename required")?),
                REGISTRY_BYTES,
            )
            .context(
                "Reading user MCP registry (regular UTF-8 file, at most 64 KiB, no symlinks)",
            )?;
        let registry: Self = serde_yaml::from_str(&text).context("Invalid user MCP registry")?;
        registry.validate()?;
        Ok(registry)
    }
    fn validate(&self) -> Result<()> {
        if self.servers.len() > 16 {
            bail!("At most 16 registered MCP servers are supported");
        }
        for (name, server) in &self.servers {
            if !alias(name) {
                bail!("Invalid MCP server alias");
            }
            match server.transport {
                Transport::StreamableHttp => {}
            }
            server.endpoint()?;
            server.credential_sources()?;
            if server.tools.is_empty() || server.tools.len() > 32 {
                bail!("An MCP server requires 1..32 tool bindings");
            }
            let mut external = BTreeSet::new();
            for (name, tool) in &server.tools {
                if !alias(name)
                    || tool.is_empty()
                    || tool.len() > 128
                    || tool.chars().any(|c| c.is_control() || c.is_whitespace())
                    || !external.insert(tool)
                {
                    bail!("Invalid/duplicate MCP tool binding");
                }
            }
            let t = &server.timeouts;
            if !(1..=60000).contains(&t.startup_ms)
                || !(1..=30000).contains(&t.catalog_ms)
                || !(1..=600000).contains(&t.call_ms)
            {
                bail!("MCP timeouts must be positive and within startup/catalog/call ceilings of 60000/30000/600000 ms");
            }
        }
        Ok(())
    }
    pub fn bindings(&self, project: &Project) -> Result<Vec<Value>> {
        project.validate()?;
        let mut bindings = vec![];
        for name in &project.tools {
            let (server_name, alias) = tool_name(name)?;
            let server = self
                .servers
                .get(server_name)
                .context("Requested MCP server is not registered by the user")?;
            let external = server
                .tools
                .get(alias)
                .context("Requested MCP tool alias is not registered by the user")?;
            bindings.push(serde_json::json!({"tool":name,"external_tool":external,"endpoint":server.endpoint()?.as_str(),"credential_environment":server.credential_sources()?,"timeouts":server.timeouts}));
        }
        Ok(bindings)
    }
}
pub(crate) fn registry_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            bail!("XDG_CONFIG_HOME must be absolute for MCP registry lookup");
        }
        return Ok(path.join("greenlight/mcp.yaml"));
    }
    let home = PathBuf::from(
        std::env::var_os("HOME")
            .context("HOME or XDG_CONFIG_HOME required for user MCP registry")?,
    );
    if !home.is_absolute() {
        bail!("HOME must be absolute for MCP registry lookup");
    }
    Ok(home.join(".config/greenlight/mcp.yaml"))
}
pub(crate) fn inspect(root: &Path) -> Result<Value> {
    let cfg = crate::config::load_config(root)?;
    let project = cfg.mcp.unwrap_or_default();
    let bindings = if project.tools.is_empty() {
        vec![]
    } else {
        Registry::load(&registry_path()?)?.bindings(&project)?
    };
    Ok(
        serde_json::json!({"status":if project.tools.is_empty(){"disabled"}else{"contracts_only"},"runtime_enabled":false,"requested_tools":project.tools,"bindings":bindings,"planned_grant_choices":["once","session","project","deny"],"grant_scope":"Selected server/tool across schema-valid arguments; no argument whitelist. Grants/execution are not implemented yet.","note":"Offline inspection only. No server connection, credential value lookup, project dotenv load, capability discovery or tool execution."}),
    )
}

// A bounded JSON value deserializer rejects duplicate keys, YAML-specific values
// and alias expansion before recursive schema validation is available in MCP-2.
struct JsonSeed<'a> {
    depth: usize,
    budget: &'a mut usize,
}
impl JsonSeed<'_> {
    fn charge<E: de::Error>(&mut self, bytes: usize) -> std::result::Result<(), E> {
        *self.budget = self
            .budget
            .checked_sub(bytes)
            .ok_or_else(|| E::custom("MCP arguments exceed 16 KiB structural budget"))?;
        Ok(())
    }
}
impl<'de> DeserializeSeed<'de> for JsonSeed<'_> {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(mut self, d: D) -> std::result::Result<Value, D::Error> {
        if self.depth > 64 {
            return Err(de::Error::custom("MCP arguments exceed 64 levels"));
        }
        self.charge::<D::Error>(1)?;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for JsonSeed<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("bounded JSON-compatible MCP arguments")
    }
    fn visit_unit<E: de::Error>(self) -> std::result::Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Value, E> {
        serde_json::Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("MCP arguments require finite JSON numbers"))
    }
    fn visit_str<E: de::Error>(mut self, v: &str) -> std::result::Result<Value, E> {
        self.charge(v.len())?;
        Ok(v.into())
    }
    fn visit_string<E: de::Error>(mut self, v: String) -> std::result::Result<Value, E> {
        self.charge(v.len())?;
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Value, A::Error> {
        let mut out = vec![];
        while let Some(value) = seq.next_element_seed(JsonSeed {
            depth: self.depth + 1,
            budget: self.budget,
        })? {
            out.push(value);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> std::result::Result<Value, A::Error> {
        let mut out = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            self.charge::<A::Error>(key.len())?;
            if out.contains_key(&key) {
                return Err(de::Error::custom("Duplicate MCP argument key"));
            }
            let value = map.next_value_seed(JsonSeed {
                depth: self.depth + 1,
                budget: self.budget,
            })?;
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }
}
pub(crate) fn arguments<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Value>, D::Error> {
    let mut budget = ARGUMENT_BYTES;
    JsonSeed {
        depth: 0,
        budget: &mut budget,
    }
    .deserialize(d)
    .map(Some)
}
pub(crate) fn validate_call(action: &crate::tools::AgentAction) -> Result<()> {
    tool_name(action.tool.as_deref().context("MCP tool required")?)?;
    let arguments = action
        .arguments
        .as_ref()
        .filter(|v| v.is_object())
        .context("MCP requires an arguments object")?;
    crate::resource_limits::json_bytes(arguments, ARGUMENT_BYTES)?;
    if action.input.is_some()
        || action.path.is_some()
        || action.query.is_some()
        || action.start_line.is_some()
        || action.end_line.is_some()
        || action.content.is_some()
        || action.name.is_some()
        || action.summary.is_some()
        || action.deviation_id.is_some()
    {
        bail!("MCP actions accept only action, tool, arguments and optional activity_title");
    }
    Ok(())
}
#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
