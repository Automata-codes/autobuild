//! Web search backends for the `web_search` tool (deep-research
//! slice D1). One seam, three backends, chosen by *operator* env
//! only - repo config can never select a backend or supply keys
//! (same trust rule as MCP servers and the provider endpoint):
//!
//! - `tavily`    Tavily Search API (search + relevance chunks;
//!               `TAVILY_API_KEY`). Best quality; costs API credits
//!               (basic depth = 1 credit/call, advanced = 2).
//! - `searxng`   self-hosted SearXNG (`AUTOBUILD_SEARXNG_URL`,
//!               JSON format must be enabled server-side). No key,
//!               https required unless loopback.
//! - `duckduckgo` keyless HTML scrape of html.duckduckgo.com.
//!               No key, no cost, fragile (markup changes / rate
//!               limits) - marked experimental in results.
//!
//! Selection (`AUTOBUILD_SEARCH_BACKEND=tavily|searxng|duckduckgo`;
//! unset/`auto` prefers Tavily key, then SearXNG URL, then the
//! keyless fallback). Results are *untrusted web content*: titles
//! and snippets are control-char-sanitized here and agent prompts
//! label them; they never grant tool permission by themselves.

/// One search result, backend-neutral.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub published_date: Option<String>,
    pub score: Option<f64>,
}

/// Resolved search backend. Keys/certs live only in the operator
/// environment, never in workspace config files.
#[derive(Debug, Clone, PartialEq)]
pub enum Backend {
    Tavily { api_key: String },
    Searxng { base_url: String },
    DuckDuckGo,
}

impl Backend {
    /// Short stable name used in result headers and doctor output.
    pub fn name(&self) -> &'static str {
        match self {
            Backend::Tavily { .. } => "tavily",
            Backend::Searxng { .. } => "searxng",
            Backend::DuckDuckGo => "duckduckgo",
        }
    }

    /// Whether this backend needs a live network call (all do).
    pub fn is_keyless(&self) -> bool {
        matches!(self, Backend::DuckDuckGo)
    }
}

const ENV_BACKEND: &str = "AUTOBUILD_SEARCH_BACKEND";
const ENV_TAVILY_KEY: &str = "TAVILY_API_KEY";
const ENV_SEARXNG_URL: &str = "AUTOBUILD_SEARXNG_URL";

/// Resolve the backend from environment lookups (a closure so
/// tests exercise the full matrix without racing process env).
/// An explicit unknown backend name is an error, never a silent
/// fallback; `auto` (or unset) prefers keyed backends and falls
/// back to the keyless scrape.
pub fn backend_from_env<F: Fn(&str) -> Option<String>>(get: F) -> Result<Backend, String> {
    let pick = get(ENV_BACKEND)
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty());
    let tavily = || -> Result<Backend, String> {
        match get(ENV_TAVILY_KEY).filter(|k| !k.trim().is_empty()) {
            Some(key) => Ok(Backend::Tavily { api_key: key }),
            None => Err(format!(
                "search backend 'tavily' selected but {ENV_TAVILY_KEY} is not set"
            )),
        }
    };
    let searxng = || -> Result<Backend, String> {
        match get(ENV_SEARXNG_URL).filter(|u| !u.trim().is_empty()) {
            Some(url) => {
                let url = url.trim().trim_end_matches('/').to_string();
                if !crate::provider::endpoint_secure_for_key(&url) {
                    return Err(format!(
                        "search backend 'searxng' endpoint must be https (or loopback http): {url}"
                    ));
                }
                Ok(Backend::Searxng { base_url: url })
            }
            None => Err(format!(
                "search backend 'searxng' selected but {ENV_SEARXNG_URL} is not set"
            )),
        }
    };
    match pick.as_deref() {
        Some("tavily") => tavily(),
        Some("searxng") => searxng(),
        Some("duckduckgo") => Ok(Backend::DuckDuckGo),
        Some("auto") | None => {
            if get(ENV_TAVILY_KEY).is_some_and(|k| !k.trim().is_empty()) {
                tavily()
            } else if get(ENV_SEARXNG_URL).is_some_and(|u| !u.trim().is_empty()) {
                searxng()
            } else {
                Ok(Backend::DuckDuckGo)
            }
        }
        Some(other) => Err(format!(
            "unknown {ENV_BACKEND} '{other}' (expected tavily|searxng|duckduckgo|auto)"
        )),
    }
}

