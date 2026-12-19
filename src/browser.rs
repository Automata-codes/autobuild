//! Headless browser verification: load a page in a disposable browser
//! profile, assert on the rendered DOM (not static HTML), and capture a
//! PNG screenshot as evidence.
//!
//! Chrome/Chromium is driven in `--headless=new` mode with an ephemeral
//! `--user-data-dir` that is removed afterwards. Every URL passes the
//! same URL/SSRF guard as the guarded web client: only http(s), no
//! embedded credentials, loopback/private/metadata destinations blocked
//! unless a test/operator explicitly opts in (or a host is allowlisted).

use crate::web::{self, ParsedUrl, WebError};
use crate::vault;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const MAX_DOM_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserError {
    NotFound,
    InvalidUrl(String),
    UrlBlocked(String),
    Io(String),
    Timeout(Duration),
    Exit {
        status: Option<i32>,
        stderr: String,
    },
    AssertionFailed(String),
    InvalidOutput(String),
}

impl std::fmt::Display for BrowserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BrowserError::NotFound => write!(
                f,
                "no headless browser found (set AUTOBUILD_CHROME or install google-chrome/chromium)"
            ),
            BrowserError::InvalidUrl(m) => write!(f, "invalid browser url: {}", vault::redact(m)),
            BrowserError::UrlBlocked(m) => {
                write!(f, "browser url blocked by guard: {}", vault::redact(m))
            }
            BrowserError::Io(m) => write!(f, "browser io error: {}", vault::redact(m)),
            BrowserError::Timeout(d) => {
                write!(f, "browser timed out after {} ms", d.as_millis())
            }
            BrowserError::Exit { status, stderr } => write!(
                f,
                "browser exited with status {:?}: {}",
                status,
                vault::redact(stderr.trim())
            ),
            BrowserError::AssertionFailed(m) => {
                write!(f, "page assertion failed: {}", vault::redact(m))
            }
            BrowserError::InvalidOutput(m) => {
                write!(f, "invalid browser output: {}", vault::redact(m))
            }
        }
    }
}

impl std::error::Error for BrowserError {}

