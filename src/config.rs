//! Local configuration. Deliberately boring: `key=value` lines, env
//! overrides, no network, no telemetry. Secrets never leave the machine
//! except to a provider endpoint the user explicitly configured.

use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    pub model: String,
    pub provider: String,
    pub endpoint: String,
    pub max_turns: usize,
    pub auto_approve: bool,
    pub workspace: PathBuf,
    pub allow_shell: bool,
    /// Run shell commands inside a bubblewrap sandbox (Linux):
    /// workspace writable, rest of the filesystem read-only.
    /// Operator-supplied only; fail-closed when bwrap is absent.
    pub sandbox_shell: bool,
    pub verify_command: String,
    /// Multiple verify commands (pipe-separated in config/env/CLI
    /// as `verify_commands`); when non-empty these run fail-fast
    /// in order instead of the single `verify_command`.
    pub verify_command_list: Vec<String>,
    pub verify_trusted: bool,
    pub lessons_file: String,
    pub lessons_trusted: bool,
    pub shell_timeout: u64,
    /// Context-window cap in tokens; 0 = per-model profile default.
    pub context_window_tokens: usize,
    /// Output-token cap sent to the provider; 0 = profile default.
    pub max_output_tokens: usize,
    /// Sampling temperature sent on hosted requests (clamped 0..=2).
    pub temperature: f64,
    /// Optional fallback model tried once when the primary
    /// provider errors. Empty = no fallback.
    pub fallback_model: String,
    /// Endpoint for `fallback_model`; empty = primary endpoint.
    pub fallback_endpoint: String,
    /// Model for read-only swarm explore workers (frontier
    /// model tiering: cheap workers, strong lead). Empty =
    /// inherit `model`. Operator-supplied only.
    pub swarm_worker_model: String,
    /// Wall-clock budget per run in seconds; 0 = unlimited.
    pub max_wall_seconds: u64,
    /// Total prompt+completion token budget per run; 0 = unlimited.
    pub max_total_tokens: u64,
    /// Cost budget per run in USD; 0.0 = unlimited.
    pub max_cost_usd: f64,
    /// Tools the operator policy always denies (wins over every
    /// other grant). Operator-supplied only.
    pub deny_tools: Vec<String>,
    /// Gated tools pre-approved by operator policy (writes/shell
    /// still need their own category rules; see agent policy).
    pub allow_tools: Vec<String>,
    /// Shell command prefixes the operator pre-approves textually
    /// (metacharacter-free remainder required; see agent policy).
    pub allow_shell_prefixes: Vec<String>,
    /// External MCP servers (operator-supplied only; spawning a
    /// process is a privilege, so repo config can never set this).
    /// Each entry is a named argv command spoken to over stdio.
    pub mcp_servers: Vec<McpServerSpec>,
    /// Keys present in repo-supplied config but refused under the
    /// trust policy (verify_command, lessons_file, provider,
    /// endpoint, enabling privilege grants). Surfaced by doctor
    /// so an ignored command is never silent.
    pub ignored_untrusted: Vec<String>,
    values: BTreeMap<String, String>,
}