/// Resolve from the real process environment.
pub fn backend() -> Result<Backend, String> {
    backend_from_env(|k| std::env::var(k).ok())
}

/// Strip control characters (except single spaces) and collapse
/// whitespace runs; cap length. Search snippets are untrusted
/// text rendered into prompts and the TUI.
pub fn clean_text(s: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max_chars));
    let mut last_space = true;
    for c in s.chars() {
        if c.is_control() || c == '\u{202e}' || c == '\u{202d}' {
            continue;
        }
        if c.is_whitespace() {
            if !last_space && out.len() < max_chars {
                out.push(' ');
            }
            last_space = true;
            continue;
        }
        last_space = false;
        if out.chars().count() >= max_chars {
            break;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// Percent-encode a query value for URL query strings.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Percent-decode (%XX and `+` as space); invalid sequences pass
/// through literally.
pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| -> Option<u8> {
                    match b {
                        b'0'..=b'9' => Some(b - b'0'),
                        b'a'..=b'f' => Some(b - b'a' + 10),
                        b'A'..=b'F' => Some(b - b'A' + 10),
                        _ => None,
                    }
                };
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push(hi * 16 + lo);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decode the small HTML-entity set DDG markup uses.
fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let semi = tail.find(';');
        match semi {
            Some(end) if end <= 12 => {
                let ent = &tail[1..end];
                let decoded: Option<String> = match ent {
                    "amp" => Some("&".into()),
                    "lt" => Some("<".into()),
                    "gt" => Some(">".into()),
                    "quot" => Some("\"".into()),
                    "apos" | "#39" => Some("'".into()),
                    "nbsp" => Some(" ".into()),
                    _ => ent
                        .strip_prefix('#')
                        .and_then(|n| n.parse::<u32>().ok())
                        .and_then(char::from_u32)
                        .map(|c| c.to_string()),
                };
                match decoded {
                    Some(d) => {
                        out.push_str(&d);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &tail[1..];
                    }
                }
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Attribute value (double- or single-quoted) from one tag.
fn attr(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(pos) = tag.find(&needle) {
            let after = &tag[pos + needle.len()..];
            if let Some(end) = after.find(quote) {
                return Some(after[..end].to_string());
            }
        }
    }
    None
}

/// Strip tags inside a small HTML fragment, keeping text.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Parse Tavily `/search` JSON: results[].{title,url,content,score,published_date?}.
pub fn parse_tavily(body: &str) -> Result<Vec<SearchHit>, String> {
    let v = crate::json::parse(body).map_err(|e| format!("tavily response is not JSON: {e}"))?;
    parse_hit_array(&v, "content", "published_date")
}

/// Parse SearXNG JSON (`format=json`): results[].{title,url,content,publishedDate?}.
pub fn parse_searxng(body: &str) -> Result<Vec<SearchHit>, String> {
    let v = crate::json::parse(body).map_err(|e| format!("searxng response is not JSON: {e}"))?;
    parse_hit_array(&v, "content", "publishedDate")
}

fn parse_hit_array(
    v: &crate::json::Value,
    snippet_key: &str,
    date_key: &str,
) -> Result<Vec<SearchHit>, String> {
    let results = v
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "search response has no results array".to_string())?;
    let mut hits = Vec::with_capacity(results.len());
    for r in results {
        let url = r.get("url").and_then(|u| u.as_str()).unwrap_or("");
        if url.is_empty() {
            continue;
        }
        hits.push(SearchHit {
            title: clean_text(r.get("title").and_then(|t| t.as_str()).unwrap_or(""), 200),
            url: url.trim().to_string(),
            snippet: clean_text(
                r.get(snippet_key).and_then(|t| t.as_str()).unwrap_or(""),
                500,
            ),
            published_date: r
                .get(date_key)
                .and_then(|d| d.as_str())
                .map(|d| clean_text(d, 40))
                .filter(|d| !d.is_empty()),
            score: r.get("score").and_then(|s| match s {
                crate::json::Value::Number(n) => Some(*n),
                _ => None,
            }),
        });
    }
    Ok(hits)
}

/// Unwrap a DuckDuckGo redirect href (`//duckduckgo.com/l/?uddg=...`
/// or `/l/?uddg=...`) to the real URL; plain hrefs pass through.
fn ddg_href(href: &str) -> String {
    // Split the RAW href on '&' first (the uddg value is
    // percent-encoded, so its inner '='/'&' are %3D/%26 and safe),
    // then percent-decode only the uddg value.
    for part in href.split('&') {
        if let Some(pos) = part.find("uddg=") {
            return url_decode(&part[pos + 5..]);
        }
    }
    if href.starts_with("//") {
        format!("https:{href}")
    } else {
        href.to_string()
    }
}

/// Parse html.duckduckgo.com results markup: `result__a` anchors
/// (title + href) followed by `result__snippet` anchors.
pub fn parse_duckduckgo_html(body: &str, max_results: usize) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let mut cursor = body;
    loop {
        let Some(a_pos) = cursor.find("result__a") else {
            break;
        };
        let after_class = &cursor[a_pos..];
        let Some(href_pos) = after_class.find("href=") else {
            break;
        };
        let tag_end = after_class.find('>').unwrap_or(after_class.len());
        let tag = &after_class[..tag_end];
        let _ = href_pos;
        let Some(href) = attr(tag, "href") else {
            break;
        };
        let title_end = after_class.find("</a>").unwrap_or(tag_end);
        let title_html = &after_class[tag_end + 1..title_end.min(after_class.len())];
        // Snippet: next result__snippet after this anchor.
        let rest = &after_class[title_end..];
        let snippet = rest
            .find("result__snippet")
            .and_then(|sp| {
                let frag = &rest[sp..];
                let open_end = frag.find('>')?;
                let close = frag.find("</a>")?;
                Some(clean_text(
                    &html_unescape(&strip_tags(&frag[open_end + 1..close])),
                    500,
                ))
            })
            .unwrap_or_default();
        let url = ddg_href(&html_unescape(&href));
        if url.starts_with("http") {
            hits.push(SearchHit {
                title: clean_text(&html_unescape(&strip_tags(title_html)), 200),
                url,
                snippet,
                published_date: None,
                score: None,
            });
        }
        if hits.len() >= max_results {
            break;
        }
        cursor = &after_class[(title_end + 4).min(after_class.len())..];
    }
    hits
}

/// Format hits for the model: numbered, with backend provenance
/// and the untrusted-content label the prompts rely on.
pub fn format_hits(query: &str, backend: &Backend, hits: &[SearchHit]) -> String {
    let mut out = format!(
        "search results for {query:?} (backend: {}{}) [untrusted web content - verify before relying on it]\n",
        backend.name(),
        if backend.is_keyless() {
            ", keyless scrape - may be incomplete"
        } else {
            ""
        }
    );
    if hits.is_empty() {
        out.push_str("(no results)\n");
        return out;
    }
    for (i, h) in hits.iter().enumerate() {
        out.push_str(&format!("[{}] {} - {}\n", i + 1, h.title, h.url));
        if let Some(date) = &h.published_date {
            out.push_str(&format!("published: {date}\n"));
        }
        if !h.snippet.is_empty() {
            out.push_str(&format!("{}\n", h.snippet));
        }
    }
    out.trim_end().to_string()
}

/// Run one search. `approved` is the caller-policy gate (mirrors
/// web_fetch: live approval / --yes / allow_tools for the run).
/// Only performs network I/O in `http`-feature builds; the stub
/// refuses by name so default builds never half-work.
#[cfg(feature = "http")]
pub fn web_search(
    query: &str,
    max_results: usize,
    approved: bool,
) -> Result<(Backend, Vec<SearchHit>), String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("web search query is empty".to_string());
    }
    if !approved {
        return Err("web search requires approval (live approval, --yes, allow_tools=web_search, or an always-this-session grant)".to_string());
    }
    let max_results = max_results.clamp(1, 20);
    let backend = backend()?;
    let hits = run_search(&backend, query, max_results)?;
    Ok((backend, hits))
}