impl From<WebError> for BrowserError {
    fn from(e: WebError) -> Self {
        match e {
            WebError::InvalidUrl(m) => BrowserError::InvalidUrl(m),
            other => BrowserError::UrlBlocked(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screenshot {
    pub path: PathBuf,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageEvidence {
    pub url: String,
    pub title: Option<String>,
    pub dom_bytes: usize,
    pub assertions: Vec<String>,
    pub screenshot: Option<Screenshot>,
}

impl PageEvidence {
    pub fn to_json(&self) -> crate::json::Json {
        use crate::json::Json;
        let mut o = Json::object();
        o.insert("url", Json::str(vault::redact(&self.url)));
        if let Some(t) = &self.title {
            o.insert("title", Json::str(vault::redact(t)));
        }
        o.insert("dom_bytes", Json::num(self.dom_bytes as u64));
        let checks_vec: Vec<Json> = self
            .assertions
            .iter()
            .map(|a| {
                let mut c = Json::object();
                c.insert("assertion", Json::str(vault::redact(a)));
                c.insert("passed", Json::bool(true));
                c
            })
            .collect();
        o.insert("assertions", Json::Array(checks_vec));
        if let Some(s) = &self.screenshot {
            let mut sc = Json::object();
            sc.insert("path", Json::str(s.path.to_string_lossy().as_ref()));
            sc.insert("bytes", Json::num(s.bytes));
            sc.insert("width", Json::num(s.width as u64));
            sc.insert("height", Json::num(s.height as u64));
            sc.insert("format", Json::str("png"));
            o.insert("screenshot", sc);
        }
        o
    }
}

pub struct Browser {
    binary: PathBuf,
    timeout: Duration,
    window: (u32, u32),
    virtual_time_ms: u64,
    allow_loopback: bool,
    allowlist: Vec<String>,
}

impl Browser {
    /// Locate a Chrome/Chromium binary via `AUTOBUILD_CHROME`, `CHROME_BIN`,
    /// or common names on `PATH`.
    pub fn detect() -> Option<Self> {
        for var in ["AUTOBUILD_CHROME", "CHROME_BIN"] {
            if let Ok(v) = std::env::var(var) {
                let p = PathBuf::from(v.trim());
                if is_executable(&p) {
                    return Some(Self::with_binary(p));
                }
            }
        }
        let path = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path) {
            for name in [
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
                "chrome",
            ] {
                let candidate = dir.join(name);
                if is_executable(&candidate) {
                    return Some(Self::with_binary(candidate));
                }
            }
        }
        None
    }

    pub fn with_binary(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            timeout: Duration::from_secs(30),
            window: (1280, 800),
            virtual_time_ms: 2000,
            allow_loopback: false,
            allowlist: Vec::new(),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.max(Duration::from_millis(500));
        self
    }

    pub fn with_window(mut self, width: u32, height: u32) -> Self {
        self.window = (width.max(64), height.max(64));
        self
    }

    pub fn with_virtual_time(mut self, ms: u64) -> Self {
        self.virtual_time_ms = ms.min(60_000);
        self
    }

    /// Allow loopback destinations (for local dev servers and tests).
    pub fn with_allow_loopback(mut self, allow: bool) -> Self {
        self.allow_loopback = allow;
        self
    }

    pub fn with_allowlist(mut self, hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.allowlist = hosts.into_iter().map(Into::into).collect();
        self
    }

    pub fn binary(&self) -> &Path {
        &self.binary
    }

    fn validate_url(&self, url: &str) -> Result<ParsedUrl, BrowserError> {
        let parsed = web::parse_url(url)?;
        if !self.allowlist.is_empty() && !web::host_allowlisted(&parsed.host, &self.allowlist) {
            return Err(BrowserError::UrlBlocked(format!(
                "host not allowlisted: {}",
                parsed.host
            )));
        }
        if self.allow_loopback && matches!(parsed.host.as_str(), "127.0.0.1" | "localhost" | "::1")
        {
            return Ok(parsed);
        }
        if let Ok(ip) = parsed.host.parse::<std::net::IpAddr>() {
            if !web::ip_is_public(ip) {
                return Err(BrowserError::UrlBlocked(format!(
                    "non-public destination {}",
                    parsed.host
                )));
            }
            return Ok(parsed);
        }
        if parsed.host == "localhost"
            || parsed.host.ends_with(".localhost")
            || parsed.host.ends_with(".local")
            || parsed.host.ends_with(".internal")
        {
            return Err(BrowserError::UrlBlocked(format!(
                "local/metadata hostname refused: {}",
                parsed.host
            )));
        }
        // Resolve hostnames so a public-looking name pointing at a
        // private address is refused before the browser connects.
        if let Err(WebError::Ssrf(m)) = web::resolve_public_host(&parsed.host, parsed.port) {
            return Err(BrowserError::UrlBlocked(m));
        }
        Ok(parsed)
    }

    fn run_chrome(&self, args: &[String]) -> Result<(Vec<u8>, String), BrowserError> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("LC_ALL", "C");
        vault::scrub_command_env(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                BrowserError::NotFound
            } else {
                BrowserError::Io(e.to_string())
            }
        })?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| BrowserError::Io("stdout unavailable".into()))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| BrowserError::Io("stderr unavailable".into()))?;
        let out_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if buf.len() < MAX_DOM_BYTES + 1 {
                            let room = MAX_DOM_BYTES + 1 - buf.len();
                            buf.extend_from_slice(&chunk[..n.min(room)]);
                        }
                        // Keep draining so the child never blocks on a
                        // full pipe.
                    }
                }
            }
            buf
        });
        let err_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match stderr.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if buf.len() < MAX_STDERR_BYTES {
                            let room = MAX_STDERR_BYTES - buf.len();
                            buf.extend_from_slice(&chunk[..n.min(room)]);
                        }
                    }
                }
            }
            String::from_utf8_lossy(&buf).into_owned()
        });
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_handle.join();
                        let _ = err_handle.join();
                        return Err(BrowserError::Timeout(self.timeout));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err(BrowserError::Io(e.to_string()));
                }
            }
        };
        let out = out_handle.join().unwrap_or_default();
        let err = err_handle.join().unwrap_or_default();
        if !status.success() {
            return Err(BrowserError::Exit {
                status: status.code(),
                stderr: vault::redact(&err),
            });
        }
        Ok((out, err))
    }

    fn base_args(&self, profile: &Path) -> Vec<String> {
        vec![
            "--headless=new".into(),
            "--disable-gpu".into(),
            "--no-sandbox".into(),
            "--disable-dev-shm-usage".into(),
            "--hide-scrollbars".into(),
            "--no-first-run".into(),
            "--no-default-browser-check".into(),
            "--disable-extensions".into(),
            "--disable-background-networking".into(),
            "--disable-sync".into(),
            "--metrics-recording-only".into(),
            format!("--user-data-dir={}", profile.display()),
            format!("--window-size={},{}", self.window.0, self.window.1),
            format!("--virtual-time-budget={}", self.virtual_time_ms),
        ]
    }

    fn temp_profile(&self) -> Result<PathBuf, BrowserError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ab-browser-profile-{}-{}-{}",
            std::process::id(),
            n,
            crate::events::now_unix_ms()
        ));
        std::fs::create_dir_all(&dir)
            .map_err(|e| BrowserError::Io(format!("create profile: {e}")))?;
        Ok(dir)
    }

    /// Render the page and return the post-JavaScript DOM.
    pub fn dump_dom(&self, url: &str) -> Result<String, BrowserError> {
        let parsed = self.validate_url(url)?;
        let profile = self.temp_profile()?;
        let mut args = self.base_args(&profile);
        args.push("--dump-dom".into());
        args.push(parsed.full());
        let result = self.run_chrome(&args);
        let _ = std::fs::remove_dir_all(&profile);
        let (out, _err) = result?;
        if out.len() > MAX_DOM_BYTES {
            return Err(BrowserError::InvalidOutput(format!(
                "rendered DOM exceeded {} bytes",
                MAX_DOM_BYTES
            )));
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Capture a PNG screenshot to `out_path`.
    pub fn screenshot(&self, url: &str, out_path: &Path) -> Result<Screenshot, BrowserError> {
        let parsed = self.validate_url(url)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| BrowserError::Io(format!("create screenshot dir: {e}")))?;
        }
        let _ = std::fs::remove_file(out_path);
        let profile = self.temp_profile()?;
        let mut args = self.base_args(&profile);
        args.push(format!("--screenshot={}", out_path.display()));
        args.push(parsed.full());
        let result = self.run_chrome(&args);
        let _ = std::fs::remove_dir_all(&profile);
        let _ = result?;
        let data = std::fs::read(out_path)
            .map_err(|e| BrowserError::InvalidOutput(format!("screenshot missing: {e}")))?;
        let (width, height) = verify_png(&data)?;
        Ok(Screenshot {
            path: out_path.to_path_buf(),
            bytes: data.len() as u64,
            width,
            height,
        })
    }

    /// Load the page, assert on the rendered DOM, and write a screenshot
    /// under `workspace/.autobuild/screenshots/<name>.png` (or `at` when
    /// given). All assertions must pass; evidence records each one.
    pub fn load_and_assert(
        &self,
        url: &str,
        must_contain: &[&str],
        workspace: &Path,
    ) -> Result<PageEvidence, BrowserError> {
        let dom = self.dump_dom(url)?;
        let mut assertions = Vec::new();
        for needle in must_contain {
            if !dom.contains(needle) {
                return Err(BrowserError::AssertionFailed(format!(
                    "rendered DOM does not contain {:?}",
                    needle
                )));
            }
            assertions.push(format!("dom_contains:{needle}"));
        }
        let title = extract_title(&dom);
        let slug = sanitize_slug(url);
        let shot_path = workspace
            .join(".autobuild")
            .join("screenshots")
            .join(format!("{slug}.png"));
        let shot = self.screenshot(url, &shot_path)?;
        Ok(PageEvidence {
            url: url.to_string(),
            title,
            dom_bytes: dom.len(),
            assertions,
            screenshot: Some(shot),
        })
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn verify_png(data: &[u8]) -> Result<(u32, u32), BrowserError> {
    if data.len() < 33 || &data[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(BrowserError::InvalidOutput(
            "screenshot is not a PNG".into(),
        ));
    }
    if &data[12..16] != b"IHDR" {
        return Err(BrowserError::InvalidOutput(
            "PNG missing IHDR chunk".into(),
        ));
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    if width == 0 || height == 0 || width > 20_000 || height > 20_000 {
        return Err(BrowserError::InvalidOutput(format!(
            "implausible PNG dimensions {width}x{height}"
        )));
    }
    Ok((width, height))
}

fn extract_title(dom: &str) -> Option<String> {
    let lower = dom.to_ascii_lowercase();
    let start = lower.find("<title>")? + "<title>".len();
    let end_rel = lower[start..].find("</title>")?;
    let t = dom[start..start + end_rel].trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn sanitize_slug(url: &str) -> String {
    let mut out = String::new();
    for c in url.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "page".to_string()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;

    fn tmp(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ab-browser-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn serve_once(body: &'static str) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for _ in 0..16 {
                let (mut stream, _) = match listener.accept() {
                    Ok(x) => x,
                    Err(_) => break,
                };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, handle)
    }

    const PAGE: &str = "<!doctype html><html><head><title>Autobuild Dogfood</title></head><body><h1 id=\"title\">Browser check</h1><div id=\"out\">loading</div><script>document.getElementById('out').textContent='rendered-ok-42';</script></body></html>";

    #[test]
    fn url_guard_blocks_file_and_metadata_before_launch() {
        let b = Browser::with_binary("/nonexistent/chrome");
        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/x",
            "http://169.254.169.254/latest/meta-data/",
            "http://127.0.0.1:8080/x",
            "http://localhost/x",
            "http://metadata.google.internal/",
        ] {
            let err = b.dump_dom(bad).unwrap_err();
            assert!(
                matches!(
                    err,
                    BrowserError::InvalidUrl(_) | BrowserError::UrlBlocked(_)
                ),
                "{bad}: {err:?}"
            );
        }
        // Allowlisted host that resolves/sits on loopback still refused
        // unless explicit loopback opt-in.
        let b2 = Browser::with_binary("/nonexistent/chrome").with_allowlist(["127.0.0.1"]);
        assert!(matches!(
            b2.dump_dom("http://127.0.0.1:1/x").unwrap_err(),
            BrowserError::UrlBlocked(_)
        ));
        // Explicit loopback opt-in permits the URL (fails later at spawn,
        // proving the guard allowed it).
        let b3 = Browser::with_binary("/nonexistent/chrome").with_allow_loopback(true);
        assert!(matches!(
            b3.dump_dom("http://127.0.0.1:1/x").unwrap_err(),
            BrowserError::Io(_) | BrowserError::NotFound
        ));
    }

    #[test]
    fn headless_load_assert_and_screenshot_dogfood() {
        let Some(browser) = Browser::detect() else {
            eprintln!("skipping browser dogfood: no Chrome/Chromium in environment");
            return;
        };
        let ws = tmp("dogfood");
        let (port, handle) = serve_once(PAGE);
        let url = format!("http://127.0.0.1:{port}/");
        let browser = browser
            .with_allow_loopback(true)
            .with_timeout(Duration::from_secs(90))
            .with_window(640, 480);

        // JS-rendered content appears in dump_dom.
        let dom = browser.dump_dom(&url).expect("dump_dom");
        assert!(dom.contains("rendered-ok-42"), "dom: {dom}");
        assert!(dom.contains("<title>Autobuild Dogfood</title>"), "dom: {dom}");

        // Full evidence flow: assertions + PNG screenshot.
        let ev = browser
            .load_and_assert(&url, &["rendered-ok-42", "Browser check"], &ws)
            .expect("load_and_assert");
        assert_eq!(ev.title.as_deref(), Some("Autobuild Dogfood"));
        assert_eq!(ev.assertions.len(), 2);
        let shot = ev.screenshot.as_ref().expect("screenshot");
        assert!(shot.bytes > 100, "{shot:?}");
        assert_eq!((shot.width, shot.height), (640, 480));
        let data = std::fs::read(&shot.path).unwrap();
        assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n");
        assert!(shot.path.starts_with(ws.join(".autobuild").join("screenshots")));
        let json = ev.to_json().to_string_compact();
        assert!(json.contains("\"screenshot\""), "{json}");
        assert!(json.contains("\"dom_contains:rendered-ok-42\""), "{json}");

        // A missing assertion fails with a clear error and no evidence.
        let err = browser
            .load_and_assert(&url, &["not-on-page"], &ws)
            .unwrap_err();
        assert!(matches!(err, BrowserError::AssertionFailed(_)), "{err:?}");

        // Raw screenshot verification rejects a non-PNG file.
        let bogus = ws.join("not.png");
        std::fs::write(&bogus, b"not a png at all, definitely not a png").unwrap();
        let err = verify_png(&std::fs::read(&bogus).unwrap()).unwrap_err();
        assert!(matches!(err, BrowserError::InvalidOutput(_)));

        // The serve loop stays blocked on accept by design; drop the
        // listener by ending the thread's scope instead of joining it.
        drop(handle);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn small_helpers_cover_title_slug_and_png_validation() {
        assert_eq!(
            extract_title("<html><TITLE>Hello world</TITLE></html>"),
            Some("Hello world".to_string())
        );
        assert_eq!(extract_title("<html><title>  </title></html>"), None);
        assert_eq!(extract_title("<html></html>"), None);
        assert_eq!(sanitize_slug("https://example.com/a/b?c=1"), "https-example-com-a-b-c-1");
        assert_eq!(sanitize_slug("///"), "page");
        // Too-short header.
        assert!(verify_png(b"short").is_err());
        // Valid signature but missing IHDR.
        let mut fake = vec![0u8; 40];
        fake[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        assert!(verify_png(&fake).is_err());
        // IHDR with zero dimensions rejected.
        let mut zero = fake.clone();
        zero[12..16].copy_from_slice(b"IHDR");
        assert!(verify_png(&zero).is_err());
        let mut good = zero.clone();
        good[16..20].copy_from_slice(&100u32.to_be_bytes());
        good[20..24].copy_from_slice(&50u32.to_be_bytes());
        assert_eq!(verify_png(&good).unwrap(), (100, 50));
        // Secret-looking text in error strings is redacted.
        let err = BrowserError::Exit {
            status: Some(1),
            stderr: "token ghp_abcdefghijklmnopqrstuvwxyz123456".into(),
        };
        let msg = err.to_string();
        assert!(msg.contains("[REDACTED:"), "{msg}");
        assert!(!msg.contains("ghp_abcdefghijklmnopqrstuvwxyz123456"));
    }
}
