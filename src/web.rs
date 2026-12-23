//! Guarded web fetch: SSRF protection, host allowlist, robots.txt,
//! bounded redirects, and bounded/redacted transport errors.
//!
//! Guardrails (in order, on every URL including redirect targets):
//! - only `http://` and `https://`, no embedded credentials;
//! - destination host must be explicitly allowlisted (exact, `*`,
//!   `*.suffix`, or `.suffix`);
//! - IP literals and DNS resolutions must be public: loopback, private,
//!   link-local (including cloud metadata 169.254.169.254), CGNAT,
//!   multicast, documentation, ULA/link-local IPv6, and IPv4-mapped
//!   private addresses are refused;
//! - cloud metadata hostnames are refused by name;
//! - robots.txt is honored (`Disallow`/`Allow`, longest-match wins),
//!   with the same URL guardrails when fetching robots.txt itself.
//!
//! HTTP transport is compiled only with `--features http`; the guardrail
//! and robots parser are always available and tested in stdlib builds.

use crate::vault;
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    InvalidUrl(String),
    NotAllowed(String),
    Ssrf(String),
    RobotsDisallowed(String),
    Dns(String),
    Http(String),
    TooManyRedirects,
    FeatureDisabled,
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebError::InvalidUrl(m) => write!(f, "invalid url: {}", vault::redact(m)),
            WebError::NotAllowed(m) => write!(f, "host not allowlisted: {}", vault::redact(m)),
            WebError::Ssrf(m) => write!(f, "ssrf guard refused: {}", vault::redact(m)),
            WebError::RobotsDisallowed(m) => write!(f, "robots.txt disallows: {m}"),
            WebError::Dns(m) => write!(f, "dns resolution failed: {}", vault::redact(m)),
            WebError::Http(m) => write!(f, "http transport error: {}", vault::redact(m)),
            WebError::TooManyRedirects => write!(f, "too many redirects"),
            WebError::FeatureDisabled => write!(
                f,
                "web fetch needs the http feature: cargo build --features http"
            ),
        }
    }
}

impl std::error::Error for WebError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    /// Path including query string (fragment stripped), always starts '/'.
    pub path: String,
}

impl ParsedUrl {
    pub fn origin(&self) -> String {
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        if self.port == default_port {
            format!("{}://{}", self.scheme, self.host)
        } else {
            format!("{}://{}:{}", self.scheme, self.host, self.port)
        }
    }

    pub fn full(&self) -> String {
        format!("{}{}", self.origin(), self.path)
    }
}

/// Parse one absolute http(s) URL. Refuses userinfo (`user@host`),
/// control characters, whitespace, non-http schemes, and missing hosts.
pub fn parse_url(raw: &str) -> Result<ParsedUrl, WebError> {
    let input = raw.trim();
    if input.is_empty() {
        return Err(WebError::InvalidUrl("empty url".into()));
    }
    if input.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(WebError::InvalidUrl(
            "url contains whitespace/control characters".into(),
        ));
    }
    let (scheme, rest) = input
        .split_once("://")
        .ok_or_else(|| WebError::InvalidUrl("missing scheme://".into()))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(WebError::InvalidUrl(format!(
            "unsupported scheme {scheme:?} (only http/https)"
        )));
    }
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(WebError::InvalidUrl("missing host".into()));
    }
    if authority.contains('@') {
        return Err(WebError::InvalidUrl(
            "embedded credentials (user@host) are refused".into(),
        ));
    }
    // Strip fragment, keep query.
    let tail = tail.split('#').next().unwrap_or("");
    let path = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with('?') {
        format!("/{tail}")
    } else {
        tail.to_string()
    };
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let close = after_bracket
            .find(']')
            .ok_or_else(|| WebError::InvalidUrl("unterminated IPv6 literal".into()))?;
        let host = &after_bracket[..close];
        let rest_port = &after_bracket[close + 1..];
        let port = if rest_port.is_empty() {
            default_port
        } else if let Some(p) = rest_port.strip_prefix(':') {
            parse_port(p)?
        } else {
            return Err(WebError::InvalidUrl(
                "unexpected characters after IPv6 literal".into(),
            ));
        };
        (host.to_string(), port)
    } else {
        let mut split = authority.rsplitn(2, ':');
        let last = split.next().unwrap_or("");
        let maybe_host = split.next();
        match maybe_host {
            Some(h) if !h.is_empty() => (h.to_string(), parse_port(last)?),
            _ => (authority.to_string(), default_port),
        }
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.contains("..") {
        return Err(WebError::InvalidUrl("malformed host".into()));
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':' | '_'))
    {
        return Err(WebError::InvalidUrl("host contains invalid characters".into()));
    }
    Ok(ParsedUrl {
        scheme,
        host,
        port,
        path,
    })
}

fn parse_port(p: &str) -> Result<u16, WebError> {
    if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
        return Err(WebError::InvalidUrl(format!("invalid port: {p:?}")));
    }
    let port: u16 = p
        .parse()
        .map_err(|_| WebError::InvalidUrl(format!("invalid port: {p:?}")))?;
    if port == 0 {
        return Err(WebError::InvalidUrl("port 0 is not valid".into()));
    }
    Ok(port)
}

