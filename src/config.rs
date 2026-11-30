use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::error::{Result, TeamsError};

pub const OSO_PUBLIC_CLIENT_ID: &str = "fba1b5d0-fdd0-4fe2-9729-9ccdc38f9595";
pub const DEFAULT_DELEGATED_TENANT_ID: &str = "organizations";
pub const DEFAULT_DELEGATED_SCOPES: &str = "User.Read Team.ReadBasic.All Channel.ReadBasic.All ChannelMessage.Send Chat.ReadWrite ChatMessage.Send ChatMessage.Read User.ReadBasic.All Presence.Read.All Presence.ReadWrite offline_access";
// The port is left to the OS at login, which the identity platform allows because it ignores the port of a localhost redirect URI.
pub const DEFAULT_REDIRECT_URI: &str = "http://localhost/callback";

/// Default storage namespace of release builds.
pub const RELEASE_NAMESPACE: &str = "teams-cli";

/// Names the keyring service and the configuration directory this binary
/// uses. It is fixed at compile time: `TEAMS_CLI_BUILD_NAMESPACE` in the
/// environment of `cargo build` if set, otherwise `teams-cli-dev` for a debug
/// build and `teams-cli` for a release build. A default debug build thus keeps
/// its own tokens and config file, and does not read or rewrite the keychain
/// items of an installed release, which on macOS would raise an access prompt
/// for whichever of the two builds did not create the item.
pub const NAMESPACE: &str = checked_namespace(match option_env!("TEAMS_CLI_BUILD_NAMESPACE") {
    Some(namespace) => namespace,
    None if cfg!(debug_assertions) => "teams-cli-dev",
    None => RELEASE_NAMESPACE,
});

const fn checked_namespace(namespace: &'static str) -> &'static str {
    if !is_valid_namespace(namespace) {
        panic!(
            "TEAMS_CLI_BUILD_NAMESPACE must be `teams-cli` or `teams-cli-` followed by \
             lowercase letters, digits and hyphens, at most 64 characters in all"
        );
    }
    namespace
}

/// Version text for `teams --version`. A build outside the release namespace
/// says so, so that a person or an agent can tell which tokens and config a
/// binary uses without opening the keyring.
pub fn version_text() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| version_line(env!("CARGO_PKG_VERSION"), NAMESPACE))
}

fn version_line(version: &str, namespace: &str) -> String {
    if namespace == RELEASE_NAMESPACE {
        version.to_string()
    } else {
        format!("{version} (storage namespace {namespace})")
    }
}