#[cfg(not(feature = "http"))]
pub fn web_search(
    query: &str,
    _max_results: usize,
    approved: bool,
) -> Result<(Backend, Vec<SearchHit>), String> {
    if query.trim().is_empty() {
        return Err("web search query is empty".to_string());
    }
    if !approved {
        return Err("web search requires approval (live approval, --yes, allow_tools=web_search, or an always-this-session grant)".to_string());
    }
    Err("web search unavailable in this build (rebuild with --features http)".to_string())
}

#[cfg(feature = "http")]
fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(30))
        .redirects(3)
        .build()
}

#[cfg(feature = "http")]
fn read_capped(resp: ureq::Response) -> Result<String, String> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("search response read failed: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(feature = "http")]
fn run_search(
    backend: &Backend,
    query: &str,
    max_results: usize,
) -> Result<Vec<SearchHit>, String> {
    let agent = http_agent();
    match backend {
        Backend::Tavily { api_key } => {
            let body = crate::json::Value::Object(vec![
                (
                    "query".to_string(),
                    crate::json::Value::String(query.to_string()),
                ),
                (
                    "max_results".to_string(),
                    crate::json::Value::Number(max_results as f64),
                ),
                (
                    "search_depth".to_string(),
                    crate::json::Value::String("basic".to_string()),
                ),
                (
                    "include_answer".to_string(),
                    crate::json::Value::Bool(false),
                ),
            ])
            .to_compact_string();
            let resp = agent
                .post("https://api.tavily.com/search")
                .set("Authorization", &format!("Bearer {api_key}"))
                .set("Content-Type", "application/json")
                .send_string(&body)
                .map_err(|e| format!("tavily search failed: {e}"))?;
            let text = read_capped(resp)?;
            let mut hits = parse_tavily(&text)?;
            hits.truncate(max_results);
            Ok(hits)
        }
        Backend::Searxng { base_url } => {
            let url = format!(
                "{base_url}/search?q={}&format=json&categories=general",
                url_encode(query)
            );
            let resp = agent
                .get(&url)
                .call()
                .map_err(|e| format!("searxng search failed: {e}"))?;
            let text = read_capped(resp)?;
            let mut hits = parse_searxng(&text)?;
            hits.truncate(max_results);
            Ok(hits)
        }
        Backend::DuckDuckGo => {
            let url = format!("https://html.duckduckgo.com/html/?q={}", url_encode(query));
            let resp = agent
                .get(&url)
                .set(
                    "User-Agent",
                    "Mozilla/5.0 (X11; Linux x86_64) Autobuild-WebSearch/0.3",
                )
                .call()
                .map_err(|e| format!("duckduckgo search failed: {e}"))?;
            let text = read_capped(resp)?;
            Ok(parse_duckduckgo_html(&text, max_results))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    #[test]
    fn backend_selection_matrix() {
        // Auto: keyless fallback with nothing set.
        assert_eq!(
            backend_from_env(env(&[])).unwrap(),
            Backend::DuckDuckGo,
            "auto with no signals must fall back to keyless"
        );
        // Auto prefers Tavily key over SearXNG URL.
        let b = backend_from_env(env(&[
            ("TAVILY_API_KEY", "tvly-x"),
            ("AUTOBUILD_SEARXNG_URL", "https://searx.example.com"),
        ]))
        .unwrap();
        assert!(
            matches!(b, Backend::Tavily { .. }),
            "auto must prefer tavily: {b:?}"
        );
        // Auto picks SearXNG when only its URL is set.
        assert!(matches!(
            backend_from_env(env(&[("AUTOBUILD_SEARXNG_URL", "https://s.example.com/")])).unwrap(),
            Backend::Searxng { .. }
        ));
        // Explicit choices.
        assert!(matches!(
            backend_from_env(env(&[
                ("AUTOBUILD_SEARCH_BACKEND", "duckduckgo"),
                ("TAVILY_API_KEY", "tvly-x"),
            ]))
            .unwrap(),
            Backend::DuckDuckGo
        ));
        // Explicit-but-unconfigured is an error, never a silent fallback.
        assert!(backend_from_env(env(&[("AUTOBUILD_SEARCH_BACKEND", "tavily")])).is_err());
        assert!(backend_from_env(env(&[("AUTOBUILD_SEARCH_BACKEND", "searxng")])).is_err());
        // Unknown names refused.
        assert!(backend_from_env(env(&[("AUTOBUILD_SEARCH_BACKEND", "bing")])).is_err());
        // Insecure (non-loopback http) SearXNG refused; loopback ok.
        assert!(backend_from_env(env(&[
            ("AUTOBUILD_SEARCH_BACKEND", "searxng"),
            ("AUTOBUILD_SEARXNG_URL", "http://searx.example.com"),
        ]))
        .is_err());
        assert!(backend_from_env(env(&[
            ("AUTOBUILD_SEARCH_BACKEND", "searxng"),
            ("AUTOBUILD_SEARXNG_URL", "http://127.0.0.1:8888"),
        ]))
        .is_ok());
        // Case/whitespace tolerant; trailing slash trimmed.
        match backend_from_env(env(&[
            ("AUTOBUILD_SEARCH_BACKEND", " SearXNG "),
            ("AUTOBUILD_SEARXNG_URL", "https://s.example.com///"),
        ]))
        .unwrap()
        {
            Backend::Searxng { base_url } => assert_eq!(base_url, "https://s.example.com"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn tavily_and_searxng_parsing() {
        let tavily = r#"{"query":"rust","results":[
            {"title":"Rust <b>lang</b>","url":"https://rust-lang.org","content":"A\u0007systems language.","score":0.9,"published_date":"2025-01-02"},
            {"title":"","url":"","content":"no url, dropped"}]}"#;
        let hits = parse_tavily(tavily).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://rust-lang.org");
        assert!(!hits[0].snippet.contains('\u{7}'), "control chars stripped");
        assert_eq!(hits[0].published_date.as_deref(), Some("2025-01-02"));

        let searx = r#"{"results":[{"title":"Example","url":"https://example.com/a","content":"snip","publishedDate":"2024-05-06"}]}"#;
        let hits = parse_searxng(searx).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].snippet, "snip");

        assert!(parse_tavily("not json").is_err());
        assert!(
            parse_tavily("{}").is_err(),
            "missing results array is an error"
        );
    }

    #[test]
    fn duckduckgo_html_parsing() {
        let html = r#"<div class="result"><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fpage%3Fa%3D1%26b%3D2&amp;rut=abc">Tom &amp; Jerry &#39;96</a><a class="result__snippet" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fpage">A classic &lt;cartoon&gt;.</a></div>"#;
        let hits = parse_duckduckgo_html(html, 5);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].url, "https://example.com/page?a=1&b=2");
        assert_eq!(hits[0].title, "Tom & Jerry '96");
        assert_eq!(hits[0].snippet, "A classic <cartoon>.");
        assert!(parse_duckduckgo_html("<p>no results</p>", 5).is_empty());
    }

    #[test]
    fn format_and_clean_pins() {
        assert_eq!(url_encode("a b+c/d?e"), "a%20b%2Bc%2Fd%3Fe");
        assert_eq!(url_decode("a%20b+c"), "a b c");
        assert_eq!(clean_text("  a\t b\u{202e}c  ", 500), "a bc");
        let backend = Backend::DuckDuckGo;
        let hits = vec![SearchHit {
            title: "T".into(),
            url: "https://e.example".into(),
            snippet: "S".into(),
            published_date: None,
            score: None,
        }];
        let out = format_hits("q", &backend, &hits);
        assert!(out.contains("[1] T - https://e.example"), "{out}");
        assert!(out.contains("keyless scrape"), "{out}");
        assert!(out.contains("untrusted web content"), "{out}");
    }

    #[test]
    fn approval_gate_refuses_before_network() {
        // Default-build stub and http build share this contract:
        // unapproved or empty queries refuse without any I/O.
        assert!(web_search("rust", 5, false).is_err());
        assert!(web_search("  ", 5, true).is_err());
    }
}