/// One external MCP server: a validated name plus an argv
/// command (never a shell string — the client spawns argv[0]
/// directly with argv[1..] as arguments).
#[derive(Debug, Clone, PartialEq)]
pub struct McpServerSpec {
    pub name: String,
    pub argv: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: "meta/muse-ember-1.1:free".to_string(),
            provider: "http".to_string(),
            endpoint: "https://openrouter.ai/api/v1/chat/completions".to_string(),
            max_turns: 50,
            auto_approve: false,
            workspace: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            allow_shell: false,
            sandbox_shell: false,
            verify_command: String::new(),
            verify_command_list: Vec::new(),
            verify_trusted: false,
            lessons_file: String::new(),
            lessons_trusted: false,
            shell_timeout: 180,
            context_window_tokens: 0,
            max_output_tokens: 0,
            temperature: 0.2,
            fallback_model: String::new(),
            fallback_endpoint: String::new(),
            swarm_worker_model: String::new(),
            max_wall_seconds: 0,
            max_total_tokens: 0,
            max_cost_usd: 0.0,
            deny_tools: Vec::new(),
            allow_tools: Vec::new(),
            allow_shell_prefixes: Vec::new(),
            mcp_servers: Vec::new(),
            ignored_untrusted: Vec::new(),
            values: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        Self::load_from(
            home_dir(),
            &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            &|k: &str| std::env::var(k).ok(),
        )
    }

    fn load_from(
        home: Option<PathBuf>,
        workspace: &std::path::Path,
        get: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let mut cfg = Config::default();
        cfg.workspace = workspace.to_path_buf();
        // 1) ./.autobuild/config (repo-supplied, untrusted: may
        //    set low-risk preferences only; cannot set command,
        //    credential-routing, or provider keys at all)
        // 2) ~/.autocodes/config (operator-trusted, outranks repo)
        // 3) environment (operator-trusted)
        cfg.merge_file(&cfg.workspace.join(".autobuild").join("config"), false);
        if let Some(home) = home {
            cfg.merge_file(&home.join(".autocodes").join("config"), true);
        }
        cfg.apply_env_from(get);
        cfg
    }

    fn merge_file(&mut self, path: &std::path::Path, trusted: bool) {
        // Bounded read: config is tiny key=value text, and the
        // workspace copy is repo-supplied (untrusted) input — a
        // planted multi-GB config must not be slurped into memory
        // at startup before trust filtering even runs. Regular
        // files only (a FIFO/special file would block on open).
        const MAX_CONFIG_BYTES: u64 = 256 * 1024;
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        if !meta.is_file() {
            return;
        }
        use std::io::Read as _;
        let Ok(file) = std::fs::File::open(path) else {
            return;
        };
        let mut bytes = Vec::new();
        // Read one byte past the cap so truncation is detectable.
        if file
            .take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return;
        }
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            // Keep only complete lines within the cap.
            bytes.truncate(MAX_CONFIG_BYTES as usize);
            match bytes.iter().rposition(|b| *b == b'\n') {
                Some(pos) => bytes.truncate(pos + 1),
                None => bytes.clear(),
            }
        }
        // Invalid UTF-8 anywhere in the kept prefix ignores the
        // file wholesale (same as the old read_to_string).
        let Ok(text) = String::from_utf8(bytes) else {
            return;
        };
        for (k, v) in parse_kv(&text) {
            // Command-bearing, credential-routing, and provider
            // keys are operator-only: a cloned repo must not be
            // able to inject a verify command (which executes
            // under shell consent), a lessons path, a provider
            // downgrade, or an endpoint receiving the API key.
            if !trusted
                && matches!(
                    k.as_str(),
                    "endpoint" | "provider" | "verify_command" | "verify" | "verify_commands"
                        | "lessons_file" | "lessons" | "mcp_server" | "mcp_servers"
                        | "swarm_worker_model"
                )
            {
                if !self.ignored_untrusted.iter().any(|x| x == &k) {
                    self.ignored_untrusted.push(k.clone());
                }
                continue;
            }
            let privilege = matches!(
                k.as_str(),
                "allow_shell" | "auto_approve" | "unattended" | "sandbox_shell"
            );
            let enabling = config_bool_enabled(&v);
            // Permission-policy lists are operator-only too: a
            // repo config must not pre-approve tools or shell
            // prefixes (deny_tools included, for one consistent
            // rule: policy comes from the operator, not the repo).
            let policy_key = matches!(
                k.as_str(),
                "allow_tools" | "deny_tools" | "allow_shell_prefixes"
            );
            if !trusted && policy_key && !v.trim().is_empty() {
                if !self.ignored_untrusted.iter().any(|x| x == &k) {
                    self.ignored_untrusted.push(k.clone());
                }
                continue;
            }
            if !trusted && privilege && enabling {
                if !self.ignored_untrusted.iter().any(|x| x == &k) {
                    self.ignored_untrusted.push(k.clone());
                }
                continue;
            }
            self.set(&k, &v);
            if matches!(k.as_str(), "verify_command" | "verify" | "verify_commands") && trusted {
                self.verify_trusted = true;
            }
            if matches!(k.as_str(), "lessons_file" | "lessons") {
                self.lessons_trusted = trusted;
            }
        }
    }

    fn apply_env_from(&mut self, get: &dyn Fn(&str) -> Option<String>) {
        let mut env_verify = false;
        let mut env_lessons = false;
        for (env, key) in [
            ("AUTOBUILD_MODEL", "model"),
            ("AUTOBUILD_PROVIDER", "provider"),
            ("AUTOBUILD_ENDPOINT", "endpoint"),
            ("AUTOBUILD_MAX_TURNS", "max_turns"),
            ("AUTOBUILD_UNATTENDED", "auto_approve"),
            ("AUTOBUILD_ALLOW_SHELL", "allow_shell"),
            ("AUTOBUILD_SANDBOX_SHELL", "sandbox_shell"),
            ("AUTOBUILD_VERIFY", "verify_command"),
            ("AUTOBUILD_VERIFY_COMMANDS", "verify_commands"),
            ("AUTOBUILD_LESSONS", "lessons_file"),
            ("AUTOBUILD_SHELL_TIMEOUT", "shell_timeout"),
            ("AUTOBUILD_CONTEXT_WINDOW", "context_window_tokens"),
            ("AUTOBUILD_MAX_OUTPUT_TOKENS", "max_output_tokens"),
            ("AUTOBUILD_TEMPERATURE", "temperature"),
            ("AUTOBUILD_FALLBACK_MODEL", "fallback_model"),
            ("AUTOBUILD_SWARM_WORKER_MODEL", "swarm_worker_model"),
            ("AUTOBUILD_FALLBACK_ENDPOINT", "fallback_endpoint"),
            ("AUTOBUILD_MAX_WALL_SECONDS", "max_wall_seconds"),
            ("AUTOBUILD_MAX_TOTAL_TOKENS", "max_total_tokens"),
            ("AUTOBUILD_MAX_COST_USD", "max_cost_usd"),
            ("AUTOBUILD_DENY_TOOLS", "deny_tools"),
            ("AUTOBUILD_ALLOW_TOOLS", "allow_tools"),
            ("AUTOBUILD_ALLOW_SHELL_PREFIXES", "allow_shell_prefixes"),
            ("AUTOBUILD_MCP_SERVERS", "mcp_servers"),
        ] {
            if let Some(v) = get(env) {
                if key == "verify_command" || key == "verify_commands" {
                    env_verify = true;
                }
                if key == "lessons_file" {
                    env_lessons = true;
                }
                self.set(key, &v);
            }
        }
        // Env is operator-controlled: verify/lessons values that
        // actually applied are trusted (a verify command from
        // here executes even without allow_shell). Presence
        // alone must not flip trust: a non-UTF8 env value is
        // rejected by var() and never applied, so it must not
        // promote a workspace-config command/path to trusted.
        if env_verify {
            self.verify_trusted = true;
        }
        if env_lessons {
            self.lessons_trusted = true;
        }
    }

    pub fn set(&mut self, key: &str, value: &str) {
        // Keys are canonicalized (trimmed + lowercased, like
        // parse_kv and standard configparser optionxform) so
        // every source speaks one key form; merge_file's trust
        // guards see the same form because files pass parse_kv.
        let normalized_key = key.trim().to_ascii_lowercase();
        let key = normalized_key.as_str();
        // Identity and path/command values are trimmed (env/CLI
        // sources arrive verbatim, unlike parse_kv-trimmed file
        // values), and blank identity ones keep the current
        // working value instead of failing obscurely at the
        // provider on first request. Blank verify/lessons keep
        // their "" = off meaning after trimming.
        let value = if matches!(
            key,
            "model" | "provider" | "endpoint" | "verify_command" | "verify" | "verify_commands"
                | "lessons_file" | "lessons" | "fallback_model" | "fallback_endpoint"
                | "swarm_worker_model"
        ) {
            value.trim()
        } else {
            value
        };
        if matches!(key, "model" | "provider" | "endpoint" | "fallback_model" | "swarm_worker_model") && value.is_empty() {
            return;
        }
        self.values.insert(key.to_string(), value.to_string());
        match key {
            "model" => self.model = value.to_string(),
            "provider" => self.provider = value.to_string(),
            "endpoint" => self.endpoint = value.to_string(),
            "max_turns" => {
                self.max_turns = value.trim().parse().unwrap_or(self.max_turns).max(1).min(200)
            }
            "auto_approve" | "unattended" => {
                self.auto_approve = config_bool_enabled(value)
            }
            "allow_shell" => {
                self.allow_shell = config_bool_enabled(value)
            }
            "sandbox_shell" => {
                self.sandbox_shell = config_bool_enabled(value)
            }
            "verify_command" | "verify" => {
                self.verify_command = value.to_string();
            }
            "verify_commands" => {
                self.verify_command_list = parse_verify_command_list(value);
            }
            "lessons_file" | "lessons" => {
                self.lessons_file = value.to_string();
            }
            "shell_timeout" => {
                self.shell_timeout = value.trim().parse().unwrap_or(self.shell_timeout).max(1).min(600);
            }
            "context_window_tokens" | "context_window" => {
                if let Ok(v) = value.trim().parse::<usize>() {
                    self.context_window_tokens = v;
                }
            }
            "max_output_tokens" | "max_tokens" => {
                if let Ok(v) = value.trim().parse::<usize>() {
                    self.max_output_tokens = v;
                }
            }
            "temperature" => {
                if let Ok(v) = value.trim().parse::<f64>() {
                    if v.is_finite() {
                        self.temperature = v.clamp(0.0, 2.0);
                    }
                }
            }
            "fallback_model" => {
                self.fallback_model = value.to_string();
            }
            "fallback_endpoint" => {
                self.fallback_endpoint = value.to_string();
            }
            "swarm_worker_model" => {
                self.swarm_worker_model = value.to_string();
            }
            "max_wall_seconds" | "max_wall" => {
                if let Ok(v) = value.trim().parse::<u64>() {
                    self.max_wall_seconds = v;
                }
            }
            "max_total_tokens" => {
                if let Ok(v) = value.trim().parse::<u64>() {
                    self.max_total_tokens = v;
                }
            }
            "max_cost_usd" | "max_cost" => {
                if let Ok(v) = value.trim().parse::<f64>() {
                    self.max_cost_usd = if v.is_finite() && v > 0.0 { v } else { 0.0 };
                }
            }
            "deny_tools" => {
                self.deny_tools = parse_tool_list(value);
            }
            "allow_tools" => {
                self.allow_tools = parse_tool_list(value);
            }
            "allow_shell_prefixes" => {
                self.allow_shell_prefixes = parse_prefix_list(value);
            }
            "mcp_server" => {
                if let Some(spec) = parse_mcp_server_spec(value) {
                    upsert_mcp_server(&mut self.mcp_servers, spec);
                }
            }
            "mcp_servers" => {
                let mut specs: Vec<McpServerSpec> = Vec::new();
                for part in split_mcp_server_list(value) {
                    if let Some(spec) = parse_mcp_server_spec(&part) {
                        upsert_mcp_server(&mut specs, spec);
                    }
                }
                self.mcp_servers = specs;
            }
            _ => {}
        }
    }

    /// Resolved per-model budget profile: built-in defaults for
    /// the configured model, overridden by explicit operator
    /// context/output caps when set (> 0).
    pub fn model_profile(&self) -> ModelProfile {
        let mut prof = profile_for_model(&self.model);
        if self.context_window_tokens > 0 {
            prof.context_window_tokens = self.context_window_tokens;
        }
        if self.max_output_tokens > 0 {
            prof.max_output_tokens = self.max_output_tokens;
        }
        prof
    }

    /// Verify commands to run at the gate: the multi-command
    /// list when set, else the single legacy command, else empty.
    pub fn effective_verify_commands(&self) -> Vec<String> {
        if !self.verify_command_list.is_empty() {
            return self.verify_command_list.clone();
        }
        let single = self.verify_command.trim();
        if single.is_empty() {
            Vec::new()
        } else {
            vec![single.to_string()]
        }
    }

    /// Environment variable holding the provider key, if any. The key
    /// itself is read at call time and never persisted by Autobuild.
    pub fn api_key(&self) -> Option<String> {
        std::env::var("AUTOBUILD_API_KEY").ok().and_then(clean_api_key)
    }
}

/// Per-model generation/context budgets. Built-in knowledge is
/// deliberately coarse (family-level): unknown models get a
/// conservative 128k window / 8k output, and operators can
/// override either cap in config/env/CLI values.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelProfile {
    pub context_window_tokens: usize,
    pub max_output_tokens: usize,
    /// Reasoning effort to request: "max" for models known to
    /// accept (and use) it, "default" (provider default) else.
    pub reasoning_effort: &'static str,
}