/// The namespace becomes a directory name and a keyring service name. It must
/// be `teams-cli` or `teams-cli-` plus lowercase letters, digits and hyphens:
/// the fixed prefix rules out names Windows reserves, such as `CON`, and the
/// lowercase suffix rules out a case variant of `teams-cli` that a
/// case-insensitive file system would resolve to the release directory.
const fn is_valid_namespace(namespace: &str) -> bool {
    const PREFIX: &[u8] = b"teams-cli";
    let bytes = namespace.as_bytes();
    if bytes.len() > 64 || bytes.len() < PREFIX.len() {
        return false;
    }
    let mut i = 0;
    while i < PREFIX.len() {
        if bytes[i] != PREFIX[i] {
            return false;
        }
        i += 1;
    }
    if bytes.len() == PREFIX.len() {
        return true;
    }
    if bytes[i] != b'-' || bytes.len() == PREFIX.len() + 1 {
        return false;
    }
    i += 1;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return false;
        }
        i += 1;
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigFile {
    #[serde(default)]
    pub default: DefaultConfig,
    #[serde(default)]
    pub output: OutputConfig,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub profiles: HashMap<String, ProfileConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DefaultConfig {
    pub profile: Option<String>,
    pub output: Option<String>,
    pub api_version: Option<String>,
    pub page_size: Option<u64>,
    pub timeout: Option<u64>,
    pub retry: Option<u32>,
    pub color: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_true")]
    pub color: bool,
    #[serde(default = "default_page_size")]
    pub page_size: u64,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            format: default_format(),
            color: true,
            page_size: default_page_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_backoff_base")]
    pub retry_backoff_base: u64,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            timeout: default_timeout(),
            max_retries: default_max_retries(),
            retry_backoff_base: default_backoff_base(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProfileConfig {
    pub auth_app: Option<String>,
    pub client_id: Option<String>,
    pub tenant_id: Option<String>,
    pub auth_flow: Option<String>,
    pub scopes: Option<String>,
    pub redirect_uri: Option<String>,
    /// Keep the signed-in user shown as Available in Teams while this profile runs Graph
    /// commands (`src/cli/hold_presence.rs`). Off unless set: `--hold-presence[=BOOL]` and
    /// `TEAMS_CLI_HOLD_PRESENCE` override it either way.
    pub hold_presence: Option<bool>,
}

fn default_format() -> String {
    "auto".to_string()
}
fn default_true() -> bool {
    true
}
fn default_page_size() -> u64 {
    50
}
fn default_timeout() -> u64 {
    30
}
fn default_max_retries() -> u32 {
    3
}
fn default_backoff_base() -> u64 {
    2
}

pub fn config_dir() -> Result<PathBuf> {
    let dir = dirs::config_dir()
        .ok_or_else(|| TeamsError::ConfigError("Cannot determine config directory".into()))?;
    Ok(dir.join(NAMESPACE))
}

pub fn default_config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}

pub fn load_config(path: Option<&str>) -> Result<ConfigFile> {
    let config_path = match path {
        Some(p) => PathBuf::from(p),
        None => default_config_path()?,
    };

    if !config_path.exists() {
        return Ok(ConfigFile::default());
    }

    let content = fs::read_to_string(&config_path).map_err(|e| {
        TeamsError::ConfigError(format!(
            "Failed to read config at {}: {e}",
            config_path.display()
        ))
    })?;

    toml::from_str(&content)
        .map_err(|e| TeamsError::ConfigError(format!("Invalid config TOML: {e}")))
}

pub fn save_config(config: &ConfigFile, path: Option<&str>) -> Result<()> {
    let config_path = match path {
        Some(p) => PathBuf::from(p),
        None => default_config_path()?,
    };
    let content = toml::to_string_pretty(config)
        .map_err(|e| TeamsError::ConfigError(format!("Failed to serialize config: {e}")))?;
    write_config_text(&config_path, &content)
}

/// Resolve the active profile: an explicit `--profile` flag or
/// `TEAMS_CLI_PROFILE` value (delivered via clap) wins even when it is the
/// literal "default", so `auth switch` cannot shadow a profile of that name;
/// otherwise the config's `default.profile`, then "default".
pub fn resolve_profile<'a>(cli_profile: Option<&'a str>, config: &'a ConfigFile) -> &'a str {
    match cli_profile {
        Some(profile) => profile,
        None => config.default.profile.as_deref().unwrap_or("default"),
    }
}

/// Longest name a new profile may have.
pub const MAX_PROFILE_NAME_LEN: usize = 64;

/// Whether `name` may name a new profile: `A-Z a-z 0-9 . _ -`, at most
/// `MAX_PROFILE_NAME_LEN` long, not `.` or `..`. The file token store maps
/// `:`, `/` and `\` to `.`, so wider names could share a token file.
pub fn is_valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PROFILE_NAME_LEN
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Refuse to create a profile under an invalid name, or under one whose token
/// file name matches an existing profile's, ignoring case as macOS and Windows
/// file systems do by default. A profile that already exists, in
/// the config or the token index, keeps its name.
pub fn check_new_profile_name(name: &str, config: &ConfigFile) -> Result<()> {
    check_new_profile_name_with(name, config, crate::auth::keyring::list_profiles)
}

fn check_new_profile_name_with(
    name: &str,
    config: &ConfigFile,
    index: impl FnOnce() -> Result<Vec<String>>,
) -> Result<()> {
    if config.profiles.contains_key(name) {
        return Ok(());
    }
    let indexed = index()?;
    if indexed.iter().any(|p| p == name) {
        return Ok(());
    }
    if !is_valid_profile_name(name) {
        return Err(TeamsError::InvalidInput(format!(
            "Invalid profile name '{name}': use A-Z a-z 0-9 . _ - (max {MAX_PROFILE_NAME_LEN}, not . or ..)"
        )));
    }
    let file_name = crate::auth::keyring::file_store_name(name);
    if let Some(other) = config
        .profiles
        .keys()
        .chain(&indexed)
        .find(|p| crate::auth::keyring::file_store_name(p).eq_ignore_ascii_case(&file_name))
    {
        return Err(TeamsError::InvalidInput(format!(
            "Profile name '{name}' would share a token file with profile '{other}'; choose another"
        )));
    }
    Ok(())
}

pub fn resolve_client_id(
    cli_flag: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> Option<String> {
    if let Some(v) = cli_flag {
        return Some(v.to_string());
    }
    if let Ok(v) = std::env::var("TEAMS_CLI_CLIENT_ID") {
        return Some(v);
    }
    config
        .profiles
        .get(profile)
        .and_then(|p| p.client_id.clone())
}

pub fn resolve_delegated_client_id(
    cli_flag: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> Result<String> {
    if let Some(client_id) = resolve_client_id(cli_flag, profile, config) {
        return Ok(client_id);
    }

    let auth_app = config
        .profiles
        .get(profile)
        .and_then(|p| p.auth_app.as_deref())
        .unwrap_or("oso");

    match auth_app {
        "oso" => Ok(OSO_PUBLIC_CLIENT_ID.to_string()),
        "byo" => Err(TeamsError::InvalidInput(
            "Client ID is required for auth_app = \"byo\". Use --client-id or set TEAMS_CLI_CLIENT_ID".into(),
        )),
        other => Err(TeamsError::InvalidInput(format!(
            "Unsupported auth_app '{other}'. Use 'oso' or 'byo'."
        ))),
    }
}

pub fn resolve_tenant_id(
    cli_flag: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> Option<String> {
    if let Some(v) = cli_flag {
        return Some(v.to_string());
    }
    if let Ok(v) = std::env::var("TEAMS_CLI_TENANT_ID") {
        return Some(v);
    }
    config
        .profiles
        .get(profile)
        .and_then(|p| p.tenant_id.clone())
}

pub fn resolve_delegated_tenant_id(
    cli_flag: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> String {
    resolve_tenant_id(cli_flag, profile, config)
        .unwrap_or_else(|| DEFAULT_DELEGATED_TENANT_ID.to_string())
}

/// The redirect URI for the browser login: flag, `TEAMS_CLI_REDIRECT_URI`,
/// the profile, then the built-in default.
pub fn resolve_redirect_uri(cli_flag: Option<&str>, profile: &str, config: &ConfigFile) -> String {
    if let Some(v) = cli_flag {
        return v.to_string();
    }
    if let Ok(v) = std::env::var("TEAMS_CLI_REDIRECT_URI") {
        return v;
    }
    config
        .profiles
        .get(profile)
        .and_then(|p| p.redirect_uri.clone())
        .unwrap_or_else(|| DEFAULT_REDIRECT_URI.to_string())
}

/// Whether commands hold the signed-in user's presence Available: `--hold-presence[=BOOL]` or
/// `TEAMS_CLI_HOLD_PRESENCE` (clap merges the two, so `cli` is either), then the profile's
/// `hold_presence`, else off. Publishing presence is a visible claim about the person behind the
/// account, so nothing turns it on without being asked.
pub fn resolve_hold_presence(cli: Option<bool>, profile: &str, config: &ConfigFile) -> bool {
    cli.or_else(|| config.profiles.get(profile).and_then(|p| p.hold_presence))
        .unwrap_or(false)
}

/// Where login found the ID it signs in with, for the notice it prints. The
/// order is the resolution order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdSource {
    /// `--client-id` or `--tenant-id`.
    Flag,
    /// `TEAMS_CLI_CLIENT_ID` or `TEAMS_CLI_TENANT_ID`.
    Environment,
    /// The profile's `client_id` or `tenant_id` in the config file.
    Profile,
    /// The built-in public application or the `organizations` tenant.
    BuiltIn,
}

impl IdSource {
    pub fn of(flag: bool, environment: bool, profile: bool) -> Self {
        if flag {
            IdSource::Flag
        } else if environment {
            IdSource::Environment
        } else if profile {
            IdSource::Profile
        } else {
            IdSource::BuiltIn
        }
    }

    pub fn describe(self, profile: &str) -> String {
        match self {
            IdSource::Flag => "from the command line".to_string(),
            IdSource::Environment => "from the environment".to_string(),
            IdSource::Profile => format!("saved in profile '{profile}'"),
            IdSource::BuiltIn => "built-in default".to_string(),
        }
    }
}

/// Set a profile's `client_id`, `tenant_id` and `redirect_uri` in the text of
/// a config file, so that the next `auth login` for the profile signs in
/// through the same application registration without being told again. Only
/// these three keys
/// change; comments, formatting, other profiles and keys this version does
/// not know are left as they were. Blank values are ignored. Returns the new
/// text, or `None` when the profile already holds these values.
pub fn remember_registration(
    text: &str,
    profile: &str,
    client_id: Option<&str>,
    tenant_id: Option<&str>,
    redirect_uri: Option<&str>,
) -> Result<Option<String>> {
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| TeamsError::ConfigError(format!("Invalid config TOML: {e}")))?;
    let not_a_table =
        |name: &str| TeamsError::ConfigError(format!("Config key `{name}` is not a table"));

    let profiles = document
        .entry("profiles")
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            toml_edit::Item::Table(table)
        })
        .as_table_like_mut()
        .ok_or_else(|| not_a_table("profiles"))?;
    let section = profiles
        .entry(profile)
        .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| not_a_table(&format!("profiles.{profile}")))?;

    let mut changed = false;
    for (key, value) in [
        ("client_id", client_id),
        ("tenant_id", tenant_id),
        ("redirect_uri", redirect_uri),
    ] {
        let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            continue;
        };
        if section.get(key).and_then(toml_edit::Item::as_str) == Some(value) {
            continue;
        }
        // An existing value keeps its surrounding whitespace and trailing
        // comment; only the string itself changes.
        match section.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
            Some(existing) => {
                let decor = existing.decor().clone();
                *existing = toml_edit::Value::from(value);
                *existing.decor_mut() = decor;
            }
            None => {
                section.insert(key, toml_edit::value(value));
            }
        }
        changed = true;
    }
    Ok(changed.then(|| document.to_string()))
}