/// Resolve a `Location`/relative reference against the current URL and
/// parse the result (without any network or DNS access).
pub fn resolve_reference(base: &ParsedUrl, reference: &str) -> Result<ParsedUrl, WebError> {
    let r = reference.trim();
    if r.is_empty() {
        return Err(WebError::InvalidUrl("empty redirect target".into()));
    }
    if r.starts_with("http://") || r.starts_with("https://") {
        return parse_url(r);
    }
    if let Some(colon) = r.find(':') {
        let prefix = &r[..colon];
        if !prefix.is_empty()
            && !prefix.contains(['/', '?', '#'])
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            return Err(WebError::InvalidUrl(format!(
                "unsupported redirect scheme {prefix:?}"
            )));
        }
    }
    if r.starts_with("//") {
        return parse_url(&format!("{}:{}", base.scheme, r));
    }
    if r.starts_with('/') {
        return parse_url(&format!("{}{}", base.origin(), r));
    }
    if r.starts_with('?') {
        let path_only = base.path.split('?').next().unwrap_or("/");
        return parse_url(&format!("{}{path_only}{r}", base.origin()));
    }
    // Relative path against the current directory.
    let dir = match base.path.rfind('/') {
        Some(i) => &base.path[..=i],
        None => "/",
    };
    parse_url(&format!("{}{}{}", base.origin(), dir, r))
}

/// True only for globally routable, non-special-purpose IPv4/IPv6.
pub fn ip_is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => ipv4_is_public(v4),
        IpAddr::V6(v6) => ipv6_is_public(v6),
    }
}

fn ipv4_is_public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _d] = ip.octets();
    !matches!(
        (a, b, c),
        (0, _, _)
            | (10, _, _)
            | (100, 64..=127, _)
            | (127, _, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 0, 0)
            | (192, 0, 2)
            | (192, 88, 99)
            | (192, 168, _)
            | (198, 18..=19, _)
            | (198, 51, 100)
            | (203, 0, 113)
            | (224..=239, _, _)
            | (240..=255, _, _)
    )
}

fn ipv6_is_public(ip: Ipv6Addr) -> bool {
    let seg = ip.segments();
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    // IPv4-mapped (::ffff:a.b.c.d) and IPv4-compatible (::a.b.c.d).
    if seg[0..5] == [0, 0, 0, 0, 0] && (seg[5] == 0xffff || seg[5] == 0) {
        if let Some(v4) = ip.to_ipv4_mapped() {
            return ipv4_is_public(v4);
        }
        let v4 = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return ipv4_is_public(v4);
    }
    // NAT64 well-known prefix 64:ff9b::/96.
    if seg[0] == 0x0064 && seg[1..6] == [0xff9b, 0, 0, 0, 0] {
        let v4 = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return ipv4_is_public(v4);
    }
    // Unique local fc00::/7.
    if seg[0] & 0xfe00 == 0xfc00 {
        return false;
    }
    // Link-local fe80::/10.
    if seg[0] & 0xffc0 == 0xfe80 {
        return false;
    }
    // Deprecated site-local fec0::/10.
    if seg[0] & 0xffc0 == 0xfec0 {
        return false;
    }
    // Documentation 2001:db8::/32 and benchmarking 2001:2::/48.
    if seg[0] == 0x2001 && (seg[1] == 0xdb8 || (seg[1] == 0x0002 && seg[2] == 0)) {
        return false;
    }
    // 6to4 2002::/16 embeds an IPv4 address in segments 1-2.
    if seg[0] == 0x2002 {
        let v4 = Ipv4Addr::new(
            (seg[1] >> 8) as u8,
            (seg[1] & 0xff) as u8,
            (seg[2] >> 8) as u8,
            (seg[2] & 0xff) as u8,
        );
        return ipv4_is_public(v4);
    }
    true
}

pub fn host_allowlisted(host: &str, allowlist: &[String]) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    allowlist.iter().any(|entry| {
        let e = entry.trim().trim_end_matches('.').to_ascii_lowercase();
        if e == "*" {
            return true;
        }
        if let Some(suffix) = e.strip_prefix("*.") {
            return h == suffix || h.ends_with(&format!(".{suffix}"));
        }
        if let Some(suffix) = e.strip_prefix('.') {
            return h == suffix || h.ends_with(&format!(".{suffix}"));
        }
        h == e
    })
}

fn is_metadata_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    matches!(
        h.as_str(),
        "metadata"
            | "metadata.google.internal"
            | "metadata.goog"
            | "instance-data"
            | "instance-data.ec2.internal"
            | "localhost"
            | "localhost.localdomain"
    ) || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
}

/// Validate URL shape, allowlist, and IP literals without DNS. Hostnames
/// still need `resolve_public` before a request is made.
pub fn validate_url_no_dns(url: &str, allowlist: &[String]) -> Result<ParsedUrl, WebError> {
    let parsed = parse_url(url)?;
    if !host_allowlisted(&parsed.host, allowlist) {
        return Err(WebError::NotAllowed(parsed.host.clone()));
    }
    if let Ok(ip) = parsed.host.parse::<IpAddr>() {
        if !ip_is_public(ip) {
            return Err(WebError::Ssrf(format!(
                "non-public destination {} ({})",
                parsed.host, parsed.port
            )));
        }
    } else if is_metadata_host(&parsed.host) {
        return Err(WebError::Ssrf(format!(
            "metadata/local hostname refused: {}",
            parsed.host
        )));
    }
    Ok(parsed)
}

/// Resolve a hostname to socket addresses and refuse if any resolved IP
/// is non-public (prevents private/metadata destinations and simple DNS
/// rebinding to internal ranges).
pub fn resolve_public_host(host: &str, port: u16) -> Result<Vec<IpAddr>, WebError> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !ip_is_public(ip) {
            return Err(WebError::Ssrf(format!("non-public destination {host}")));
        }
        return Ok(vec![ip]);
    }
    let addrs: Vec<IpAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| WebError::Dns(format!("{host}: {e}")))?
        .map(|sa| sa.ip())
        .collect();
    if addrs.is_empty() {
        return Err(WebError::Dns(format!("{host}: no addresses")));
    }
    for ip in &addrs {
        if !ip_is_public(*ip) {
            return Err(WebError::Ssrf(format!(
                "{host} resolves to non-public address {ip}"
            )));
        }
    }
    Ok(addrs)
}