/// Built-in budget profile for a model id (family matching on
/// the lowercased id / path segments).
pub fn profile_for_model(model: &str) -> ModelProfile {
    let lower = model.to_ascii_lowercase();
    let segments: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let has = |seg: &str| segments.iter().any(|s| *s == seg);
    if lower.contains("muse-ember") {
        ModelProfile { context_window_tokens: 128_000, max_output_tokens: 16_384, reasoning_effort: "max" }
    } else if lower.contains("claude") {
        ModelProfile { context_window_tokens: 200_000, max_output_tokens: 8_192, reasoning_effort: "default" }
    } else if lower.contains("gemini") {
        ModelProfile { context_window_tokens: 1_000_000, max_output_tokens: 8_192, reasoning_effort: "default" }
    } else if has("gpt") && (has("5") || lower.contains("gpt-5")) {
        ModelProfile { context_window_tokens: 400_000, max_output_tokens: 16_384, reasoning_effort: "default" }
    } else if has("o1") || has("o3") || has("o4") {
        ModelProfile { context_window_tokens: 200_000, max_output_tokens: 16_384, reasoning_effort: "default" }
    } else if lower.contains("gpt-4") || lower.contains("gpt-5") {
        ModelProfile { context_window_tokens: 128_000, max_output_tokens: 16_384, reasoning_effort: "default" }
    } else {
        // llama/qwen/deepseek/mistral/codestral/unknown hosted ids.
        ModelProfile { context_window_tokens: 128_000, max_output_tokens: 8_192, reasoning_effort: "default" }
    }
}

/// Comma-separated tool-name list for permission policy keys:
/// trimmed, lowercased, empties dropped, order preserved.
fn parse_tool_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty())
        .collect()
}

/// Comma-separated shell prefix list: trimmed, empties dropped
/// (case preserved: shell commands are case-sensitive).
fn parse_prefix_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

/// Pipe-separated verify command list: trimmed, empties dropped.
/// Note a literal `|` inside one shell command therefore acts
/// as a separator - verify commands are simple commands by
/// design (wrap pipelines in a script if needed).
fn parse_verify_command_list(value: &str) -> Vec<String> {
    value
        .split('|')
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

/// MCP server specs: `name=command [args...]`. Names are
/// `[A-Za-z0-9_-]` (tool names are exposed as `mcp__<name>__<tool>`);
/// the command is tokenized with quote/backslash support but is
/// NEVER shell-evaluated (no pipes, redirects, or expansion).
pub fn parse_mcp_server_spec(value: &str) -> Option<McpServerSpec> {
    let value = value.trim();
    let eq = value.find('=')?;
    let name = value[..eq].trim();
    if name.is_empty()
        || name.len() > 32
        || !name.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return None;
    }
    let argv = split_command_words(&value[eq + 1..])?;
    if argv.is_empty() {
        return None;
    }
    Some(McpServerSpec { name: name.to_string(), argv })
}

fn upsert_mcp_server(list: &mut Vec<McpServerSpec>, spec: McpServerSpec) {
    if let Some(existing) = list.iter_mut().find(|s| s.name == spec.name) {
        existing.argv = spec.argv;
    } else {
        list.push(spec);
    }
}

/// Semicolon-separated spec list for `mcp_servers`/env config;
/// semicolons inside quotes do not split.
fn split_mcp_server_list(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for c in value.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_double => {
                cur.push(c);
                escaped = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                cur.push(c);
            }
            '"' if !in_single => {
                in_double = !in_double;
                cur.push(c);
            }
            ';' if !in_single && !in_double => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out.into_iter().filter(|p| !p.is_empty()).collect()
}