/// Replace the config file with `text`: written `0600` to a temporary file in
/// the same directory and renamed over the original, so a failed write never
/// leaves a truncated config behind. A symlinked config file is written
/// through the link, so the link survives.
pub fn write_config_text(path: &std::path::Path, text: &str) -> Result<()> {
    let resolved = fs::canonicalize(path).ok();
    let path = resolved.as_deref().unwrap_or(path);
    let fail = |e: std::io::Error| {
        TeamsError::ConfigError(format!("Failed to write config to {}: {e}", path.display()))
    };
    let dir = path.parent().ok_or_else(|| {
        TeamsError::ConfigError(format!("Config path {} has no directory", path.display()))
    })?;
    fs::create_dir_all(dir).map_err(fail)?;
    let tmp = dir.join(format!(".config.toml.{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut file| {
        use std::io::Write;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(fail(e));
    }
    Ok(())
}

/// Append `offline_access` to a delegated scope string when it is missing, so
/// the identity platform always issues a refresh token.
pub fn ensure_offline_access(scopes: &str) -> String {
    let trimmed = scopes.trim();
    if trimmed.split_whitespace().any(|s| s == "offline_access") {
        trimmed.to_string()
    } else {
        format!("{trimmed} offline_access")
    }
}

/// Resolve an explicitly configured delegated scope override: CLI flag or
/// `TEAMS_CLI_SCOPES` env var (delivered via clap), then the profile's
/// `scopes`. Returns `None` when neither is set so callers can pick their own
/// fallback — login falls back to the defaults, refresh to the stored token's
/// scope. Blank values fall through so an empty env var cannot produce an
/// empty OAuth scope request. Overrides always get `offline_access` appended.
pub fn resolve_delegated_scopes_override(
    scopes_arg: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> Option<String> {
    let non_blank = |s: &str| {
        let trimmed = s.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    };

    scopes_arg
        .and_then(non_blank)
        .or_else(|| {
            config
                .profiles
                .get(profile)
                .and_then(|p| p.scopes.as_deref())
                .and_then(non_blank)
        })
        .map(|scopes| ensure_offline_access(&scopes))
}

/// Resolve the delegated scope string for login: the explicit override when
/// set, otherwise the default delegated scopes.
pub fn resolve_delegated_scopes(
    scopes_arg: Option<&str>,
    profile: &str,
    config: &ConfigFile,
) -> String {
    resolve_delegated_scopes_override(scopes_arg, profile, config)
        .unwrap_or_else(|| DEFAULT_DELEGATED_SCOPES.to_string())
}

pub fn resolve_client_secret(cli_flag: Option<&str>) -> Option<String> {
    if let Some(v) = cli_flag {
        return Some(v.to_string());
    }
    if let Ok(v) = std::env::var("TEAMS_CLI_CLIENT_SECRET") {
        return Some(v);
    }
    None
}

pub fn resolve_output_format<'a>(
    cli_flag: Option<&'a str>,
    config: &'a ConfigFile,
) -> Option<&'a str> {
    cli_flag
        .or(config.default.output.as_deref())
        .or(Some(config.output.format.as_str()))
}