// ---------------------------------------------------------------------------
// robots.txt
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RobotsRules {
    pub allow: Vec<String>,
    pub disallow: Vec<String>,
    pub crawl_delay: Option<u64>,
    pub disallow_all: bool,
    pub rule_count: usize,
}

#[derive(Default)]
struct RobotsGroup {
    agents: Vec<String>,
    allow: Vec<String>,
    disallow: Vec<String>,
    crawl_delay: Option<u64>,
    saw_rule: bool,
}

impl RobotsRules {
    pub fn disallow_all() -> Self {
        Self {
            disallow_all: true,
            rule_count: 1,
            ..Default::default()
        }
    }

    /// Longest matching pattern wins; on equal length Allow wins.
    pub fn is_allowed(&self, path_and_query: &str) -> bool {
        if self.disallow_all {
            return false;
        }
        let path = if path_and_query.starts_with('/') {
            path_and_query
        } else {
            "/"
        };
        let mut best: Option<(usize, bool)> = None; // (len, is_allow)
        for pat in &self.allow {
            if let Some(len) = robots_pattern_match(pat, path) {
                if best.map(|(l, a)| len > l || (len == l && !a)).unwrap_or(true) {
                    best = Some((len, true));
                }
            }
        }
        for pat in &self.disallow {
            if let Some(len) = robots_pattern_match(pat, path) {
                if best.map(|(l, _)| len > l).unwrap_or(true) {
                    best = Some((len, false));
                }
            }
        }
        best.map(|(_, is_allow)| is_allow).unwrap_or(true)
    }
}

fn robots_pattern_match(pattern: &str, path: &str) -> Option<usize> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return None;
    }
    let anchored = pat.ends_with('$');
    let pat = if anchored { &pat[..pat.len() - 1] } else { pat };
    if anchored {
        if wildcard_full_match(pat, path) {
            Some(pat.len())
        } else {
            None
        }
    } else if !pat.contains('*') {
        if path.starts_with(pat) {
            Some(pat.len())
        } else {
            None
        }
    } else {
        // Match the wildcard pattern against any prefix of path.
        for end in (1..=path.len()).rev() {
            if path.is_char_boundary(end) && wildcard_full_match(pat, &path[..end]) {
                return Some(pat.len());
            }
        }
        None
    }
}

/// Glob match supporting only `*` (any sequence). Iterative two-pointer.
fn wildcard_full_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ti;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Parse robots.txt for `user_agent` (typically "autobuild").
pub fn parse_robots(text: &str, user_agent: &str) -> RobotsRules {
    let mut groups: Vec<RobotsGroup> = Vec::new();
    let mut cur = RobotsGroup::default();
    let ua = user_agent.to_ascii_lowercase();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "user-agent" => {
                if cur.saw_rule {
                    groups.push(std::mem::take(&mut cur));
                }
                if !value.is_empty() {
                    cur.agents.push(value.to_ascii_lowercase());
                }
            }
            "allow" => {
                if !value.is_empty() {
                    cur.allow.push(value.to_string());
                }
                cur.saw_rule = true;
            }
            "disallow" => {
                if !value.is_empty() {
                    cur.disallow.push(value.to_string());
                }
                cur.saw_rule = true;
            }
            "crawl-delay" => {
                cur.crawl_delay = value.parse::<u64>().ok();
                cur.saw_rule = true;
            }
            _ => {}
        }
    }
    if !cur.agents.is_empty() || cur.saw_rule {
        groups.push(cur);
    }
    let mut specific_rules: Vec<&RobotsGroup> = Vec::new();
    let mut wildcard_rules: Vec<&RobotsGroup> = Vec::new();
    for g in &groups {
        let mut matched_specific = false;
        let mut matched_wild = false;
        for a in &g.agents {
            if a == "*" {
                matched_wild = true;
            } else if !a.is_empty() && ua.starts_with(a.as_str()) {
                matched_specific = true;
            }
        }
        if matched_specific {
            specific_rules.push(g);
        } else if matched_wild {
            wildcard_rules.push(g);
        }
    }
    let chosen: Vec<&RobotsGroup> = if !specific_rules.is_empty() {
        specific_rules.clone()
    } else {
        wildcard_rules.clone()
    };
    let mut out = RobotsRules::default();
    for g in chosen {
        out.allow.extend(g.allow.iter().cloned());
        out.disallow.extend(g.disallow.iter().cloned());
        if out.crawl_delay.is_none() {
            out.crawl_delay = g.crawl_delay;
        }
    }
    if out.crawl_delay.is_none() {
        out.crawl_delay = wildcard_rules.iter().find_map(|g| g.crawl_delay);
    }
    out.rule_count = out.allow.len() + out.disallow.len();
    out
}

// ---------------------------------------------------------------------------
// WebClient
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebResponse {
    pub status: u16,
    pub final_url: String,
    pub content_type: Option<String>,
    pub body: String,
    pub truncated: bool,
}

pub struct WebClient {
    allowlist: Vec<String>,
    timeout: Duration,
    max_bytes: usize,
    max_redirects: usize,
    respect_robots: bool,
    user_agent: String,
    robots_cache: BTreeMap<String, RobotsRules>,
    #[cfg(test)]
    allow_loopback: bool,
}