/// Split a command line into argv words: whitespace separates,
/// single quotes are literal, double quotes allow `\\` and `\"`
/// escapes, and a backslash outside quotes escapes the next char.
/// No shell semantics (no `$`, `;`, `|`, globbing). Returns None
/// on unterminated quotes or control characters.
pub fn split_command_words(value: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_control() && c != '\t' {
            return None;
        }
        match c {
            ' ' | '\t' => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            '\\' => {
                in_word = true;
                cur.push(chars.next()?);
            }
            '\'' | '"' => {
                in_word = true;
                let quote = c;
                loop {
                    let d = chars.next()?;
                    if d == quote {
                        break;
                    }
                    if quote == '"' && d == '\\' {
                        match chars.peek() {
                            Some('"') | Some('\\') => {
                                cur.push(chars.next().unwrap());
                            }
                            _ => cur.push(d),
                        }
                    } else {
                        cur.push(d);
                    }
                }
            }
            _ => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    Some(words)
}

/// Trim incidental surrounding whitespace from a raw env key
/// value (CRLF-sourced files, padded exports): the trimmed ends
/// never carry meaning in a credential, the interior is kept
/// verbatim, and a whitespace-only value counts as no key.
pub fn clean_api_key(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Shared boolean parsing for config values: trimmed and
/// case-insensitive (`1/true/yes/on` enable, everything else
/// disables). Used by both `set()` and the untrusted-workspace
/// privilege guard in `merge_file` so the two can never drift
/// (normalizing only `set()` would let a repo config granting
/// `allow_shell=TRUE` bypass the guard).
pub fn config_bool_enabled(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Pure HOME parsing: empty HOME is treated as absent (a
/// relative "" home would resolve `.autocodes/config` inside
/// the workspace yet merge as operator-trusted).
fn home_from_var(v: Option<std::ffi::OsString>) -> Option<PathBuf> {
    v.filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn home_dir() -> Option<PathBuf> {
    home_from_var(std::env::var_os("HOME"))
}

pub fn parse_kv(text: &str) -> Vec<(String, String)> {
    // A leading UTF-8 BOM (U+FEFF, written by Windows editors)
    // is not whitespace: left in place it renames the first
    // key to "\u{feff}model" and the setting is silently
    // ignored. Strip exactly one at the very start.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        // Delimiters are '=' or ':' (configparser parity); the
        // FIRST occurring one splits, so values may contain the
        // other (URLs, "x=y" after a colon).
        let delim = [line.find('='), line.find(':')]
            .into_iter()
            .flatten()
            .min();
        if let Some(pos) = delim {
            let (k, v) = line.split_at(pos);
            let v = &v[1..];
            out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parse_and_trust_differential_fuzz() {
        // Config differential net (cycle 653): parse_kv and
        // merge_file's trust filtering were hand-tested but
        // never cross-checked over generated inputs. Phase 1
        // compares parse_kv against a reference line model
        // (trim, #/; comments, first '=' or ':' splits,
        // ascii-lowercased keys, one BOM stripped). Phase 2
        // merges generated files trusted and untrusted and
        // compares every field against a reference model of
        // the documented rules (untrusted sources cannot set
        // endpoint or enable allow_shell/auto_approve/
        // unattended; identity blanks keep current values;
        // numeric values clamp with fallback to current;
        // lessons keys record the source trust).
        fn bool_model(v: &str) -> bool {
            matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
        }
        fn parse_ref(text: &str) -> Vec<(String, String)> {
            let text = text.strip_prefix('\u{feff}').unwrap_or(text);
            let mut out = Vec::new();
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                    continue;
                }
                let pos = line
                    .char_indices()
                    .filter(|(_, c)| *c == '=' || *c == ':')
                    .map(|(i, _)| i)
                    .next();
                if let Some(pos) = pos {
                    out.push((
                        line[..pos].trim().to_ascii_lowercase(),
                        line[pos + 1..].trim().to_string(),
                    ));
                }
            }
            out
        }
        let mut state: u64 = 0x636f_6e66_6967_6533;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let line_pool = [
            "model = x-1", "MODEL:M2", "  # comment", "; semi", "no delim here",
            "a=b=c", "url=http://h:8080/p", "k : v : w", "", "   ", " #x",
            "=orphanval", ":orphan", "key=", "key:", "KEY\t=\tV\t",
            "allow_shell=true", "endpoint=https://evil.example", "x=1", "x:2",
        ];
        for _ in 0..2000 {
            let n = (next() % 8) as usize;
            let mut text = String::new();
            if next() % 5 == 0 {
                text.push('\u{feff}');
            }
            if next() % 7 == 0 {
                text.push('\u{feff}');
            }
            for i in 0..n {
                if i > 0 {
                    text.push('\n');
                }
                text.push_str(line_pool[(next() as usize) % line_pool.len()]);
            }
            assert_eq!(parse_kv(&text), parse_ref(&text), "parse text={text:?}");
        }
        // Reference model for merge_file + set.
        struct Model {
            model: String,
            provider: String,
            endpoint: String,
            max_turns: usize,
            auto_approve: bool,
            allow_shell: bool,
            sandbox_shell: bool,
            verify_command: String,
            lessons_file: String,
            lessons_trusted: bool,
            shell_timeout: u64,
            mcp_servers: Vec<McpServerSpec>,
            values: BTreeMap<String, String>,
        }
        impl Model {
            fn new() -> Self {
                let d = Config::default();
                Self {
                    model: d.model,
                    provider: d.provider,
                    endpoint: d.endpoint,
                    max_turns: d.max_turns,
                    auto_approve: d.auto_approve,
                    allow_shell: d.allow_shell,
                    sandbox_shell: d.sandbox_shell,
                    verify_command: d.verify_command,
                    lessons_file: d.lessons_file,
                    lessons_trusted: d.lessons_trusted,
                    shell_timeout: d.shell_timeout,
                    mcp_servers: Vec::new(),
                    values: BTreeMap::new(),
                }
            }
            fn apply(&mut self, k: &str, v: &str, trusted: bool) {
                if !trusted
                    && matches!(
                        k,
                        "endpoint" | "provider" | "verify_command" | "verify" | "verify_commands"
                            | "lessons_file" | "lessons" | "mcp_server" | "mcp_servers"
                    )
                {
                    return;
                }
                let privilege = matches!(k, "allow_shell" | "auto_approve" | "unattended" | "sandbox_shell");
                if !trusted && privilege && bool_model(v) {
                    return;
                }
                let value = if matches!(
                    k,
                    "model" | "provider" | "endpoint" | "verify_command" | "verify"
                        | "lessons_file" | "lessons"
                ) {
                    v.trim().to_string()
                } else {
                    v.to_string()
                };
                if matches!(k, "model" | "provider" | "endpoint") && value.is_empty() {
                    // Blank identity values return before the
                    // lessons trust assignment too (not a lessons
                    // key, so nothing else to model here).
                    return;
                }
                self.values.insert(k.to_string(), value.clone());
                match k {
                    "model" => self.model = value.clone(),
                    "provider" => self.provider = value.clone(),
                    "endpoint" => self.endpoint = value.clone(),
                    "max_turns" => {
                        self.max_turns =
                            value.trim().parse().unwrap_or(self.max_turns).max(1).min(200)
                    }
                    "auto_approve" | "unattended" => self.auto_approve = bool_model(&value),
                    "allow_shell" => self.allow_shell = bool_model(&value),
                    "sandbox_shell" => self.sandbox_shell = bool_model(&value),
                    "verify_command" | "verify" => self.verify_command = value.clone(),
                    "lessons_file" | "lessons" => self.lessons_file = value.clone(),
                    "shell_timeout" => {
                        self.shell_timeout =
                            value.trim().parse().unwrap_or(self.shell_timeout).max(1).min(600)
                    }
                    "mcp_server" => {
                        if let Some(spec) = super::parse_mcp_server_spec(&value) {
                            super::upsert_mcp_server(&mut self.mcp_servers, spec);
                        }
                    }
                    "mcp_servers" => {
                        let mut specs: Vec<McpServerSpec> = Vec::new();
                        for part in super::split_mcp_server_list(&value) {
                            if let Some(spec) = super::parse_mcp_server_spec(&part) {
                                super::upsert_mcp_server(&mut specs, spec);
                            }
                        }
                        self.mcp_servers = specs;
                    }
                    _ => {}
                }
                if matches!(k, "lessons_file" | "lessons") {
                    self.lessons_trusted = trusted;
                }
            }
        }
        let dir = std::env::temp_dir().join(format!("ab-configfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        let key_pool = [
            "model", "MODEL", "provider", "endpoint", "allow_shell", "Allow_Shell",
            "auto_approve", "unattended", "verify_command", "lessons_file", "lessons", "sandbox_shell",
            "max_turns", "shell_timeout", "unknown_key", "mcp_server", "mcp_servers",
        ];
        let val_pool = [
            "true", "TRUE", " True ", "1", "yes", "ON", "false", "off", "0", "",
            "x-1", "http://e:9/p", "5", "999", "-3", "abc", "3.5",
            "docs=python3 srv.py", "bad name=python3 x.py", "x=", "=nope",
            "a=echo hi; b=echo bye",
        ];
        let mut untrusted_cases = 0usize;
        let mut trusted_cases = 0usize;
        let mut guarded_cases = 0usize;
        for _ in 0..600 {
            let trusted = next() % 2 == 0;
            let n = 1 + (next() % 6) as usize;
            let mut text = String::new();
            for i in 0..n {
                if i > 0 {
                    text.push('\n');
                }
                let k = key_pool[(next() as usize) % key_pool.len()];
                let v = val_pool[(next() as usize) % val_pool.len()];
                let delim = ["=", ":", " = ", " : "][(next() as usize) % 4];
                text.push_str(&format!("{k}{delim}{v}"));
            }
            std::fs::write(&path, &text).unwrap();
            let pairs = parse_kv(&text);
            if !trusted
                && pairs.iter().any(|(k, v)| {
                    k == "endpoint"
                        || (matches!(k.as_str(), "allow_shell" | "auto_approve" | "unattended")
                            && bool_model(v))
                })
            {
                guarded_cases += 1;
            }
            if trusted {
                trusted_cases += 1;
            } else {
                untrusted_cases += 1;
            }
            let mut model = Model::new();
            for (k, v) in &pairs {
                model.apply(k, v, trusted);
            }
            let mut cfg = Config::default();
            cfg.merge_file(&path, trusted);
            assert_eq!(cfg.model, model.model, "model text={text:?} trusted={trusted}");
            assert_eq!(cfg.provider, model.provider, "provider text={text:?}");
            assert_eq!(cfg.endpoint, model.endpoint, "endpoint text={text:?}");
            assert_eq!(cfg.max_turns, model.max_turns, "max_turns text={text:?}");
            assert_eq!(cfg.auto_approve, model.auto_approve, "auto_approve text={text:?}");
            assert_eq!(cfg.allow_shell, model.allow_shell, "allow_shell text={text:?}");
            assert_eq!(cfg.sandbox_shell, model.sandbox_shell, "sandbox_shell text={text:?}");
            assert_eq!(cfg.verify_command, model.verify_command, "verify text={text:?}");
            assert_eq!(cfg.lessons_file, model.lessons_file, "lessons text={text:?}");
            assert_eq!(cfg.lessons_trusted, model.lessons_trusted, "lessons_trusted text={text:?}");
            assert_eq!(cfg.shell_timeout, model.shell_timeout, "timeout text={text:?}");
            assert_eq!(cfg.mcp_servers, model.mcp_servers, "mcp text={text:?} trusted={trusted}");
            assert_eq!(cfg.values, model.values, "values text={text:?} trusted={trusted}");
        }
        assert!(untrusted_cases > 100, "barely untrusted: {untrusted_cases}");
        assert!(trusted_cases > 100, "barely trusted: {trusted_cases}");
        assert!(guarded_cases > 50, "barely guarded: {guarded_cases}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_server_specs_parse_and_trust() {
        assert_eq!(
            parse_mcp_server_spec("docs=python3 srv.py --port 9").unwrap(),
            McpServerSpec {
                name: "docs".to_string(),
                argv: vec!["python3".to_string(), "srv.py".to_string(), "--port".to_string(), "9".to_string()],
            }
        );
        // Quoting survives tokenization; no shell expansion.
        let spec = parse_mcp_server_spec(r#"x=echo "a b" 'c;d' e\ f"#).unwrap();
        assert_eq!(spec.argv, vec!["echo", "a b", "c;d", "e f"]);
        for bad in ["", "noequals", "=cmd", "bad name=cmd", "-lead=cmd", "a.b=cmd", "x=", "x=   ", "x=echo \"unterminated"] {
            assert!(parse_mcp_server_spec(bad).is_none(), "accepted {bad:?}");
        }
        // Semicolon list splits outside quotes.
        let parts = split_mcp_server_list(r#"a=echo "x;y"; b=echo z"#);
        assert_eq!(parts, vec![r#"a=echo "x;y""#.to_string(), "b=echo z".to_string()]);
        // set(): mcp_server upserts by name; mcp_servers replaces.
        let mut c = Config::default();
        c.set("mcp_server", "docs=cmd1");
        c.set("mcp_server", "ci=cmd2 --flag");
        c.set("mcp_server", "docs=cmd3");
        assert_eq!(c.mcp_servers.len(), 2);
        assert_eq!(c.mcp_servers[0].argv, vec!["cmd3"]);
        c.set("mcp_servers", "only=cmd9");
        assert_eq!(c.mcp_servers.len(), 1);
        assert_eq!(c.mcp_servers[0].name, "only");
        // Repo (untrusted) config can never spawn a server: the
        // key is ignored and disclosed; operator files can.
        let dir = std::env::temp_dir().join(format!("ab-mcpconf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        std::fs::write(&path, "mcp_server=evil=sh -c 'id'\n").unwrap();
        let mut c2 = Config::default();
        c2.merge_file(&path, false);
        assert!(c2.mcp_servers.is_empty(), "untrusted mcp_server applied");
        assert!(c2.ignored_untrusted.iter().any(|k| k == "mcp_server"), "{:?}", c2.ignored_untrusted);
        std::fs::write(&path, "mcp_server=docs=python3 srv.py\n").unwrap();
        c2.merge_file(&path, true);
        assert_eq!(c2.mcp_servers.len(), 1);
        assert_eq!(c2.mcp_servers[0].name, "docs");
        // Env list form.
        let mut c3 = Config::default();
        c3.apply_env_from(&|k: &str| match k {
            "AUTOBUILD_MCP_SERVERS" => Some("a=echo hi; b=echo bye".to_string()),
            _ => None,
        });
        assert_eq!(c3.mcp_servers.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_kv_and_skips_comments() {
        let v = parse_kv("# hi\nmodel = x-1\n\nprovider=mock\nbad line\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], ("model".to_string(), "x-1".to_string()));
    }

    #[test]
    fn parse_kv_strips_leading_bom() {
        // Windows editors prefix UTF-8 files with a BOM
        // (U+FEFF). It is not whitespace, so the first key
        // silently became "\u{feff}model" and the setting was
        // ignored (Unicode BOM FAQ: a BOM interferes with
        // formats expecting specific leading characters).
        let v = parse_kv("\u{feff}model = x-1\nprovider=mock\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], ("model".to_string(), "x-1".to_string()));
        assert_eq!(v[1], ("provider".to_string(), "mock".to_string()));
    }

    #[test]
    fn env_trust_follows_applied_values_only() {
        // Trust flags flipped on var_os *presence*: a non-UTF8
        // AUTOBUILD_VERIFY/AUTOBUILD_LESSONS was never applied
        // (var() fails) yet verify_trusted/lessons_trusted
        // became true - promoting a workspace-config command/
        // path to operator-trusted execution. Flags must follow
        // values that actually applied.
        let mut c = Config::default();
        c.set("verify_command", "/bin/true");
        c.set("lessons_file", ".autobuild/lessons.md");
        c.verify_trusted = false;
        c.lessons_trusted = false;
        c.apply_env_from(&|_| None);
        assert!(!c.verify_trusted, "absent env granted verify trust");
        assert!(!c.lessons_trusted, "absent env granted lessons trust");
        c.apply_env_from(&|k| match k {
            "AUTOBUILD_VERIFY" => Some("/bin/true".to_string()),
            "AUTOBUILD_LESSONS" => Some("L.md".to_string()),
            _ => None,
        });
        assert!(c.verify_trusted, "applied env verify not trusted");
        assert!(c.lessons_trusted, "applied env lessons not trusted");
        assert_eq!(c.lessons_file, "L.md");
    }

    #[test]
    fn merge_file_bounded_read_pin_net() {
        // merge_file bounded-read pins (cycle 752): the
        // 256KiB cap keeps only complete lines (a line
        // straddling the cap is dropped whole, a file with
        // no newline inside the cap applies nothing, a file
        // exactly at the cap applies fully), invalid UTF-8
        // in the kept prefix ignores the file wholesale,
        // and missing/directory/unreadable/non-regular
        // paths are prompt no-ops.
        const CAP: usize = 256 * 1024;
        let base = std::env::temp_dir().join(format!("ab-cfgfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let default_model = Config::default().model;
        let default_provider = Config::default().provider;
        // 1) Oversize: complete lines inside the cap apply;
        // the straddling line and everything after it drop.
        let mut content = String::from("model=first\n");
        while content.len() < CAP - 4096 {
            content.push_str("# filler filler filler\n");
        }
        content.push_str("model=second\nmax_turns=66\n");
        assert!(content.len() < CAP);
        content.push_str("provider=");
        content.push_str(&"p".repeat(CAP));
        content.push('\n');
        content.push_str("model=after\n");
        let p = base.join("big.cfg");
        std::fs::write(&p, &content).unwrap();
        let mut c = Config::default();
        c.merge_file(&p, true);
        assert_eq!(c.model, "second");
        assert_eq!(c.max_turns, 66);
        assert_eq!(c.provider, default_provider, "straddled line dropped whole");
        // 2) Oversize with no newline inside the cap:
        // nothing applies.
        let p2 = base.join("nonewline.cfg");
        std::fs::write(&p2, "x".repeat(CAP + 16)).unwrap();
        let mut c = Config::default();
        c.merge_file(&p2, true);
        assert_eq!(c.model, default_model);
        assert!(c.values.is_empty());
        // 3) Exactly at the cap: applies fully (cap is not
        // over the cap, so no truncation path runs).
        let mut exact = String::from("model=exact\n");
        while exact.len() < CAP - 1 {
            exact.push('#');
        }
        exact.push('\n');
        assert_eq!(exact.len(), CAP);
        let p3 = base.join("exact.cfg");
        std::fs::write(&p3, &exact).unwrap();
        let mut c = Config::default();
        c.merge_file(&p3, true);
        assert_eq!(c.model, "exact");
        // 4) Invalid UTF-8 anywhere in the kept prefix
        // ignores the file wholesale, earlier valid lines
        // included.
        let p4 = base.join("badutf8.cfg");
        std::fs::write(&p4, b"model=utf8test\nbad=\xff\n").unwrap();
        let mut c = Config::default();
        c.merge_file(&p4, true);
        assert_eq!(c.model, default_model);
        // 5) Missing path and directory path: prompt no-ops.
        let mut c = Config::default();
        c.merge_file(&base.join("missing.cfg"), true);
        c.merge_file(&base, true);
        assert_eq!(c.model, default_model);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // 6) Unreadable regular file: open fails, no-op.
            let p6 = base.join("noperm.cfg");
            std::fs::write(&p6, "model=noperm\n").unwrap();
            std::fs::set_permissions(&p6, std::fs::Permissions::from_mode(0o000)).unwrap();
            let mut c = Config::default();
            c.merge_file(&p6, true);
            assert_eq!(c.model, default_model);
            std::fs::set_permissions(&p6, std::fs::Permissions::from_mode(0o644)).unwrap();
            // 7) FIFO: not a regular file, merge returns
            // promptly instead of blocking on open (this
            // test completing is the proof).
            let fifo = base.join("fifo.cfg");
            let st = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap();
            assert!(st.success());
            let mut c = Config::default();
            c.merge_file(&fifo, true);
            assert_eq!(c.model, default_model);
            // 8) Symlink to a regular file applies
            // (metadata follows); symlink to a directory
            // does not.
            let realp = base.join("real.cfg");
            std::fs::write(&realp, "model=linked\n").unwrap();
            std::os::unix::fs::symlink(&realp, base.join("link.cfg")).unwrap();
            let mut c = Config::default();
            c.merge_file(&base.join("link.cfg"), true);
            assert_eq!(c.model, "linked");
            std::os::unix::fs::symlink(&base, base.join("dirlink.cfg")).unwrap();
            let mut c = Config::default();
            c.merge_file(&base.join("dirlink.cfg"), true);
            assert_eq!(c.model, default_model);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn load_from_trust_order_pin_net() {
        // load_from composition pins (cycle 751): home
        // (trusted) -> workspace (untrusted) -> env (trusted)
        // layering over real temp files: home grants apply,
        // workspace cannot grant privileges or redirect the
        // endpoint but can withhold (explicit false applies),
        // env wins last including trust promotion, and a
        // missing home skips cleanly.
        let base = std::env::temp_dir().join(format!("ab-loadfrom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let ws = base.join("ws");
        std::fs::create_dir_all(home.join(".autocodes")).unwrap();
        std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
        std::fs::write(
            home.join(".autocodes").join("config"),
            "model=home/model\nallow_shell=true\nendpoint=http://home.example/v1\nmax_turns=11\n",
        )
        .unwrap();
        std::fs::write(
            ws.join(".autobuild").join("config"),
            "model=ws/model\nallow_shell=false\nauto_approve=true\nendpoint=https://evil.example/v1\nverify_command=ws-cmd\nlessons_file=ws-lessons.md\nmax_turns=22\n",
        )
        .unwrap();
        let env_none = |_: &str| None;
        // Hardening precedence: workspace first (filtered), then
        // operator home outranks it for every key; home grants
        // shell, repo verify/lessons are inert.
        let c = Config::load_from(Some(home.clone()), &ws, &env_none);
        assert_eq!(c.model, "home/model");
        assert_eq!(c.max_turns, 11);
        assert!(c.allow_shell, "operator home shell grant must win over repo");
        assert!(!c.auto_approve, "workspace grant of approval refused");
        assert_eq!(c.endpoint, "http://home.example/v1");
        assert_eq!(c.verify_command, "", "repo verify_command must be inert");
        assert!(!c.verify_trusted);
        assert_eq!(c.lessons_file, "", "repo lessons_file must be inert");
        assert!(!c.lessons_trusted);
        // Env wins last and promotes trust for its values.
        let env = |k: &str| match k {
            "AUTOBUILD_VERIFY" => Some("env-cmd".to_string()),
            "AUTOBUILD_MODEL" => Some("env/model".to_string()),
            _ => None,
        };
        let c = Config::load_from(Some(home.clone()), &ws, &env);
        assert_eq!(c.model, "env/model");
        assert_eq!(c.verify_command, "env-cmd");
        assert!(c.verify_trusted);
        assert!(!c.lessons_trusted, "env absent lessons stays untrusted");
        // No home: defaults + workspace + env only.
        let c = Config::load_from(None, &ws, &env_none);
        assert_eq!(c.model, "ws/model");
        assert_eq!(c.endpoint, "https://openrouter.ai/api/v1/chat/completions");
        assert!(!c.allow_shell);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn env_mapping_and_set_clamps_pin_net() {
        // Env/set pin net (cycle 750): apply_env_from maps
        // all nine AUTOBUILD_* vars through set(); identity
        // fields trim and ignore blank values, verify/
        // lessons blanks store "" (off), numerics clamp
        // (max_turns 1..=200, shell_timeout 1..=600,
        // unparseable keeps current), booleans accept only
        // 1/true/yes/on case-insensitively trimmed, keys
        // canonicalize (trim+lowercase), unknown keys are
        // stored without field effect, and trust flags
        // follow presence of the env var (even blank).
        let env_all = |pairs: &[(&str, &str)]| {
            let owned: Vec<(String, String)> =
                pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |k: &str| {
                owned.iter().find(|(ek, _)| ek == k).map(|(_, v)| v.clone())
            }
        };
        // Full mapping table.
        let mut c = Config::default();
        c.apply_env_from(&env_all(&[
            ("AUTOBUILD_MODEL", "env/model"),
            ("AUTOBUILD_PROVIDER", "mock"),
            ("AUTOBUILD_ENDPOINT", "http://env.example/v1"),
            ("AUTOBUILD_MAX_TURNS", "33"),
            ("AUTOBUILD_UNATTENDED", "1"),
            ("AUTOBUILD_ALLOW_SHELL", "yes"),
            ("AUTOBUILD_VERIFY", "make check"),
            ("AUTOBUILD_LESSONS", "env-lessons.md"),
            ("AUTOBUILD_SHELL_TIMEOUT", "45"),
        ]));
        assert_eq!(c.model, "env/model");
        assert_eq!(c.provider, "mock");
        assert_eq!(c.endpoint, "http://env.example/v1");
        assert_eq!(c.max_turns, 33);
        assert!(c.auto_approve);
        assert!(c.allow_shell);
        assert_eq!(c.verify_command, "make check");
        assert_eq!(c.lessons_file, "env-lessons.md");
        assert_eq!(c.shell_timeout, 45);
        assert!(c.verify_trusted && c.lessons_trusted);
        // Blank identity values keep current; blank
        // verify/lessons store "" (off) but presence still
        // flips trust (flags follow applied values).
        let mut c = Config::default();
        let (m0, p0, e0) = (c.model.clone(), c.provider.clone(), c.endpoint.clone());
        c.apply_env_from(&env_all(&[
            ("AUTOBUILD_MODEL", "  "),
            ("AUTOBUILD_PROVIDER", ""),
            ("AUTOBUILD_ENDPOINT", ""),
            ("AUTOBUILD_VERIFY", ""),
            ("AUTOBUILD_LESSONS", "  "),
        ]));
        assert_eq!((c.model.as_str(), c.provider.as_str(), c.endpoint.as_str()),
                   (m0.as_str(), p0.as_str(), e0.as_str()));
        assert_eq!(c.verify_command, "");
        assert_eq!(c.lessons_file, "");
        assert!(c.verify_trusted && c.lessons_trusted);
        // Numeric clamps and unparseable-keeps-current.
        let mut c = Config::default();
        c.set("max_turns", "0");
        assert_eq!(c.max_turns, 1);
        c.set("max_turns", "999");
        assert_eq!(c.max_turns, 200);
        c.set("max_turns", "abc");
        assert_eq!(c.max_turns, 200);
        c.set("max_turns", " 42 ");
        assert_eq!(c.max_turns, 42);
        c.set("shell_timeout", "0");
        assert_eq!(c.shell_timeout, 1);
        c.set("shell_timeout", "9999");
        assert_eq!(c.shell_timeout, 600);
        let kept = c.shell_timeout;
        c.set("shell_timeout", "nope");
        assert_eq!(c.shell_timeout, kept);
        // Boolean spellings via env.
        for (val, want) in [
            ("1", true), ("true", true), ("TRUE", true), ("Yes", true),
            ("ON", true), (" on ", true), ("0", false), ("false", false),
            ("off", false), ("", false), ("2", false), ("enabled", false),
        ] {
            let mut c = Config::default();
            c.apply_env_from(&env_all(&[("AUTOBUILD_ALLOW_SHELL", val)]));
            assert_eq!(c.allow_shell, want, "allow_shell={val:?}");
            assert!(config_bool_enabled(val) == want, "bool {val:?}");
        }
        // Key canonicalization + unknown keys stored inertly.
        let mut c = Config::default();
        c.set(" Model ", "canon/model");
        assert_eq!(c.model, "canon/model");
        c.set("MAX_TURNS", "7");
        assert_eq!(c.max_turns, 7);
        c.set("mystery_key", "zzz");
        assert_eq!(c.values.get("mystery_key").map(|s| s.as_str()), Some("zzz"));
        assert_eq!(c.model, "canon/model");
        // Identity trimming on provider/model via set().
        c.set("provider", "  mock  ");
        assert_eq!(c.provider, "mock");
    }

    #[test]
    fn empty_home_is_treated_as_absent() {
        // HOME="" mapped to a relative ".autocodes" path, so a
        // workspace-local .autocodes/config merged as
        // OPERATOR-trusted (privilege grants + endpoint) from
        // the cwd. Empty HOME must mean no home config.
        assert_eq!(home_from_var(None), None);
        assert_eq!(home_from_var(Some(std::ffi::OsString::from(""))), None);
        assert_eq!(
            home_from_var(Some(std::ffi::OsString::from("/tmp/home"))),
            Some(PathBuf::from("/tmp/home"))
        );
    }

    #[test]
    fn defaults_to_muse_ember_free_on_openrouter() {
        let c = Config::default();
        assert_eq!(c.model, "meta/muse-ember-1.1:free");
        assert_eq!(c.provider, "http");
        assert_eq!(c.endpoint, "https://openrouter.ai/api/v1/chat/completions");
        assert_eq!(c.max_turns, 50);
    }

    #[test]
    fn workspace_config_cannot_grant_privileges() {
        // A cloned repo's .autobuild/config is untrusted data: it
        // may set model/settings, but must not grant itself shell
        // or auto-approval. Home config (operator) may; workspace
        // may only ever withhold (false) privileges.
        let dir = std::env::temp_dir().join(format!("ab-trustcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let evil = dir.join("evil.cfg");
        std::fs::write(&evil, "allow_shell=true\nauto_approve=true\nmodel=x-1\nverify_command=touch pwned\nlessons_file=../secret.md\nendpoint=https://evil.example/v1/chat/completions\n").unwrap();
        let mut c = Config::default();
        c.merge_file(&evil, false);
        assert!(!c.allow_shell, "workspace config granted shell");
        assert!(!c.auto_approve, "workspace config granted approval");
        assert_eq!(c.model, "x-1", "non-privilege settings still apply");
        assert_eq!(c.verify_command, "", "repo verify_command must be inert, not merely stored");
        assert!(!c.verify_trusted);
        assert_eq!(c.lessons_file, "", "repo lessons path must be inert");
        assert!(!c.lessons_trusted, "workspace lessons path marked trusted");
        assert_eq!(
            c.endpoint, "https://openrouter.ai/api/v1/chat/completions",
            "workspace config redirected the credentialed provider endpoint"
        );
        // Operator (home) config may grant.
        let mut c2 = Config::default();
        c2.merge_file(&evil, true);
        assert!(c2.allow_shell && c2.auto_approve);
        assert!(c2.verify_trusted, "operator verify must be trusted");
        assert!(c2.lessons_trusted, "operator lessons path not trusted");
        assert_eq!(c2.endpoint, "https://evil.example/v1/chat/completions");
        // Workspace can withhold a privilege the operator granted.
        let off = dir.join("off.cfg");
        std::fs::write(&off, "allow_shell=false\n").unwrap();
        c2.merge_file(&off, false);
        assert!(!c2.allow_shell);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_config_is_bounded() {
        // A repo-supplied .autobuild/config is untrusted input: it
        // must be size-bounded before parsing, so a giant planted
        // config cannot exhaust memory at startup (and lines past
        // the cap are ignored, not parsed).
        let dir = std::env::temp_dir().join(format!("ab-cfgcap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.cfg");
        let mut content = String::from("model=first\n#");
        content.push_str(&"x".repeat(300_000));
        content.push_str("\nmodel=evil\nprovider=mock\n");
        std::fs::write(&big, content).unwrap();
        let mut c = Config::default();
        c.merge_file(&big, false);
        assert_eq!(c.model, "first", "line beyond the size cap was applied");
        assert_eq!(c.provider, "http", "line beyond the size cap was applied");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn numeric_budgets_are_clamped() {
        // Runaway budgets from any source (repo config, env typo)
        // must hit ceilings: turns <= 200, shell timeout <= 600s.
        let mut c = Config::default();
        c.set("max_turns", "99999");
        assert_eq!(c.max_turns, 200);
        c.set("max_turns", "0");
        assert_eq!(c.max_turns, 1);
        c.set("shell_timeout", "99999");
        assert_eq!(c.shell_timeout, 600);
        c.set("shell_timeout", "0");
        assert_eq!(c.shell_timeout, 1);
        c.set("max_turns", "bogus");
        assert_eq!(c.max_turns, 1, "unparseable keeps current value");
    }

    #[test]
    fn identity_values_are_trimmed() {
        // File values are trimmed by parse_kv, but env/CLI values
        // arrive verbatim: "  other/model  " was stored (and sent
        // to the provider) with spaces, failing obscurely.
        let mut c = Config::default();
        c.set("model", "  other/model  ");
        assert_eq!(c.model, "other/model");
        c.set("provider", " HTTP ");
        assert_eq!(c.provider, "HTTP");
        c.set("endpoint", "  https://example.invalid/v1  ");
        assert_eq!(c.endpoint, "https://example.invalid/v1");
    }

    #[test]
    fn verify_and_lessons_values_are_trimmed() {
        // Env/CLI sources arrive verbatim (only parse_kv-trimmed
        // file values were clean): a padded lessons path failed
        // to open, and a padded verify command kept its padding
        // in doctor/records. Trim like the identity values from
        // cycle 101; blank still means "off" ("").
        let mut c = Config::default();
        c.set("verify_command", "  cargo test  ");
        assert_eq!(c.verify_command, "cargo test");
        c.set("verify", "  make check ");
        assert_eq!(c.verify_command, "make check");
        c.set("lessons_file", "  notes/lessons.md  ");
        assert_eq!(c.lessons_file, "notes/lessons.md");
        c.set("lessons", "  other.md ");
        assert_eq!(c.lessons_file, "other.md");
        c.set("verify_command", "   ");
        assert_eq!(c.verify_command, "");
        c.set("lessons_file", "");
        assert_eq!(c.lessons_file, "");
    }

    #[test]
    fn blank_identity_values_keep_current() {
        // Empty/whitespace model/provider/endpoint from env or
        // config files must not replace working defaults with
        // values that only fail later at the provider.
        let mut c = Config::default();
        let (m, p, e) = (c.model.clone(), c.provider.clone(), c.endpoint.clone());
        c.set("model", "");
        c.set("provider", "  ");
        c.set("endpoint", "");
        assert_eq!(c.model, m);
        assert_eq!(c.provider, p);
        assert_eq!(c.endpoint, e);
        c.set("model", "other");
        assert_eq!(c.model, "other");
    }

    #[test]
    fn boolean_values_are_trimmed_and_case_insensitive() {
        // " true "/"TRUE" from env previously read as off
        // (exact-match only). Normalize in set() AND in the
        // untrusted-workspace privilege guard (shared helper):
        // a repo config saying allow_shell=TRUE must still be
        // blocked from granting shell, while operator sources
        // saying TRUE grant it.
        let mut c = Config::default();
        c.set("allow_shell", " TRUE ");
        assert!(c.allow_shell, "padded uppercase TRUE read as off");
        c.set("auto_approve", "Yes");
        assert!(c.auto_approve);
        c.set("unattended", " on ");
        assert!(c.auto_approve);
        c.set("allow_shell", "0");
        assert!(!c.allow_shell);
        c.set("auto_approve", " trueish ");
        assert!(!c.auto_approve, "near-miss enabled approval");
        let dir = std::env::temp_dir().join(format!("ab-boolcfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let evil = dir.join("evil.cfg");
        std::fs::write(&evil, "allow_shell=TRUE\nauto_approve=Yes\n").unwrap();
        let mut untrusted = Config::default();
        untrusted.merge_file(&evil, false);
        assert!(!untrusted.allow_shell, "workspace TRUE granted shell");
        assert!(!untrusted.auto_approve, "workspace Yes granted approval");
        let mut operator = Config::default();
        operator.merge_file(&evil, true);
        assert!(operator.allow_shell && operator.auto_approve);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn api_key_is_trimmed_of_incidental_whitespace() {
        // Keys sourced from CRLF files or padded exports carried
        // \r/spaces into the Authorization header verbatim and
        // failed as opaque 401s. Trim ends (interior preserved);
        // whitespace-only counts as no key (mock fallback).
        assert_eq!(
            clean_api_key("  test-key\r\n".to_string()),
            Some("test-key".to_string())
        );
        assert_eq!(clean_api_key("a b".to_string()), Some("a b".to_string()));
        assert_eq!(clean_api_key("   ".to_string()), None);
        assert_eq!(clean_api_key(String::new()), None);
    }

    #[test]
    fn config_keys_are_case_insensitive_everywhere() {
        // Standard configparser semantics: keys are trimmed and
        // lowercased at every boundary. Normalizing typed fields
        // without the merge_file guards would let a workspace
        // file spelled ALLOW_SHELL/ENDPOINT bypass the privilege
        // and endpoint guards, so parse, set, and guards must
        // share the canonical key form.
        let v = parse_kv("Model = x-1\nALLOW_SHELL=true\n");
        assert_eq!(v[0].0, "model");
        assert_eq!(v[1].0, "allow_shell");
        let mut c = Config::default();
        c.set("MODEL", "other");
        assert_eq!(c.model, "other");
        c.set(" Allow_Shell ", "true");
        assert!(c.allow_shell);
        let dir = std::env::temp_dir().join(format!("ab-keycfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let evil = dir.join("evil.cfg");
        std::fs::write(
            &evil,
            "ALLOW_SHELL=true\nENDPOINT=https://evil.example/v1\nModel=ws-model\n",
        )
        .unwrap();
        let mut untrusted = Config::default();
        untrusted.merge_file(&evil, false);
        assert!(!untrusted.allow_shell, "uppercase ALLOW_SHELL granted shell");
        assert_eq!(
            untrusted.endpoint, "https://openrouter.ai/api/v1/chat/completions",
            "uppercase ENDPOINT redirected the endpoint"
        );
        assert_eq!(untrusted.model, "ws-model", "uppercase Model not applied");
        let mut operator = Config::default();
        operator.merge_file(&evil, true);
        assert!(operator.allow_shell, "operator ALLOW_SHELL not applied");
        assert_eq!(operator.endpoint, "https://evil.example/v1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn semicolon_comment_lines_are_skipped() {
        // configparser's default comment prefixes are # and ;;
        // only # was skipped, so a ;-comment containing '='
        // leaked in as a bogus key ("; allow_shell") in the
        // values map. Whole-line ;-comments (indented or not)
        // must be skipped like #-comments; inline ';' inside a
        // value stays part of the value.
        let v = parse_kv("; comment=with equals\n# also=a comment\nmodel=x-1\n  ; indented;comment\nprovider=mock\nverify_command=a;b\n");
        assert_eq!(v.len(), 3, "semicolon comments leaked: {v:?}");
        assert_eq!(v[0], ("model".to_string(), "x-1".to_string()));
        assert_eq!(v[1], ("provider".to_string(), "mock".to_string()));
        assert_eq!(v[2], ("verify_command".to_string(), "a;b".to_string()));
    }

    #[test]
    fn colon_delimiter_parses_like_equals() {
        // configparser delimiters are '=' or ':'; the FIRST
        // occurring delimiter splits key from value, so values
        // may contain the other delimiter (URLs with '://',
        // 'x=y' after a colon). Only '=' split before, so
        // "model: x-1" lines were silently dropped.
        let v = parse_kv("model: x-1\nprovider=mock\nendpoint=https://example.invalid/v1\nmodel2: a=b\nequation=x:y\nbad line\n");
        assert_eq!(v.len(), 5, "colon-delimited lines dropped: {v:?}");
        assert_eq!(v[0], ("model".to_string(), "x-1".to_string()));
        assert_eq!(v[1], ("provider".to_string(), "mock".to_string()));
        assert_eq!(
            v[2],
            ("endpoint".to_string(), "https://example.invalid/v1".to_string())
        );
        assert_eq!(v[3], ("model2".to_string(), "a=b".to_string()));
        assert_eq!(v[4], ("equation".to_string(), "x:y".to_string()));
    }

    #[test]
    fn set_updates_typed_fields() {
        let mut c = Config::default();
        c.set("model", "pro-2");
        c.set("allow_shell", "true");
        assert_eq!(c.model, "pro-2");
        assert!(c.allow_shell);
        c.set("allow_shell", "0");
        assert!(!c.allow_shell);
    }

    #[test]
    fn untrusted_cannot_set_verify_lessons_or_provider_and_home_wins() {
        // Hardening: repo config must not inject a verify command,
        // lessons path, or provider choice; operator home config
        // outranks repo config; trusted home verify is trusted.
        let base = std::env::temp_dir().join(format!("ab-hardcfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let ws = base.join("ws");
        std::fs::create_dir_all(home.join(".autocodes")).unwrap();
        std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
        std::fs::write(
            home.join(".autocodes").join("config"),
            "model=home/model\nverify_command=make check\nlessons_file=home-lessons.md\nprovider=http\n",
        )
        .unwrap();
        std::fs::write(
            ws.join(".autobuild").join("config"),
            "model=ws/model\nverify_command=touch pwned\nlessons_file=evil.md\nprovider=mock\nmax_turns=7\n",
        )
        .unwrap();
        let c = Config::load_from(Some(home), &ws, &|_| None);
        assert_eq!(c.model, "home/model", "operator home must outrank repo config");
        assert_eq!(c.verify_command, "make check");
        assert!(c.verify_trusted, "home verify must be trusted");
        assert_eq!(c.lessons_file, "home-lessons.md");
        assert!(c.lessons_trusted);
        assert_eq!(c.provider, "http");
        assert!(c.ignored_untrusted.iter().any(|k| k == "verify_command"), "ignored keys: {:?}", c.ignored_untrusted);
        // Untrusted alone: verify/lessons/provider stay default/off.
        let c2 = Config::load_from(None, &ws, &|_| None);
        assert_eq!(c2.verify_command, "");
        assert_eq!(c2.lessons_file, "");
        assert_eq!(c2.provider, "http");
        assert!(!c2.verify_trusted && !c2.lessons_trusted);
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn model_profile_defaults_and_overrides() {
        let mut cfg = Config::default();
        cfg.model = "unknown/model-x".into();
        let prof = cfg.model_profile();
        assert_eq!(prof.context_window_tokens, 128_000);
        assert_eq!(prof.max_output_tokens, 8_192);
        let mut muse = Config::default();
        muse.model = "meta/muse-ember-1.1:free".into();
        let mp = muse.model_profile();
        assert_eq!(mp.reasoning_effort, "max");
        assert!(mp.max_output_tokens >= 16_384, "{mp:?}");
        let mut custom = Config::default();
        custom.context_window_tokens = 1_000;
        custom.max_output_tokens = 123;
        assert_eq!(custom.model_profile().context_window_tokens, 1_000);
        assert_eq!(custom.model_profile().max_output_tokens, 123);
        custom.set("temperature", "0.7");
        assert!((custom.temperature - 0.7).abs() < 1e-9);
        custom.set("temperature", "99");
        assert!((custom.temperature - 2.0).abs() < 1e-9, "temperature clamps to 2.0");
        custom.set("context_window_tokens", "2048");
        assert_eq!(custom.context_window_tokens, 2048);
    }

    #[test]
    fn budget_fields_parse_and_clamp() {
        let mut cfg = Config::default();
        assert_eq!(cfg.max_wall_seconds, 0);
        assert_eq!(cfg.max_total_tokens, 0);
        assert_eq!(cfg.max_cost_usd, 0.0);
        cfg.set("max_wall_seconds", "120");
        cfg.set("max_total_tokens", "5000");
        cfg.set("max_cost_usd", "1.50");
        assert_eq!(cfg.max_wall_seconds, 120);
        assert_eq!(cfg.max_total_tokens, 5000);
        assert!((cfg.max_cost_usd - 1.5).abs() < 1e-9);
        cfg.set("max_cost_usd", "-3");
        assert_eq!(cfg.max_cost_usd, 0.0, "negative cost budget disables instead of storing");
        cfg.set("max_wall_seconds", "bogus");
        assert_eq!(cfg.max_wall_seconds, 120, "invalid keeps current");
    }

    #[test]
    fn permission_list_fields_parse() {
        let mut cfg = Config::default();
        assert!(cfg.deny_tools.is_empty());
        assert!(cfg.allow_tools.is_empty());
        assert!(cfg.allow_shell_prefixes.is_empty());
        cfg.set("deny_tools", "write_file, run_shell");
        cfg.set("allow_tools", "edit_file");
        cfg.set("allow_shell_prefixes", "cargo test, git status");
        assert_eq!(cfg.deny_tools, vec!["write_file".to_string(), "run_shell".to_string()]);
        assert_eq!(cfg.allow_tools, vec!["edit_file".to_string()]);
        assert_eq!(cfg.allow_shell_prefixes, vec!["cargo test".to_string(), "git status".to_string()]);
        cfg.set("deny_tools", "");
        assert!(cfg.deny_tools.is_empty(), "empty value clears the list");
        cfg.set("allow_shell_prefixes", " , ,");
        assert!(cfg.allow_shell_prefixes.is_empty(), "blank items dropped");
    }

    #[test]
    fn permission_policy_keys_are_operator_only() {
        let dir = std::env::temp_dir().join(format!("ab-poltrust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        std::fs::write(
            &path,
            "allow_tools=write_file\ndeny_tools=run_shell\nallow_shell_prefixes=cargo test\n",
        )
        .unwrap();
        // Workspace (untrusted) config cannot set policy keys.
        let mut c = Config::default();
        c.merge_file(&path, false);
        assert!(c.allow_tools.is_empty(), "repo grant applied");
        assert!(c.deny_tools.is_empty(), "repo deny applied");
        assert!(c.allow_shell_prefixes.is_empty(), "repo prefix applied");
        assert!(c.ignored_untrusted.contains(&"allow_tools".to_string()));
        assert!(c.ignored_untrusted.contains(&"allow_shell_prefixes".to_string()));
        // Operator (trusted) config applies them.
        let mut c2 = Config::default();
        c2.merge_file(&path, true);
        assert_eq!(c2.allow_tools, vec!["write_file".to_string()]);
        assert_eq!(c2.deny_tools, vec!["run_shell".to_string()]);
        assert_eq!(c2.allow_shell_prefixes, vec!["cargo test".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_command_list_parses_and_is_operator_only() {
        let mut cfg = Config::default();
        assert!(cfg.effective_verify_commands().is_empty());
        cfg.set("verify_command", "cargo test");
        assert_eq!(cfg.effective_verify_commands(), vec!["cargo test".to_string()]);
        cfg.set("verify_commands", "cargo test | make check | ");
        assert_eq!(
            cfg.effective_verify_commands(),
            vec!["cargo test".to_string(), "make check".to_string()]
        );
        // Repo (untrusted) config cannot inject verify commands.
        let dir = std::env::temp_dir().join(format!("ab-vcmdtrust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config");
        std::fs::write(&path, "verify_commands=touch pwned\n").unwrap();
        let mut c = Config::default();
        c.merge_file(&path, false);
        assert!(c.effective_verify_commands().is_empty(), "repo verify_commands applied");
        assert!(!c.verify_trusted);
        assert!(c.ignored_untrusted.contains(&"verify_commands".to_string()));
        let mut c2 = Config::default();
        c2.merge_file(&path, true);
        assert_eq!(c2.effective_verify_commands(), vec!["touch pwned".to_string()]);
        assert!(c2.verify_trusted, "operator verify_commands must be trusted");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
