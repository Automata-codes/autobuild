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
    pub verify_command: String,
    pub lessons_file: String,
    pub shell_timeout: u64,
    values: BTreeMap<String, String>,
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
            verify_command: String::new(),
            lessons_file: String::new(),
            shell_timeout: 180,
            values: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Config::default();
        // 1) ~/.autocodes/config  2) ./.autobuild/config  3) environment.
        if let Some(home) = home_dir() {
            cfg.merge_file(&home.join(".autocodes").join("config"));
        }
        cfg.merge_file(&cfg.workspace.join(".autobuild").join("config"));
        cfg.apply_env();
        cfg
    }

    fn merge_file(&mut self, path: &std::path::Path) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        for (k, v) in parse_kv(&text) {
            self.set(&k, &v);
        }
    }

    fn apply_env(&mut self) {
        for (env, key) in [
            ("AUTOBUILD_MODEL", "model"),
            ("AUTOBUILD_PROVIDER", "provider"),
            ("AUTOBUILD_ENDPOINT", "endpoint"),
            ("AUTOBUILD_MAX_TURNS", "max_turns"),
            ("AUTOBUILD_UNATTENDED", "auto_approve"),
            ("AUTOBUILD_ALLOW_SHELL", "allow_shell"),
            ("AUTOBUILD_VERIFY", "verify_command"),
            ("AUTOBUILD_LESSONS", "lessons_file"),
            ("AUTOBUILD_SHELL_TIMEOUT", "shell_timeout"),
        ] {
            if let Ok(v) = std::env::var(env) {
                self.set(key, &v);
            }
        }
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), value.to_string());
        match key {
            "model" => self.model = value.to_string(),
            "provider" => self.provider = value.to_string(),
            "endpoint" => self.endpoint = value.to_string(),
            "max_turns" => {
                self.max_turns = value.trim().parse().unwrap_or(self.max_turns).max(1)
            }
            "auto_approve" | "unattended" => {
                self.auto_approve = matches!(value, "1" | "true" | "yes" | "on")
            }
            "allow_shell" => {
                self.allow_shell = matches!(value, "1" | "true" | "yes" | "on")
            }
            "verify_command" | "verify" => {
                self.verify_command = value.to_string();
            }
            "lessons_file" | "lessons" => {
                self.lessons_file = value.to_string();
            }
            "shell_timeout" => {
                self.shell_timeout = value.trim().parse().unwrap_or(self.shell_timeout).max(1);
            }
            _ => {}
        }
    }

    /// Environment variable holding the provider key, if any. The key
    /// itself is read at call time and never persisted by Autobuild.
    pub fn api_key(&self) -> Option<String> {
        std::env::var("AUTOBUILD_API_KEY")
            .ok()
            .filter(|s| !s.is_empty())
    }
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

pub fn parse_kv(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kv_and_skips_comments() {
        let v = parse_kv("# hi\nmodel = x-1\n\nprovider=mock\nbad line\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], ("model".to_string(), "x-1".to_string()));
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
    fn set_updates_typed_fields() {
        let mut c = Config::default();
        c.set("model", "pro-2");
        c.set("allow_shell", "true");
        assert_eq!(c.model, "pro-2");
        assert!(c.allow_shell);
        c.set("allow_shell", "0");
        assert!(!c.allow_shell);
    }
}