impl WebClient {
    pub fn new(allowlist: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowlist: allowlist
                .into_iter()
                .map(|s| s.into().trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            timeout: Duration::from_secs(15),
            max_bytes: 2 * 1024 * 1024,
            max_redirects: 5,
            respect_robots: true,
            user_agent: format!("Autobuild/{}", env!("CARGO_PKG_VERSION")),
            robots_cache: BTreeMap::new(),
            #[cfg(test)]
            allow_loopback: false,
        }
    }

    pub fn allowlist(&self) -> &[String] {
        &self.allowlist
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.max(Duration::from_millis(100));
        self
    }

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = max_bytes.max(1);
        self
    }

    pub fn with_max_redirects(mut self, max_redirects: usize) -> Self {
        self.max_redirects = max_redirects.min(20);
        self
    }

    pub fn with_respect_robots(mut self, respect: bool) -> Self {
        self.respect_robots = respect;
        self
    }

    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        let ua = user_agent.into();
        if !ua.trim().is_empty() && !ua.chars().any(|c| c.is_control()) {
            self.user_agent = ua;
        }
        self
    }

    #[cfg(test)]
    fn allow_loopback_for_tests(mut self) -> Self {
        self.allow_loopback = true;
        self
    }

    /// Full validation including host allowlist, literal/metadata checks,
    /// and DNS resolution with public-IP enforcement.
    pub fn validate_url(&self, url: &str) -> Result<ParsedUrl, WebError> {
        let parsed = parse_url(url)?;
        if !host_allowlisted(&parsed.host, &self.allowlist) {
            return Err(WebError::NotAllowed(parsed.host.clone()));
        }
        #[cfg(test)]
        if self.allow_loopback
            && matches!(parsed.host.as_str(), "127.0.0.1" | "localhost" | "::1")
        {
            return Ok(parsed);
        }
        if let Ok(ip) = parsed.host.parse::<IpAddr>() {
            if !ip_is_public(ip) {
                return Err(WebError::Ssrf(format!(
                    "non-public destination {} ({})",
                    parsed.host, parsed.port
                )));
            }
        } else if is_metadata_host(&parsed.host) {
            return Err(WebError::Ssrf(format!(
                "metadata/local hostname refused: {}",
                parsed.host
            )));
        } else {
            resolve_public_host(&parsed.host, parsed.port)?;
        }
        Ok(parsed)
    }

    fn robots_allowed(&mut self, parsed: &ParsedUrl) -> Result<bool, WebError> {
        let origin = parsed.origin();
        if let Some(rules) = self.robots_cache.get(&origin) {
            return Ok(rules.is_allowed(&parsed.path));
        }
        let robots_url = format!("{origin}/robots.txt");
        let rules = match self.request_no_robots(&robots_url) {
            Ok(resp) => match resp.status {
                200 => parse_robots(&resp.body, "autobuild"),
                401 | 403 => RobotsRules::disallow_all(),
                _ => RobotsRules::default(),
            },
            Err(e @ WebError::FeatureDisabled) => return Err(e),
            // Guardrail violations on robots fetch must fail closed.
            Err(e @ WebError::Ssrf(_)) | Err(e @ WebError::NotAllowed(_)) => return Err(e),
            Err(_) => RobotsRules::default(),
        };
        let allowed = rules.is_allowed(&parsed.path);
        self.robots_cache.insert(origin, rules);
        Ok(allowed)
    }

    /// Fetch a URL with all guardrails applied. Returns HTTP responses
    /// (including 4xx/5xx) as values; transport/guardrail failures Err.
    pub fn fetch(&mut self, url: &str) -> Result<WebResponse, WebError> {
        let mut current = self.validate_url(url)?;
        let mut redirects_left = self.max_redirects;
        loop {
            if self.respect_robots && !self.robots_allowed(&current)? {
                return Err(WebError::RobotsDisallowed(current.full()));
            }
            let resp = self.request_once(&current)?;
            let is_redirect = (300..400).contains(&resp.status);
            if is_redirect {
                if let Some(loc) = resp.location {
                    if redirects_left == 0 {
                        return Err(WebError::TooManyRedirects);
                    }
                    redirects_left -= 1;
                    let next = resolve_reference(&current, &loc)?;
                    // Re-validate immediately so disallowed/SSRF redirect
                    // targets never become the active URL.
                    current = self.validate_url(&next.full())?;
                    continue;
                }
            }
            return Ok(WebResponse {
                status: resp.status,
                final_url: current.full(),
                content_type: resp.content_type,
                body: resp.body,
                truncated: resp.truncated,
            });
        }
    }

    /// Fetch without consulting robots.txt, but with full URL/redirect
    /// validation (used for robots.txt itself).
    fn request_no_robots(&mut self, url: &str) -> Result<RawResponse, WebError> {
        let mut current = self.validate_url(url)?;
        let mut redirects_left = self.max_redirects;
        loop {
            let resp = self.request_once(&current)?;
            if (300..400).contains(&resp.status) {
                if let Some(loc) = resp.location {
                    if redirects_left == 0 {
                        return Err(WebError::TooManyRedirects);
                    }
                    redirects_left -= 1;
                    let next = resolve_reference(&current, &loc)?;
                    current = self.validate_url(&next.full())?;
                    continue;
                }
            }
            return Ok(resp);
        }
    }

    fn request_once(&self, parsed: &ParsedUrl) -> Result<RawResponse, WebError> {
        #[cfg(feature = "http")]
        {
            let agent = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(self.timeout)
                .user_agent(&self.user_agent)
                .build();
            let result = agent.get(&parsed.full()).call();
            let resp = match result {
                Ok(r) => r,
                Err(ureq::Error::Status(_code, r)) => r,
                Err(e) => return Err(WebError::Http(e.to_string())),
            };
            let status = resp.status();
            let content_type = resp.header("content-type").map(str::to_string);
            let location = resp.header("location").map(str::to_string);
            let mut body_bytes: Vec<u8> = Vec::new();
            let mut truncated = false;
            {
                use std::io::Read as _;
                let reader = resp.into_reader();
                let mut limited = reader.take((self.max_bytes as u64).saturating_add(1));
                limited
                    .read_to_end(&mut body_bytes)
                    .map_err(|e| WebError::Http(e.to_string()))?;
                if body_bytes.len() > self.max_bytes {
                    truncated = true;
                    body_bytes.truncate(self.max_bytes);
                }
            }
            let body = String::from_utf8_lossy(&body_bytes).into_owned();
            Ok(RawResponse {
                status,
                content_type,
                location,
                body,
                truncated,
            })
        }
        #[cfg(not(feature = "http"))]
        {
            let _ = parsed;
            Err(WebError::FeatureDisabled)
        }
    }
}