pub fn effective_network_config(
    config: &ConfigFile,
    cli_timeout: Option<u64>,
    cli_retry: Option<u32>,
) -> NetworkConfig {
    let mut network = config.network.clone();

    if let Some(timeout) = config.default.timeout {
        network.timeout = timeout;
    }
    if let Some(retry) = config.default.retry {
        network.max_retries = retry;
    }
    if let Some(timeout) = cli_timeout {
        network.timeout = timeout;
    }
    if let Some(retry) = cli_retry {
        network.max_retries = retry;
    }

    network
}

pub fn effective_page_size(config: &ConfigFile, cli_page_size: Option<u64>) -> u64 {
    cli_page_size
        .or(config.default.page_size)
        .unwrap_or(config.output.page_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_has_sane_values() {
        let config = ConfigFile::default();
        assert_eq!(config.output.format, "auto");
        assert!(config.output.color);
        assert_eq!(config.output.page_size, 50);
        assert_eq!(config.network.timeout, 30);
        assert_eq!(config.network.max_retries, 3);
        assert!(config.profiles.is_empty());
    }

    #[test]
    fn parse_config_toml() {
        let toml_str = r#"
[default]
profile = "work"

[output]
format = "json"
color = false
page_size = 100

[network]
timeout = 60
max_retries = 5

[profiles.work]
client_id = "abc-123"
tenant_id = "tenant-456"
auth_flow = "device-code"
scopes = "User.Read People.Read offline_access"
"#;
        let config: ConfigFile = toml::from_str(toml_str).unwrap();
        assert_eq!(config.default.profile.as_deref(), Some("work"));
        assert_eq!(config.output.format, "json");
        assert!(!config.output.color);
        assert_eq!(config.output.page_size, 100);
        assert_eq!(config.network.timeout, 60);
        assert_eq!(config.network.max_retries, 5);

        let work = config.profiles.get("work").unwrap();
        assert_eq!(work.client_id.as_deref(), Some("abc-123"));
        assert_eq!(work.tenant_id.as_deref(), Some("tenant-456"));
        assert_eq!(work.auth_flow.as_deref(), Some("device-code"));
        assert_eq!(
            work.scopes.as_deref(),
            Some("User.Read People.Read offline_access")
        );
    }

    #[test]
    fn save_and_load_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let path_str = path.to_str().unwrap();

        let mut config = ConfigFile::default();
        config.default.profile = Some("test".into());

        save_config(&config, Some(path_str)).unwrap();
        let loaded = load_config(Some(path_str)).unwrap();
        assert_eq!(loaded.default.profile.as_deref(), Some("test"));
    }

    #[test]
    fn resolve_profile_uses_cli_override() {
        let config = ConfigFile::default();
        assert_eq!(resolve_profile(Some("custom"), &config), "custom");
    }

    #[test]
    fn resolve_profile_uses_config_default() {
        let mut config = ConfigFile::default();
        config.default.profile = Some("work".into());
        assert_eq!(resolve_profile(None, &config), "work");
    }

    #[test]
    fn resolve_profile_falls_back_to_default_name() {
        let config = ConfigFile::default();
        assert_eq!(resolve_profile(None, &config), "default");
    }

    #[test]
    fn profile_names_are_limited_to_a_file_safe_set() {
        for name in ["default", "work", "customer.a", "a_b-C9", &"x".repeat(64)] {
            assert!(is_valid_profile_name(name), "{name}");
        }
        for name in [
            "",
            ".",
            "..",
            "customer/a",
            "a\\b",
            "a:b",
            "a b",
            "ñ",
            &"x".repeat(65),
        ] {
            assert!(!is_valid_profile_name(name), "{name}");
        }
    }

    /// The name the CLI falls back to must itself be a valid new name.
    #[test]
    fn the_default_profile_name_is_valid() {
        let config = ConfigFile::default();
        assert!(is_valid_profile_name(resolve_profile(None, &config)));
    }

    #[test]
    fn check_new_profile_name_keeps_existing_profiles() {
        let mut config = ConfigFile::default();
        let err =
            check_new_profile_name_with("customer/a", &config, || Ok(Vec::new())).unwrap_err();
        assert_eq!(err.exit_code(), 2);
        check_new_profile_name_with("customer/a", &config, || Ok(vec!["customer/a".into()]))
            .unwrap();
        config
            .profiles
            .insert("customer/a".into(), ProfileConfig::default());
        check_new_profile_name_with("customer/a", &config, || Ok(Vec::new())).unwrap();
    }

    #[test]
    fn check_new_profile_name_reports_an_unreadable_index() {
        let config = ConfigFile::default();
        let unreadable = || Err(TeamsError::KeyringError("denied".into()));
        for name in ["other/b", "valid"] {
            let err = check_new_profile_name_with(name, &config, unreadable).unwrap_err();
            assert_eq!(err.exit_code(), 10);
        }
    }

    #[test]
    fn check_new_profile_name_refuses_a_shared_token_file() {
        let mut config = ConfigFile::default();
        let legacy = || Ok(vec!["customer/a".to_string()]);
        let err = check_new_profile_name_with("customer.a", &config, legacy).unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("customer/a"), "{err}");
        check_new_profile_name_with("customer.b", &config, legacy).unwrap();
        let existing = || Ok(vec!["Work".to_string()]);
        let err = check_new_profile_name_with("work", &config, existing).unwrap_err();
        assert!(err.to_string().contains("'Work'"), "{err}");

        config
            .profiles
            .insert("customer:a".into(), ProfileConfig::default());
        let err =
            check_new_profile_name_with("customer.a", &config, || Ok(Vec::new())).unwrap_err();
        assert!(err.to_string().contains("customer:a"), "{err}");
    }

    #[test]
    fn resolve_profile_explicit_default_beats_config_default() {
        // An explicit --profile default must address the profile named
        // "default" even after `auth switch` set another config default.
        let mut config = ConfigFile::default();
        config.default.profile = Some("work".into());
        assert_eq!(resolve_profile(Some("default"), &config), "default");
    }

    #[test]
    fn hold_presence_is_off_unless_asked_for() {
        let mut config = ConfigFile::default();
        assert!(!resolve_hold_presence(None, "default", &config));

        config.profiles.insert(
            "bot".into(),
            ProfileConfig {
                hold_presence: Some(true),
                ..Default::default()
            },
        );
        // The profile's setting applies to that profile only.
        assert!(resolve_hold_presence(None, "bot", &config));
        assert!(!resolve_hold_presence(None, "default", &config));
        // The flag or environment variable wins either way.
        assert!(!resolve_hold_presence(Some(false), "bot", &config));
        assert!(resolve_hold_presence(Some(true), "default", &config));
    }

    #[test]
    fn hold_presence_reads_from_a_profile_in_toml() {
        let config: ConfigFile = toml::from_str(
            "[profiles.bot]\nhold_presence = true\n\n[profiles.me]\nclient_id = \"x\"\n",
        )
        .unwrap();
        assert_eq!(config.profiles["bot"].hold_presence, Some(true));
        assert_eq!(config.profiles["me"].hold_presence, None);
    }

    #[test]
    fn resolve_client_id_priority() {
        let mut config = ConfigFile::default();
        config.profiles.insert(
            "test".into(),
            ProfileConfig {
                auth_app: None,
                client_id: Some("from-config".into()),
                tenant_id: None,
                auth_flow: None,
                scopes: None,
                redirect_uri: None,
                hold_presence: None,
            },
        );

        // CLI flag takes priority
        assert_eq!(
            resolve_client_id(Some("from-cli"), "test", &config),
            Some("from-cli".into())
        );

        // Falls back to config profile
        assert_eq!(
            resolve_client_id(None, "test", &config),
            Some("from-config".into())
        );

        // Returns None if not in config
        assert_eq!(resolve_client_id(None, "nonexistent", &config), None);
    }

    #[test]
    fn delegated_auth_defaults_to_oso_app_and_organizations_tenant() {
        let config = ConfigFile::default();

        assert_eq!(
            resolve_delegated_client_id(None, "default", &config).unwrap(),
            OSO_PUBLIC_CLIENT_ID
        );
        assert_eq!(
            resolve_delegated_tenant_id(None, "default", &config),
            DEFAULT_DELEGATED_TENANT_ID
        );
    }

    #[test]
    fn resolve_redirect_uri_priority() {
        let mut config = ConfigFile::default();
        assert_eq!(
            resolve_redirect_uri(None, "work", &config),
            DEFAULT_REDIRECT_URI
        );
        config.profiles.insert(
            "work".to_string(),
            ProfileConfig {
                redirect_uri: Some("http://localhost:9400".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(
            resolve_redirect_uri(None, "work", &config),
            "http://localhost:9400"
        );
        assert_eq!(
            resolve_redirect_uri(Some("http://localhost:9500"), "work", &config),
            "http://localhost:9500"
        );
    }

    #[test]
    fn default_delegated_scopes_avoid_admin_required_channel_read() {
        assert!(DEFAULT_DELEGATED_SCOPES.contains("ChatMessage.Send"));
        assert!(DEFAULT_DELEGATED_SCOPES.contains("ChannelMessage.Send"));
        assert!(!DEFAULT_DELEGATED_SCOPES.contains("ChannelMessage.Read.All"));
    }

    #[test]
    fn default_delegated_scopes_allow_presence_writes() {
        let scopes: Vec<&str> = DEFAULT_DELEGATED_SCOPES.split_whitespace().collect();
        assert!(scopes.contains(&"Presence.Read.All"));
        assert!(scopes.contains(&"Presence.ReadWrite"));
    }

    fn config_with_profile_scopes(scopes: Option<&str>) -> ConfigFile {
        let mut config = ConfigFile::default();
        config.profiles.insert(
            "work".into(),
            ProfileConfig {
                scopes: scopes.map(|s| s.to_string()),
                ..ProfileConfig::default()
            },
        );
        config
    }

    #[test]
    fn resolve_delegated_scopes_defaults_when_unset() {
        let config = ConfigFile::default();
        assert_eq!(
            resolve_delegated_scopes(None, "default", &config),
            DEFAULT_DELEGATED_SCOPES
        );
    }

    #[test]
    fn resolve_delegated_scopes_override_none_when_unset() {
        let config = ConfigFile::default();
        assert_eq!(
            resolve_delegated_scopes_override(None, "default", &config),
            None
        );
    }

    #[test]
    fn resolve_delegated_scopes_override_some_for_profile_value() {
        let config = config_with_profile_scopes(Some("User.Read People.Read"));
        assert_eq!(
            resolve_delegated_scopes_override(None, "work", &config).as_deref(),
            Some("User.Read People.Read offline_access")
        );
    }

    #[test]
    fn resolve_delegated_scopes_uses_profile_and_appends_offline_access() {
        let config = config_with_profile_scopes(Some("User.Read People.Read"));
        assert_eq!(
            resolve_delegated_scopes(None, "work", &config),
            "User.Read People.Read offline_access"
        );
    }

    #[test]
    fn resolve_delegated_scopes_preserves_existing_offline_access() {
        let config = config_with_profile_scopes(Some("User.Read offline_access People.Read"));
        assert_eq!(
            resolve_delegated_scopes(None, "work", &config),
            "User.Read offline_access People.Read"
        );
    }

    #[test]
    fn resolve_delegated_scopes_cli_value_beats_profile() {
        let config = config_with_profile_scopes(Some("User.Read People.Read"));
        assert_eq!(
            resolve_delegated_scopes(Some("Chat.ReadWrite"), "work", &config),
            "Chat.ReadWrite offline_access"
        );
    }

    #[test]
    fn resolve_delegated_scopes_blank_values_fall_through() {
        let blank_profile = config_with_profile_scopes(Some("   "));
        assert_eq!(
            resolve_delegated_scopes(Some("  "), "work", &blank_profile),
            DEFAULT_DELEGATED_SCOPES
        );

        let config = config_with_profile_scopes(Some("User.Read"));
        assert_eq!(
            resolve_delegated_scopes(Some(""), "work", &config),
            "User.Read offline_access"
        );
    }

    #[test]
    fn delegated_auth_byo_requires_client_id() {
        let mut config = ConfigFile::default();
        config.profiles.insert(
            "locked".into(),
            ProfileConfig {
                auth_app: Some("byo".into()),
                client_id: None,
                tenant_id: Some("tenant".into()),
                auth_flow: Some("device-code".into()),
                scopes: None,
                redirect_uri: None,
                hold_presence: None,
            },
        );

        assert!(resolve_delegated_client_id(None, "locked", &config).is_err());
    }

    #[test]
    fn resolve_output_format_priority() {
        let mut config = ConfigFile::default();
        config.output.format = "plain".into();
        assert_eq!(resolve_output_format(None, &config), Some("plain"));

        config.default.output = Some("json".into());
        assert_eq!(resolve_output_format(None, &config), Some("json"));
        assert_eq!(resolve_output_format(Some("human"), &config), Some("human"));
    }

    #[test]
    fn effective_network_config_applies_default_and_cli_overrides() {
        let mut config = ConfigFile::default();
        config.network.timeout = 30;
        config.network.max_retries = 3;
        config.default.timeout = Some(45);
        config.default.retry = Some(4);

        let from_default = effective_network_config(&config, None, None);
        assert_eq!(from_default.timeout, 45);
        assert_eq!(from_default.max_retries, 4);

        let from_cli = effective_network_config(&config, Some(10), Some(1));
        assert_eq!(from_cli.timeout, 10);
        assert_eq!(from_cli.max_retries, 1);
    }

    #[test]
    fn effective_page_size_priority() {
        let mut config = ConfigFile::default();
        config.output.page_size = 50;
        assert_eq!(effective_page_size(&config, None), 50);

        config.default.page_size = Some(75);
        assert_eq!(effective_page_size(&config, None), 75);
        assert_eq!(effective_page_size(&config, Some(100)), 100);
    }

    #[test]
    fn namespace_accepts_directory_safe_names() {
        let longest = format!("teams-cli-{}", "x".repeat(54));
        for name in [
            "teams-cli",
            "teams-cli-dev",
            "teams-cli-2",
            "teams-cli-a-b",
            "teams-cli--",
            &longest,
        ] {
            assert!(is_valid_namespace(name), "{name} should be accepted");
        }
    }

    #[test]
    fn namespace_rejects_names_unsafe_as_a_directory_or_service() {
        let too_long = format!("teams-cli-{}", "x".repeat(55));
        let rejected = [
            "",
            "teams",
            "teams-cli-",
            "teams-clix",
            "TEAMS-CLI",
            "Teams-cli-dev",
            "teams-cli-Dev",
            "teams-cli-a.b",
            "teams-cli-a_b",
            "teams-cli-../outside",
            "teams-cli-a/b",
            "teams-cli-dév",
            "CON",
            &too_long,
        ];
        for name in rejected {
            assert!(!is_valid_namespace(name), "{name:?} should be rejected");
        }
    }

    #[test]
    fn debug_builds_default_to_a_separate_namespace() {
        if option_env!("TEAMS_CLI_BUILD_NAMESPACE").is_none() {
            let expected = if cfg!(debug_assertions) {
                "teams-cli-dev"
            } else {
                RELEASE_NAMESPACE
            };
            assert_eq!(NAMESPACE, expected);
        }
    }

    #[test]
    fn config_dir_is_named_after_the_namespace() {
        assert_eq!(config_dir().unwrap().file_name().unwrap(), NAMESPACE);
    }

    #[test]
    fn version_line_names_only_a_non_release_namespace() {
        assert_eq!(version_line("1.2.3", RELEASE_NAMESPACE), "1.2.3");
        assert_eq!(
            version_line("1.2.3", "teams-cli-dev"),
            "1.2.3 (storage namespace teams-cli-dev)"
        );
    }

    fn remember(
        text: &str,
        profile: &str,
        client: Option<&str>,
        tenant: Option<&str>,
        redirect: Option<&str>,
    ) -> String {
        remember_registration(text, profile, client, tenant, redirect)
            .unwrap()
            .expect("the registration should change the file")
    }

    fn parse(text: &str) -> ConfigFile {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn remember_registration_creates_the_file_and_the_profile() {
        let text = remember(
            "",
            "benbot",
            Some("app-1"),
            Some("tenant-1"),
            Some("http://localhost:8400"),
        );
        assert_eq!(
            text,
            "[profiles.benbot]\nclient_id = \"app-1\"\ntenant_id = \"tenant-1\"\nredirect_uri = \"http://localhost:8400\"\n"
        );
    }

    /// Only the two keys change: a hand-edited file keeps its comments, its
    /// layout, other profiles, the profile's other settings, and keys this
    /// version of the CLI does not know.
    #[test]
    fn remember_registration_edits_only_the_two_keys() {
        let original = "\
# Accounts I use
[default]
profile = \"work\"   # the usual one
future_setting = true

[profiles.work]
# Private app registration
auth_app = \"byo\"
client_id = \"old-app\"
tenant_id = \"tenant-1\"
scopes = \"User.Read\"

[profiles.other]
client_id = \"other-app\"
";
        let text = remember(original, "work", Some("new-app"), None, None);
        assert_eq!(
            text,
            original.replace("client_id = \"old-app\"", "client_id = \"new-app\"")
        );
    }

    #[test]
    fn remember_registration_keeps_a_replaced_value_s_comment_and_spacing() {
        let original = "[profiles.work]\nclient_id  =  \"old-app\"   # customer app\n";
        let text = remember(original, "work", Some("new-app"), None, None);
        assert_eq!(
            text,
            "[profiles.work]\nclient_id  =  \"new-app\"   # customer app\n"
        );
    }

    #[test]
    fn remember_registration_edits_dotted_and_inline_profiles() {
        let dotted = "profiles.work.client_id = \"old-app\"\n";
        assert_eq!(
            remember(dotted, "work", Some("new-app"), None, None),
            "profiles.work.client_id = \"new-app\"\n"
        );
        let inline = "[profiles]\nwork = { client_id = \"old-app\" }\n";
        assert_eq!(
            remember(inline, "work", Some("new-app"), None, None),
            "[profiles]\nwork = { client_id = \"new-app\" }\n"
        );
    }

    #[test]
    fn remember_registration_adds_a_profile_beside_existing_ones() {
        let original = "[profiles.work]\nclient_id = \"app-1\"\n";
        let text = remember(original, "benbot", Some("app-2"), None, None);
        let config = parse(&text);
        assert_eq!(config.profiles["work"].client_id.as_deref(), Some("app-1"));
        assert_eq!(
            config.profiles["benbot"].client_id.as_deref(),
            Some("app-2")
        );
        assert!(text.starts_with(original));
    }

    #[test]
    fn remember_registration_saves_nothing_when_nothing_changes() {
        let original = "[profiles.work]\nclient_id = \"app-1\"\ntenant_id = \"tenant-1\"\n";
        for (client, tenant) in [
            (Some("app-1"), Some("tenant-1")),
            (None, None),
            (Some("  "), Some("")),
        ] {
            assert_eq!(
                remember_registration(original, "work", client, tenant, None).unwrap(),
                None
            );
        }
        assert_eq!(
            remember_registration("", "new", None, None, None).unwrap(),
            None
        );
    }

    #[test]
    fn remember_registration_trims_values_and_ignores_blank_ones() {
        let original = "[profiles.work]\nclient_id = \"app-1\"\ntenant_id = \"tenant-1\"\n";
        let config = parse(&remember(
            original,
            "work",
            Some(" app-2 "),
            Some(" "),
            None,
        ));
        assert_eq!(config.profiles["work"].client_id.as_deref(), Some("app-2"));
        assert_eq!(
            config.profiles["work"].tenant_id.as_deref(),
            Some("tenant-1")
        );
    }

    #[test]
    fn remember_registration_refuses_a_file_it_cannot_edit_safely() {
        assert!(
            remember_registration("profiles = \"x\"\n", "work", Some("a"), None, None).is_err()
        );
        assert!(remember_registration("[profiles\n", "work", Some("a"), None, None).is_err());
    }

    /// The saved IDs are what the next login resolves when it is given none,
    /// including for a profile that requires its own application.
    #[test]
    fn a_remembered_registration_is_used_by_the_next_login() {
        let text = remember(
            "[profiles.work]\nauth_app = \"byo\"\n",
            "work",
            Some("app-1"),
            Some("tenant-1"),
            None,
        );
        let config = parse(&text);
        assert_eq!(
            resolve_delegated_client_id(None, "work", &config).unwrap(),
            "app-1"
        );
        assert_eq!(
            resolve_delegated_tenant_id(None, "work", &config),
            "tenant-1"
        );
        assert_eq!(
            resolve_delegated_client_id(Some("app-2"), "work", &config).unwrap(),
            "app-2"
        );
    }

    #[test]
    fn write_config_text_replaces_the_file_privately() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.toml");
        write_config_text(&path, "a = 1\n").unwrap();
        write_config_text(&path, "a = 2\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "a = 2\n");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    /// A config file kept elsewhere, such as in a dotfiles repository, and
    /// linked into place stays linked; the edit lands in the target.
    #[cfg(unix)]
    #[test]
    fn write_config_text_writes_through_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("dotfiles-config.toml");
        let link = dir.path().join("config.toml");
        fs::write(&target, "a = 1\n").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        write_config_text(&link, "a = 2\n").unwrap();
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "a = 2\n");
    }

    /// `save_config` replaces the file rather than truncating it, so a write
    /// that fails, here for want of a writable directory, keeps the old file.
    #[cfg(unix)]
    #[test]
    fn save_config_failure_keeps_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[default]\nprofile = \"old\"\n").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();

        let mut config = ConfigFile::default();
        config.default.profile = Some("new".into());
        let saved = save_config(&config, path.to_str());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();

        assert!(matches!(saved, Err(TeamsError::ConfigError(_))));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[default]\nprofile = \"old\"\n"
        );
    }

    #[test]
    fn id_source_follows_the_resolution_order() {
        assert_eq!(IdSource::of(true, true, true), IdSource::Flag);
        assert_eq!(IdSource::of(false, true, true), IdSource::Environment);
        assert_eq!(IdSource::of(false, false, true), IdSource::Profile);
        assert_eq!(IdSource::of(false, false, false), IdSource::BuiltIn);
        assert_eq!(
            IdSource::Profile.describe("work"),
            "saved in profile 'work'"
        );
    }
}
