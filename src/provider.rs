//! Model providers behind one seam.
//!
//! - `MockProvider`: deterministic, offline, zero-config — the demo and
//!   test path, and the engine for v0.2's local planning.
//! - `HttpProvider`: chat-completions-compatible HTTP API, behind the
//!   `http` cargo feature (`ureq` + `serde_json`). Build with
//!   `cargo build --features http`, set `AUTOBUILD_API_KEY`, and point
//!   `AUTOBUILD_PROVIDER`/`--endpoint` at your gateway. The key is read
//!   from the environment at call time and never persisted.

use crate::config::Config;

pub trait Provider {
    fn name(&self) -> &str;
    fn complete(
        &self,
        prompt: &str,
        history: &[(String, String)],
    ) -> Result<String, String>;
}

pub struct MockProvider {
    pub model: String,
}

impl Provider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }
    fn complete(
        &self,
        prompt: &str,
        history: &[(String, String)],
    ) -> Result<String, String> {
        Ok(format!(
            "Draft plan for \"{prompt}\" (model {}, {} turn(s) in context): \
             1) inspect the workspace, 2) act only through approved tools, \
             3) summarise what changed. Configure a hosted provider for \
             model-generated steps.",
            self.model,
            history.len()
        ))
    }
}

pub struct HttpProvider {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl Provider for HttpProvider {
    fn name(&self) -> &str {
        "http"
    }
    fn complete(
        &self,
        prompt: &str,
        history: &[(String, String)],
    ) -> Result<String, String> {
        #[cfg(feature = "http")]
        {
            http_complete(self, prompt, history)
        }
        #[cfg(not(feature = "http"))]
        {
            let _ = (prompt, history);
            Err("http provider needs a feature build: cargo build --features http \
                 (then set AUTOBUILD_API_KEY)"
                .to_string())
        }
    }
}

#[cfg(feature = "http")]
fn http_complete(
    p: &HttpProvider,
    prompt: &str,
    history: &[(String, String)],
) -> Result<String, String> {
    let mut messages = vec![serde_json::json!({
        "role": "system",
        "content": "You are Autobuild, a precise terminal coding agent. \
                    Answer with a concrete step plan; tools are executed by the client."
    })];
    for (user, assistant) in history {
        messages.push(serde_json::json!({"role": "user", "content": user}));
        messages.push(serde_json::json!({"role": "assistant", "content": assistant}));
    }
    messages.push(serde_json::json!({"role": "user", "content": prompt}));
    let body = serde_json::json!({"model": p.model, "messages": messages}).to_string();
    let resp = ureq::post(&p.endpoint)
        .set("Authorization", &format!("Bearer {}", p.api_key))
        .set("Content-Type", "application/json")
        .send_string(&body)
        .map_err(|e| format!("provider request failed: {e}"))?;
    let text = resp.into_string().map_err(|e| format!("provider read failed: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("provider response not JSON: {e}"))?;
    value["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "provider response missing choices[0].message.content".to_string())
}

/// Mock unless a hosted provider is configured *and* a key exists.
pub fn provider_from_config(cfg: &Config) -> Box<dyn Provider> {
    match (cfg.provider.as_str(), cfg.api_key()) {
        ("mock", _) | (_, None) => Box::new(MockProvider {
            model: cfg.model.clone(),
        }),
        (_, Some(key)) => Box::new(HttpProvider {
            endpoint: cfg.endpoint.clone(),
            model: cfg.model.clone(),
            api_key: key,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_echoes_prompt_and_counts_turns() {
        let p = MockProvider { model: "m".into() };
        let out = p.complete("ship it", &[("a".into(), "b".into())]).unwrap();
        assert!(out.contains("ship it") && out.contains("1 turn"));
    }

    #[test]
    fn factory_defaults_to_mock_without_key() {
        let cfg = Config::default();
        assert_eq!(provider_from_config(&cfg).name(), "mock");
    }

    #[cfg(not(feature = "http"))]
    #[test]
    fn http_without_feature_explains_the_build() {
        let p = HttpProvider {
            endpoint: "https://example.invalid/v1/chat/completions".into(),
            model: "x".into(),
            api_key: "k".into(),
        };
        let err = p.complete("hi", &[]).unwrap_err();
        assert!(err.contains("--features http"), "err: {err}");
    }
}