struct RawResponse {
    status: u16,
    content_type: Option<String>,
    location: Option<String>,
    body: String,
    truncated: bool,
}

/// Convenience fetch with an explicit host allowlist and defaults.
pub fn fetch_url(url: &str, allowlist: &[String]) -> Result<WebResponse, WebError> {
    let mut client = WebClient::new(allowlist.iter().cloned());
    client.fetch(url)
}

// ---------------------------------------------------------------------------
// Search + readable text + citation grounding (P3 model tools).
// Search runs over the same guarded WebClient (SSRF/robots/size caps);
// the backend is DuckDuckGo's HTML endpoint, parsed defensively — a
// layout change degrades to "no results parsed", never to fabricated ones.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

pub fn urlencode_query(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let (rep, len) = if tail.starts_with("&amp;") {
            ("&", 5)
        } else if tail.starts_with("&lt;") {
            ("<", 4)
        } else if tail.starts_with("&gt;") {
            (">", 4)
        } else if tail.starts_with("&quot;") {
            ("\"", 6)
        } else if tail.starts_with("&#39;") || tail.starts_with("&apos;") {
            ("'", if tail.starts_with("&#39;") { 5 } else { 6 })
        } else if tail.starts_with("&nbsp;") {
            (" ", 6)
        } else {
            ("&", 1)
        };
        out.push_str(rep);
        rest = &tail[len..];
    }
    out.push_str(rest);
    out
}

/// Strip tags/script/style into readable plain text (bounded, single pass).
pub fn html_to_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // Skip script/style blocks wholesale.
            let mut skipped = false;
            for tag in ["script", "style"] {
                if lower[i..].starts_with(&format!("<{tag}")) {
                    if let Some(end) = lower[i..].find(&format!("</{tag}>")) {
                        let adv = end + tag.len() + 3;
                        i += adv.min(html.len() - i);
                        out.push(' ');
                        skipped = true;
                    }
                    break;
                }
            }
            if skipped {
                continue;
            }
            match html[i..].find('>') {
                Some(end) => {
                    i += end + 1;
                    out.push(' ');
                }
                None => break,
            }
        } else {
            // Push one full UTF-8 char.
            let ch_len = html[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            out.push_str(&html[i..i + ch_len]);
            i += ch_len;
        }
    }
    let unescaped = html_unescape(&out);
    // Collapse whitespace runs.
    let mut collapsed = String::with_capacity(unescaped.len());
    let mut last_ws = false;
    for c in unescaped.chars() {
        if c.is_whitespace() {
            if !last_ws {
                collapsed.push(' ');
            }
            last_ws = true;
        } else {
            collapsed.push(c);
            last_ws = false;
        }
    }
    collapsed.trim().to_string()
}

/// Parse DuckDuckGo HTML results (`result__a` anchors + `result__snippet`).
/// Pure and defensive: malformed markup yields fewer results, never invented ones.
pub fn parse_search_results(html: &str, max: usize) -> Vec<SearchResult> {
    let mut out: Vec<SearchResult> = Vec::new();
    let mut rest = html;
    while out.len() < max {
        let Some(a) = rest.find("result__a") else { break };
        // href may precede or follow the class within the same tag:
        // search the whole enclosing <a ...> segment.
        let tag_start = rest[..a].rfind('<').unwrap_or(a);
        let Some(gt_rel) = rest[tag_start..].find('>') else { break };
        let gt = tag_start + gt_rel;
        let tag = &rest[tag_start..gt];
        let Some(href_at) = tag.find("href=") else {
            rest = &rest[a + 9..];
            continue;
        };
        let after_href = &tag[href_at + 5..];
        let quote = after_href.chars().next().unwrap_or('"');
        if quote != '"' && quote != '\'' {
            rest = &rest[a + 9..];
            continue;
        }
        let Some(endq) = after_href[1..].find(quote) else { break };
        let raw_url = &after_href[1..1 + endq];
        let after_url = &rest[gt + 1..];
        let Some(lt) = after_url.find('<') else { break };
        let title = html_to_text(&after_url[..lt]);
        // Resolve DDG redirect wrapper (?uddg=<url>).
        let url = resolve_ddg_url(&html_unescape(raw_url));
        // Snippet: next result__snippet span within the following chunk.
        let chunk_end = after_url[lt..]
            .find("result__a")
            .map(|p| lt + p)
            .unwrap_or(after_url.len());
        let chunk = &after_url[..chunk_end.min(after_url.len())];
        let snippet = match chunk.find("result__snippet") {
            Some(s) => {
                let seg = &chunk[s..];
                match (seg.find('>'), seg.find('<')) {
                    (Some(g), Some(l)) if l > g => html_to_text(&seg[g + 1..l]),
                    _ => String::new(),
                }
            }
            None => String::new(),
        };
        if !url.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
            out.push(SearchResult { title, url, snippet });
        }
        rest = &after_url[lt..];
    }
    out
}

fn resolve_ddg_url(raw: &str) -> String {
    if let Some(i) = raw.find("uddg=") {
        let enc = &raw[i + 5..];
        let enc = enc.split('&').next().unwrap_or(enc);
        // Percent-decode (best effort).
        let bytes: Vec<u8> = enc.bytes().collect();
        let mut decoded: Vec<u8> = Vec::new();
        let mut j = 0;
        while j < bytes.len() {
            if bytes[j] == b'%' && j + 2 < bytes.len() {
                let hex = std::str::from_utf8(&bytes[j + 1..j + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    decoded.push(v);
                    j += 3;
                    continue;
                }
            }
            decoded.push(if bytes[j] == b'+' { b' ' } else { bytes[j] });
            j += 1;
        }
        return String::from_utf8_lossy(&decoded).into_owned();
    }
    raw.to_string()
}

/// Search via the guarded client. `allowlist` is unioned with the search
/// backend hosts; the query travels as a path component of an https URL.
pub fn search(query: &str, allowlist: &[String], max: usize) -> Result<Vec<SearchResult>, WebError> {
    let mut hosts: Vec<String> = vec![
        "html.duckduckgo.com".to_string(),
        "duckduckgo.com".to_string(),
    ];
    for h in allowlist {
        if !hosts.contains(h) {
            hosts.push(h.clone());
        }
    }
    let url = format!(
        "https://html.duckduckgo.com/html/?q={}",
        urlencode_query(query)
    );
    let resp = fetch_url(&url, &hosts)?;
    if resp.status >= 400 {
        return Err(WebError::Http(format!("search backend status {}", resp.status)));
    }
    Ok(parse_search_results(&resp.body, max.max(1).min(10)))
}

/// Markdown links `[text](url)` in `text` whose URL is not in `fetched`
/// (exact-trimmed match). The /deep grounding discipline: a cited source
/// the agent never fetched is reported, never silently trusted.
pub fn ungrounded_citations(text: &str, fetched: &[String]) -> Vec<String> {
    let mut bad: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("](") {
        let after = &rest[open + 2..];
        let Some(close) = after.find(')') else { break };
        let url = after[..close].trim().trim_matches(|c| c == '<' || c == '>');
        if (url.starts_with("http://") || url.starts_with("https://"))
            && !fetched.iter().any(|f| f.trim() == url)
            && !bad.iter().any(|b| b == url)
        {
            bad.push(url.to_string());
        }
        rest = &after[close..];
    }
    bad
}

/// Procedure prompt behind `/deep`: multi-search, fetch primary sources,
/// synthesize with exact-URL citations the grounding checker can verify.
pub fn deep_research_prompt(task: &str) -> String {
    format!(
        "Deep research task. Work in this order:\n\
         1) DECOMPOSE into 2-5 distinct search queries covering different facets.\n\
         2) web_search each query (max_results 5); pick primary/authoritative sources, not aggregators.\n\
         3) web_fetch the pages you will actually rely on (respect their text; note fetch failures as gaps).\n\
         4) SYNTHESIZE with citations: every borrowed claim carries a Markdown link \
         [title](exact-url-copied-from-the-fetch-result) to a page YOU fetched. \
         Never cite a URL from a search-result list you did not fetch, and never invent URLs.\n\
         5) Separate 'Sourced' claims from your own 'Inference' explicitly. End with a \
         'Sources' list (only fetched URLs) and a 'Gaps' line naming what you could not verify.\n\nTASK: {task}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    #[test]
    fn search_parse_html_text_and_citations() {
        let html = r#"<div class="result"><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fspec&rut=abc">The &amp; Spec</a><a class="result__snippet">A snippet &lt;here&gt;</a></div>
        <div class="result"><a href='https://rust-lang.org/book' class="result__a">The Book</a><span class="result__snippet">Learn Rust</span></div>"#;
        let res = parse_search_results(html, 5);
        assert_eq!(res.len(), 2, "{res:?}");
        assert_eq!(res[0].title, "The & Spec");
        assert_eq!(res[0].url, "https://example.com/spec", "uddg redirect unwrapped");
        assert!(res[0].snippet.contains("A snippet"), "{}", res[0].snippet);
        assert_eq!(res[1].url, "https://rust-lang.org/book");

        let text = html_to_text("<style>x{}</style><p>Hello <b>World</b></p><script>evil()</script> <p>Again</p>");
        assert_eq!(text, "Hello World Again", "{text}");

        assert_eq!(urlencode_query("a b&c/d?e"), "a+b%26c%2Fd%3Fe");

        let fetched = vec!["https://example.com/spec".to_string()];
        let bad = ungrounded_citations(
            "See [spec](https://example.com/spec) and [ghost](https://nope.example/x) and again [g2](https://nope.example/x).",
            &fetched,
        );
        assert_eq!(bad, vec!["https://nope.example/x".to_string()], "deduped ungrounded only");
        assert!(deep_research_prompt("t").contains("TASK: t"));
    }

    #[test]
    fn ssrf_guard_blocks_private_metadata_and_non_http_schemes() {
        let allow = vec![
            "example.com".to_string(),
            "*.example.org".to_string(),
            "127.0.0.1".to_string(),
            "169.254.169.254".to_string(),
            "169.254.170.2".to_string(),
            "10.0.0.1".to_string(),
            "172.16.1.1".to_string(),
            "192.168.1.1".to_string(),
            "100.64.0.1".to_string(),
            "metadata.google.internal".to_string(),
            "localhost".to_string(),
            "::1".to_string(),
            "fe80::1".to_string(),
            "fc00::1".to_string(),
            "::ffff:127.0.0.1".to_string(),
            "::ffff:169.254.169.254".to_string(),
        ];
        let denied = [
            "file:///etc/passwd",
            "ftp://example.com/x",
            "gopher://example.com/",
            "http://user:pass@example.com/",
            "http://example.com:0/",
            "http://127.0.0.1/",
            "http://127.0.0.1:8080/x",
            "http://169.254.169.254/latest/meta-data/iam/",
            "http://169.254.170.2/v2/credentials",
            "http://10.0.0.1/",
            "http://172.16.1.1/",
            "http://192.168.1.1/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:169.254.169.254]/",
            "http://metadata.google.internal/computeMetadata/v1/",
            "http://localhost/",
            "http://example.com@evil.com/",
            "http://example.com\\@evil.com/",
        ];
        for url in denied {
            let err = validate_url_no_dns(url, &allow).expect_err(&format!("must deny {url}"));
            assert!(
                matches!(err, WebError::InvalidUrl(_) | WebError::Ssrf(_)),
                "{url}: {err:?}"
            );
            // Without an allowlist entry the request is also refused
            // (default-deny), never allowed to proceed.
            assert!(validate_url_no_dns(url, &[]).is_err(), "{url}");
        }
        // Allowlist enforcement: non-allowlisted public host denied.
        let err = validate_url_no_dns("https://evil.com/x", &allow).unwrap_err();
        assert!(matches!(err, WebError::NotAllowed(_)), "{err:?}");
        let empty: Vec<String> = Vec::new();
        assert!(matches!(
            validate_url_no_dns("https://example.com/", &empty),
            Err(WebError::NotAllowed(_))
        ));
        // Allowlisted public host/literals pass static validation.
        let ok = validate_url_no_dns("https://example.com/a?b=1#frag", &allow).unwrap();
        assert_eq!(ok.host, "example.com");
        assert_eq!(ok.path, "/a?b=1");
        assert_eq!(ok.port, 443);
        let ok = validate_url_no_dns("https://api.example.org:8443/x", &allow).unwrap();
        assert_eq!(ok.port, 8443);
        let ok = validate_url_no_dns("http://93.184.216.34/", &["93.184.216.34".into()]).unwrap();
        assert_eq!(ok.host, "93.184.216.34");
    }

    #[test]
    fn ip_classification_covers_special_ranges() {
        let public_v4 = [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
        ];
        for s in public_v4 {
            assert!(ip_is_public(s.parse().unwrap()), "{s} should be public");
        }
        let private_v4 = [
            "0.0.0.0",
            "0.1.2.3",
            "10.1.2.3",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.0.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
        ];
        for s in private_v4 {
            assert!(!ip_is_public(s.parse().unwrap()), "{s} must be blocked");
        }
        let public_v6 = ["2606:4700:4700::1111", "2001:4860:4860::8888"];
        for s in public_v6 {
            assert!(ip_is_public(s.parse().unwrap()), "{s} should be public");
        }
        let private_v6 = [
            "::",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "2001:db8::1",
            "2002:7f00:1::",
        ];
        for s in private_v6 {
            assert!(!ip_is_public(s.parse().unwrap()), "{s} must be blocked");
        }
    }

    #[test]
    fn redirect_reference_resolution_is_relative_and_guarded() {
        let base = parse_url("https://example.com/a/b?x=1").unwrap();
        assert_eq!(
            resolve_reference(&base, "/c").unwrap().full(),
            "https://example.com/c"
        );
        assert_eq!(
            resolve_reference(&base, "d?y=2").unwrap().full(),
            "https://example.com/a/d?y=2"
        );
        assert_eq!(
            resolve_reference(&base, "//other.example.org/z").unwrap().full(),
            "https://other.example.org/z"
        );
        let abs = resolve_reference(&base, "http://169.254.169.254/latest").unwrap();
        assert_eq!(abs.host, "169.254.169.254");
        let err = validate_url_no_dns(&abs.full(), &["169.254.169.254".to_string()]).unwrap_err();
        assert!(matches!(err, WebError::Ssrf(_)), "{err:?}");
        assert!(matches!(
            resolve_reference(&base, "mailto:x@y").unwrap_err(),
            WebError::InvalidUrl(_)
        ));
    }

    #[test]
    fn robots_parser_honors_agents_longest_match_and_wildcards() {
        let txt = "\
# comment
User-agent: googlebot
Disallow: /

User-agent: *
Disallow: /private/
Allow: /private/public/
Disallow: /*.pdf$
Crawl-delay: 5

User-agent: autobuild
Disallow: /secret
Allow: /secret/public
";
        let rules = parse_robots(txt, "autobuild");
        assert_eq!(rules.crawl_delay, Some(5));
        // Specific group takes precedence over wildcard group for autobuild.
        assert!(!rules.is_allowed("/secret/page"));
        assert!(rules.is_allowed("/secret/public"));
        assert!(rules.is_allowed("/anything"));
        let wildcard = parse_robots(txt, "somebot");
        assert!(!wildcard.is_allowed("/private/x"));
        assert!(wildcard.is_allowed("/private/public/x"));
        assert!(!wildcard.is_allowed("/files/doc.pdf"));
        assert!(wildcard.is_allowed("/files/doc.pdf?download=1"));
        assert!(wildcard.is_allowed("/public"));
        let dis = RobotsRules::disallow_all();
        assert!(!dis.is_allowed("/"));
        let empty = parse_robots("User-agent: *\nDisallow:\n", "autobuild");
        assert!(empty.is_allowed("/anything"));
        let wild = parse_robots("User-agent: *\nDisallow: /tmp/*/cache\n", "autobuild");
        assert!(!wild.is_allowed("/tmp/a/cache/x"));
        assert!(wild.is_allowed("/tmp/a/other"));
    }

    #[test]
    fn allowlist_matching_mirrors_policy_semantics() {
        let allow = vec![
            "example.com".to_string(),
            "*.example.org".to_string(),
            ".example.net".to_string(),
            "*".to_string(),
        ];
        assert!(host_allowlisted("example.com", &allow));
        assert!(host_allowlisted("api.example.org", &allow));
        assert!(host_allowlisted("example.org", &allow));
        assert!(host_allowlisted("example.net", &allow));
        assert!(host_allowlisted("x.example.net", &allow));
        let narrow = vec!["*.example.org".to_string()];
        assert!(!host_allowlisted("example.com", &narrow));
        assert!(!host_allowlisted("badexample.org", &narrow));
        assert!(!host_allowlisted("", &narrow));
    }

    #[cfg(feature = "http")]
    fn spawn_test_server() -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>, std::thread::JoinHandle<()>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let hits2 = hits.clone();
        let handle = std::thread::spawn(move || {
            for _ in 0..32 {
                let (mut stream, _) = match listener.accept() {
                    Ok(x) => x,
                    Err(_) => break,
                };
                hits2.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let (status, headers, body) = match path {
                    "/robots.txt" => (
                        "200 OK",
                        "Content-Type: text/plain\r\n",
                        "User-agent: *\nDisallow: /private\n",
                    ),
                    "/ok" => ("200 OK", "Content-Type: text/plain\r\n", "hello world"),
                    "/private/secret" => ("200 OK", "Content-Type: text/plain\r\n", "SECRET"),
                    "/redir-ok" => ("302 Found", "Location: /ok\r\n", ""),
                    "/redir-meta" => (
                        "302 Found",
                        "Location: http://169.254.169.254/latest/meta-data/\r\n",
                        "",
                    ),
                    "/redir-private" => ("302 Found", "Location: /private/secret\r\n", ""),
                    "/loop" => ("302 Found", "Location: /loop\r\n", ""),
                    "/missing" => ("404 Not Found", "Content-Type: text/plain\r\n", "nope"),
                    _ => ("200 OK", "Content-Type: text/plain\r\n", "other"),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, hits, handle)
    }

    #[cfg(feature = "http")]
    #[test]
    fn fetch_honors_robots_redirects_ssrf_and_size_limits() {
        let (port, _hits, _handle) = spawn_test_server();
        let allow = vec!["127.0.0.1".to_string()];
        let mut client = WebClient::new(allow.clone())
            .allow_loopback_for_tests()
            .with_timeout(Duration::from_secs(5))
            .with_max_bytes(64);
        let base = format!("http://127.0.0.1:{port}");
        // Normal fetch.
        let r = client.fetch(&format!("{base}/ok")).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, "hello world");
        assert!(!r.truncated);
        // Robots disallow.
        let err = client.fetch(&format!("{base}/private/secret")).unwrap_err();
        assert!(matches!(err, WebError::RobotsDisallowed(_)), "{err:?}");
        // Redirect to an allowed path is followed and robots-checked.
        let r = client.fetch(&format!("{base}/redir-ok")).unwrap();
        assert_eq!(r.final_url, format!("{base}/ok"));
        assert_eq!(r.body, "hello world");
        let err = client.fetch(&format!("{base}/redir-private")).unwrap_err();
        assert!(matches!(err, WebError::RobotsDisallowed(_)), "{err:?}");
        // Redirect to metadata is refused before connecting (either by
        // the allowlist or the SSRF guard).
        let err = client.fetch(&format!("{base}/redir-meta")).unwrap_err();
        assert!(
            matches!(err, WebError::Ssrf(_) | WebError::NotAllowed(_)),
            "{err:?}"
        );
        // Redirect loop is bounded.
        let mut limited = WebClient::new(allow.clone())
            .allow_loopback_for_tests()
            .with_max_redirects(2);
        let err = limited.fetch(&format!("{base}/loop")).unwrap_err();
        assert!(matches!(err, WebError::TooManyRedirects), "{err:?}");
        // Non-public host refused even if allowlisted.
        let mut prod = WebClient::new(allow.clone());
        let err = prod.fetch(&format!("{base}/ok")).unwrap_err();
        assert!(matches!(err, WebError::Ssrf(_)), "{err:?}");
        // 404 is a response, not a transport error.
        let r = client.fetch(&format!("{base}/missing")).unwrap();
        assert_eq!(r.status, 404);
        assert_eq!(r.body, "nope");
        // Respect robots=false bypasses robots check.
        let mut norobots = WebClient::new(allow)
            .allow_loopback_for_tests()
            .with_respect_robots(false);
        let r = norobots.fetch(&format!("{base}/private/secret")).unwrap();
        assert_eq!(r.body, "SECRET");
        // Body truncation.
        let mut small = WebClient::new(vec!["127.0.0.1".to_string()])
            .allow_loopback_for_tests()
            .with_respect_robots(false)
            .with_max_bytes(4);
        let r = small.fetch(&format!("{base}/ok")).unwrap();
        assert_eq!(r.body.len(), 4);
        assert!(r.truncated);
    }
}
