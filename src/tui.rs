//! Terminal frame rendering (pure functions over strings, so the layout
//! is unit-testable without a TTY). The v0.2 TUI draws a steel-gray box:
//! title bar, body, status bar. A full ratatui screen is a later slice;
//! this frame already gives the product its pro silhouette in any shell.

/// Terminal cell width of one char (0 for combining marks, 2 for
/// East-Asian wide/fullwidth and emoji ranges, else 1). Char-count
/// padding made CJK lines overflow the frame box.
fn char_width(c: char) -> usize {
    let cp = c as u32;
    if (0x0300..=0x036F).contains(&cp) {
        0
    } else if (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0x9FFF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
        || (0x20000..=0x3FFFD).contains(&cp)
    {
        2
    } else {
        1
    }
}

pub(crate) fn fit(s: &str, width: usize) -> String {
    let inner = width.saturating_sub(4); // "| " + " |"
    let mut clipped = String::new();
    let mut used = 0usize;
    let mut kept = 0usize; // non-control chars pushed
    let mut truncated = false;
    for c in s.chars() {
        // Never let content execute as terminal commands
        // inside the frame (CWE-150): drop control chars.
        if c.is_control() {
            continue;
        }
        let cw = char_width(c);
        if used + cw > inner {
            truncated = true;
            break;
        }
        clipped.push(c);
        kept += 1;
        used += cw;
    }
    if truncated {
        // Quantify the clip within the same display budget
        // (house cap-marker policy): "…(+N)" states exactly
        // how many non-control chars were dropped, popping
        // kept chars to fund the suffix. If even the shortest
        // suffix cannot fit (degenerate inner width), fall
        // back to the bare ellipsis.
        let total = s.chars().filter(|c| !c.is_control()).count();
        let mut dropped = total - kept;
        let mut suffix = format!("…(+{dropped})");
        let suffix_w = |sfx: &str| sfx.chars().map(char_width).sum::<usize>();
        while used + suffix_w(&suffix) > inner {
            match clipped.pop() {
                Some(last) => {
                    used -= char_width(last);
                    dropped += 1;
                    suffix = format!("…(+{dropped})");
                }
                None => break,
            }
        }
        let sw = suffix_w(&suffix);
        if used + sw <= inner {
            clipped.push_str(&suffix);
            used += sw;
        } else {
            while used > inner.saturating_sub(1) {
                match clipped.pop() {
                    Some(last) => used -= char_width(last),
                    None => break,
                }
            }
            clipped.push('…');
            used += 1;
        }
    }
    let pad = inner.saturating_sub(used);
    format!("| {clipped}{} |", " ".repeat(pad))
}

pub fn frame(title: &str, body: &str, status: &str, width: usize) -> String {
    // Clamp both bounds: the border allocates width-2 dashes,
    // so an unbounded width is unbounded allocation.
    let width = width.max(20).min(1000);
    let bar = format!("+{}+", "-".repeat(width - 2));
    let mut out = vec![bar.clone(), fit(title, width), fit(&"-".repeat(width - 4), width)];
    // Bound body lines (fit() bounds width only): head+tail kept,
    // middle elided with a count marker — a long summary must not
    // flood the frame with thousands of boxed lines.
    const MAX_BODY: usize = 24;
    let body_lines: Vec<&str> = body.lines().collect();
    if body_lines.len() > MAX_BODY {
        let head = MAX_BODY / 2;
        let tail = MAX_BODY - head - 1;
        let omitted = body_lines.len() - head - tail;
        for line in &body_lines[..head] {
            out.push(fit(line, width));
        }
        out.push(fit(&format!("… ({omitted} lines elided in display)"), width));
        for line in &body_lines[body_lines.len() - tail..] {
            out.push(fit(line, width));
        }
    } else {
        for line in body.lines() {
            out.push(fit(line, width));
        }
    }
    if body.is_empty() {
        out.push(fit("", width));
    }
    out.push(fit(status, width));
    out.push(bar);
    out.join("\n")
}

/// Width resolution (P1): ioctl cols win, then `$COLUMNS`, else the
/// historic 72 default (piped/tests stay byte-stable). Clamped to the
/// same sane band the frame itself enforces for display.
pub fn width_from(ioctl_cols: Option<usize>, columns_env: Option<&str>) -> usize {
    let from_ioctl = ioctl_cols.filter(|w| *w >= 20);
    let from_env = columns_env
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|w| *w >= 20);
    from_ioctl.or(from_env).unwrap_or(72).min(240)
}

#[cfg(unix)]
fn ioctl_cols() -> Option<usize> {
    // TIOCGWINSZ on stdout; any failure degrades to env/default.
    #[repr(C)]
    struct Winsize {
        ws_row: libc::c_ushort,
        ws_col: libc::c_ushort,
        ws_xpixel: libc::c_ushort,
        ws_ypixel: libc::c_ushort,
    }
    let mut ws = Winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
    let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) };
    if rc == 0 && ws.ws_col >= 20 {
        Some(ws.ws_col as usize)
    } else {
        None
    }
}

#[cfg(not(unix))]
fn ioctl_cols() -> Option<usize> {
    None
}

/// Height resolution, mirroring [`width_from`]: ioctl rows →
/// `$LINES` → 24, clamped 10..=80.
pub fn height_from(ioctl_rows: Option<usize>, lines_env: Option<&str>) -> usize {
    let from_ioctl = ioctl_rows.filter(|h| *h >= 10);
    let from_env = lines_env
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|h| *h >= 10);
    from_ioctl.or(from_env).unwrap_or(24).min(80)
}

#[cfg(unix)]
fn ioctl_rows() -> Option<usize> {
    #[repr(C)]
    struct Winsize {
        ws_row: libc::c_ushort,
        ws_col: libc::c_ushort,
        ws_xpixel: libc::c_ushort,
        ws_ypixel: libc::c_ushort,
    }
    let mut ws = Winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
    let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) };
    if rc == 0 && ws.ws_row >= 10 {
        Some(ws.ws_row as usize)
    } else {
        None
    }
}

#[cfg(not(unix))]
fn ioctl_rows() -> Option<usize> {
    None
}

/// Real terminal height for full-screen surfaces.
pub fn terminal_height() -> usize {
    height_from(ioctl_rows(), std::env::var("LINES").ok().as_deref())
}

/// Real terminal width for framed surfaces (was: hardcoded 72).
pub fn terminal_width() -> usize {
    width_from(
        ioctl_cols(),
        std::env::var("COLUMNS").ok().as_deref(),
    )
}

pub fn status_bar(provider: &str, model: &str, turns: usize) -> String {
    status_bar_with_usage(provider, model, turns, None, false)
}

/// Status bar with an accumulated-usage segment (prompt+completion
/// tokens and cost) appended when the caller has session totals —
/// the persistent at-a-glance cost surface, mirroring /usage.
/// `reasoning_dropped` (cycle 591) appends the degraded-mode
/// mark when the provider stickily dropped reasoning after
/// empty replies (cycles 587/588/590 parity).
pub fn status_bar_with_usage(
    provider: &str,
    model: &str,
    turns: usize,
    usage: Option<(u64, u64, f64)>,
    reasoning_dropped: bool,
) -> String {
    // Doctor parity (cycles 121/270-272): blank models render
    // "(empty)", blank providers "(default)" (factory http),
    // and unknown provider names are marked instead of a blank
    // segment or a bare factory "error".
    let model = if model.trim().is_empty() { "(empty)" } else { model };
    let shown = if provider.trim().is_empty() {
        "(default)".to_string()
    } else {
        let normalized = crate::provider::normalize_provider_name(provider);
        if matches!(normalized.as_str(), "http" | "mock" | "") {
            normalized
        } else {
            format!("{provider} (unknown)")
        }
    };
    let base = format!("autobuild · {shown} · {model} · turns {turns}");
    let mut out = match usage {
        Some((p, c, cost)) => format!("{base} · tok {p}+{c} ${cost:.4}"),
        None => base,
    };
    if reasoning_dropped {
        out.push_str(" · reasoning dropped");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_width_range_boundaries_pin_net() {
        // char_width boundary pins (cycle 766): fit/frame
        // were differentially fuzzed at cycle 666, but the
        // hand-rolled range table itself had no literal
        // pins - a table edit silently reflows every frame.
        // Pinned at both edges of every range plus the
        // documented quirks (only U+0300..036F combining
        // is zero-width, controls measure 1 here and are
        // dropped by fit instead, Yi/halfwidth/ZWJ are 1).
        let cases: &[(char, usize)] = &[
            ('a', 1), (' ', 1), ('\n', 1), ('\u{7f}', 1), ('…', 1),
            ('\u{200d}', 1), ('\u{20d0}', 1), ('\u{fe20}', 1),
            ('\u{a000}', 1), ('\u{ff61}', 1), ('\u{1160}', 1),
            ('\u{2ff}', 1), ('\u{300}', 0), ('\u{345}', 0), ('\u{36f}', 0),
            ('\u{370}', 1),
            ('\u{10ff}', 1), ('\u{1100}', 2), ('\u{115f}', 2),
            ('\u{2e7f}', 1), ('\u{2e80}', 2), ('\u{9fff}', 2),
            ('\u{d7a3}', 2), ('\u{d7a4}', 1),
            ('\u{f900}', 2), ('\u{faff}', 2), ('\u{fb00}', 1),
            ('\u{fe6f}', 2), ('\u{fe70}', 1),
            ('\u{ff00}', 2), ('\u{ff60}', 2),
            ('\u{ffe0}', 2), ('\u{ffe6}', 2), ('\u{ffe7}', 1),
            ('\u{1f300}', 2), ('\u{1f600}', 2), ('\u{1faff}', 2),
            ('\u{1fb00}', 1),
            ('\u{20000}', 2), ('\u{3fffd}', 2), ('\u{3fffe}', 1),
        ];
        for (c, want) in cases {
            assert_eq!(char_width(*c), *want, "U+{:04X}", *c as u32);
        }
    }

    #[test]
    fn tui_fit_frame_differential_fuzz() {
        // TUI differential net (cycle 666): fit() width
        // accounting (wide/combining/control chars, suffix
        // popping to fund the quantified elision marker,
        // degenerate widths), frame() assembly (width clamp
        // 20..1000, 24-line body bound), and
        // status_bar_with_usage marks were hand-spot-checked.
        // Generated strings/widths/bodies are cross-checked
        // against reference restatements plus the invariant
        // that every framed line's display width equals the
        // clamped frame width.
        fn width_ref(c: char) -> usize {
            let cp = c as u32;
            if (0x0300..=0x036F).contains(&cp) {
                0
            } else if (0x1100..=0x115F).contains(&cp)
                || (0x2E80..=0x9FFF).contains(&cp)
                || (0xAC00..=0xD7A3).contains(&cp)
                || (0xF900..=0xFAFF).contains(&cp)
                || (0xFE30..=0xFE6F).contains(&cp)
                || (0xFF00..=0xFF60).contains(&cp)
                || (0xFFE0..=0xFFE6).contains(&cp)
                || (0x1F300..=0x1FAFF).contains(&cp)
                || (0x20000..=0x3FFFD).contains(&cp)
            {
                2
            } else {
                1
            }
        }
        fn fit_ref(s: &str, width: usize) -> String {
            let inner = width.saturating_sub(4);
            let mut clipped = String::new();
            let mut used = 0usize;
            let mut kept = 0usize;
            let mut truncated = false;
            for c in s.chars() {
                if c.is_control() {
                    continue;
                }
                let cw = width_ref(c);
                if used + cw > inner {
                    truncated = true;
                    break;
                }
                clipped.push(c);
                kept += 1;
                used += cw;
            }
            if truncated {
                let total = s.chars().filter(|c| !c.is_control()).count();
                let mut dropped = total - kept;
                let mut suffix = format!("…(+{dropped})");
                let suffix_w = |sfx: &str| sfx.chars().map(width_ref).sum::<usize>();
                while used + suffix_w(&suffix) > inner {
                    match clipped.pop() {
                        Some(last) => {
                            used -= width_ref(last);
                            dropped += 1;
                            suffix = format!("…(+{dropped})");
                        }
                        None => break,
                    }
                }
                let sw = suffix_w(&suffix);
                if used + sw <= inner {
                    clipped.push_str(&suffix);
                    used += sw;
                } else {
                    while used > inner.saturating_sub(1) {
                        match clipped.pop() {
                            Some(last) => used -= width_ref(last),
                            None => break,
                        }
                    }
                    clipped.push('…');
                    used += 1;
                }
            }
            let pad = inner.saturating_sub(used);
            format!("| {clipped}{} |", " ".repeat(pad))
        }
        fn frame_ref(title: &str, body: &str, status: &str, width: usize) -> String {
            let width = width.max(20).min(1000);
            let bar = format!("+{}+", "-".repeat(width - 2));
            let mut out = vec![
                bar.clone(),
                fit_ref(title, width),
                fit_ref(&"-".repeat(width - 4), width),
            ];
            const MAX_BODY: usize = 24;
            let body_lines: Vec<&str> = body.lines().collect();
            if body_lines.len() > MAX_BODY {
                let head = MAX_BODY / 2;
                let tail = MAX_BODY - head - 1;
                let omitted = body_lines.len() - head - tail;
                for line in &body_lines[..head] {
                    out.push(fit_ref(line, width));
                }
                out.push(fit_ref(&format!("… ({omitted} lines elided in display)"), width));
                for line in &body_lines[body_lines.len() - tail..] {
                    out.push(fit_ref(line, width));
                }
            } else {
                for line in body.lines() {
                    out.push(fit_ref(line, width));
                }
            }
            if body.is_empty() {
                out.push(fit_ref("", width));
            }
            out.push(fit_ref(status, width));
            out.push(bar);
            out.join("\n")
        }
        let mut state: u64 = 0x7475_6966_6974_6669;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool: &[char] = &[
            'a', 'B', ' ', '漢', '字', '🎉', '\u{301}', '\u{1b}', '\x07', '\t', 'é', '…', '-',
        ];
        let gen = |next: &mut dyn FnMut() -> u64, maxn: usize| -> String {
            let n = (next() % (maxn as u64 + 1)) as usize;
            (0..n).map(|_| pool[(next() as usize) % pool.len()]).collect()
        };
        let widths = [0usize, 1, 2, 3, 4, 5, 6, 7, 8, 10, 19, 20, 21, 24, 40, 72, 100];
        for _ in 0..2500 {
            let s = gen(&mut next, 80);
            let w = widths[(next() as usize) % widths.len()];
            assert_eq!(fit(&s, w), fit_ref(&s, w), "fit w={w} s={s:?}");
            assert_eq!(char_width('\u{301}'), 0);
        }
        // Frame-level: exact assembly + width invariant.
        let frame_widths = [0usize, 5, 19, 20, 21, 40, 72, 1000, 1001, 9999];
        for _ in 0..800 {
            let title = gen(&mut next, 40);
            let nlines = (next() % 60) as usize;
            let mut body = String::new();
            for i in 0..nlines {
                if i > 0 {
                    body.push('\n');
                }
                body.push_str(&gen(&mut next, 50));
            }
            if next() % 6 == 0 {
                body = String::new();
            }
            let status = gen(&mut next, 40);
            let w = frame_widths[(next() as usize) % frame_widths.len()];
            let got = frame(&title, &body, &status, w);
            assert_eq!(got, frame_ref(&title, &body, &status, w), "frame w={w}");
            let clamped = w.max(20).min(1000);
            for line in got.lines() {
                let disp: usize = line.chars().map(width_ref).sum();
                assert_eq!(disp, clamped, "line width w={w} line={line:?}");
                assert!(!line.chars().any(|c| c.is_control()), "control leaked: {line:?}");
            }
        }
        // status_bar_with_usage reference over combos.
        fn status_ref(
            provider: &str,
            model: &str,
            turns: usize,
            usage: Option<(u64, u64, f64)>,
            dropped: bool,
        ) -> String {
            let model = if model.trim().is_empty() { "(empty)" } else { model };
            let shown = if provider.trim().is_empty() {
                "(default)".to_string()
            } else {
                let normalized = provider.trim().to_ascii_lowercase();
                if matches!(normalized.as_str(), "http" | "mock" | "") {
                    normalized
                } else {
                    format!("{provider} (unknown)")
                }
            };
            let base = format!("autobuild · {shown} · {model} · turns {turns}");
            let mut out = match usage {
                Some((p, c, cost)) => format!("{base} · tok {p}+{c} ${cost:.4}"),
                None => base,
            };
            if dropped {
                out.push_str(" · reasoning dropped");
            }
            out
        }
        let providers_owned: Vec<String> = vec![
            String::new(), " ".into(), "http".into(), "HTTP".into(),
            " Http ".into(), "mock".into(), "bogus".into(), "x".repeat(50),
        ];
        let models_owned: Vec<String> = vec![
            String::new(), " ".into(), "m1".into(),
            "meta/muse-ember-1.1:free".into(), "x".repeat(80),
        ];
        let usages: [Option<(u64, u64, f64)>; 5] = [
            None,
            Some((0, 0, 0.0)),
            Some((100, 50, 0.25)),
            Some((u64::MAX, 1, 1.5)),
            Some((7, 8, f64::NAN)),
        ];
        for p in &providers_owned {
            for m in &models_owned {
                for u in usages {
                    for d in [false, true] {
                        assert_eq!(
                            status_bar_with_usage(p, m, 3, u, d),
                            status_ref(p, m, 3, u, d),
                            "status p={p:?} m={m:?} u={u:?} d={d}"
                        );
                    }
                }
            }
        }
        assert_eq!(status_bar("http", "m", 0), status_ref("http", "m", 0, None, false));
    }

    #[test]
    fn status_bar_marks_empty_model() {
        // Doctor//model mark blank models "(empty)" (cycles
        // 270-271); the TUI bar rendered a blank segment instead.
        assert_eq!(status_bar("http", "", 3), "autobuild · http · (empty) · turns 3");
        assert_eq!(status_bar("http", "   ", 0), "autobuild · http · (empty) · turns 0");
        assert_eq!(status_bar("http", "some/model", 2), "autobuild · http · some/model · turns 2");
    }

    #[test]
    fn frame_is_boxed_and_padded() {
        let f = frame("T", "hello", "ok", 20);
        let lines: Vec<&str> = f.lines().collect();
        assert!(lines[0].starts_with('+') && lines[0].ends_with('+'));
        assert!(lines.iter().all(|l| l.chars().count() == 20), "{f}");
    }

    #[test]
    fn frame_strips_terminal_control_sequences() {
        // Body/title/status text comes from file/shell/model
        // content: raw ESC/BEL bytes would execute as terminal
        // commands inside the frame (CWE-150). fit() must drop
        // control chars while keeping the printable text.
        let f = frame(
            "ti\u{1b}[2Jtle",
            "evil\u{1b}]8;;http://x\u{7}text",
            "st\u{1b}[31matus",
            40,
        );
        assert!(!f.contains('\u{1b}'), "ESC reached frame:\n{f}");
        assert!(!f.contains('\u{7}'), "BEL reached frame:\n{f}");
        assert!(f.contains("evil") && f.contains("text"), "printable text lost:\n{f}");
    }

    #[test]
    fn frame_pads_wide_chars_to_display_width() {
        // CJK chars occupy 2 terminal cells: padding by char count
        // makes the box ragged/overflowing. Width must be display
        // width, not char count.
        let f = frame("T", "你好世界 hello", "ok", 20);
        let line = f.lines().nth(3).unwrap();
        assert_eq!(line, "| 你好世界 hello   |", "{f}");
    }

    #[test]
    fn frame_marks_truncated_lines_with_ellipsis() {
        let f = frame("T", &"x".repeat(40), "ok", 20);
        let line = f.lines().nth(3).unwrap();
        assert!(line.contains('…'), "long line clipped silently:\n{f}");
        assert!(f.lines().all(|l| l.chars().count() == 20), "{f}");
    }

    #[test]
    fn frame_quantifies_truncated_line_elision() {
        // The bare ellipsis (cycle 345 predecessor) said "some
        // dropped" for both 1 char and 10,000. Quantify within
        // the same cell budget: 40 x's at width 20 (inner 16):
        // suffix "…(+30)" takes 6 cells, leaving 10 x's shown
        // and exactly 30 dropped.
        let f = frame("T", &"x".repeat(40), "ok", 20);
        let line = f.lines().nth(3).unwrap();
        assert_eq!(line, "| xxxxxxxxxx…(+30) |", "{f}");
        assert!(f.lines().all(|l| l.chars().count() == 20), "{f}");
        // Wide chars: popping for the suffix must keep the
        // cell-width invariant (chars != cells there).
        let f = frame("T", &"你".repeat(20), "ok", 20);
        let line = f.lines().nth(3).unwrap();
        assert!(line.contains("…(+15)"), "wide-char elision unquantified:\n{f}");
        let cells: usize = line.chars().map(char_width).sum();
        assert_eq!(cells, 20, "frame line cell width drifted:\n{f}");
    }

    #[test]
    fn frame_body_lines_are_bounded() {
        // fit() clips line width, but frame() rendered every body
        // line: a long summary flooded the TUI with boxed lines.
        // Body must elide its middle (head+tail, count disclosed).
        let body: Vec<String> = (0..100).map(|i| format!("line{i}")).collect();
        let f = frame("T", &body.join("\n"), "ok", 72);
        let lines: Vec<&str> = f.lines().collect();
        assert!(lines.len() <= 30, "frame body unbounded: {} lines", lines.len());
        assert!(f.contains("line0"), "body head lost:\n{f}");
        assert!(f.contains("line99"), "body tail lost:\n{f}");
        assert!(f.contains("lines elided"), "no elision marker:\n{f}");
        assert!(!f.contains("line50"), "body middle not elided:\n{f}");
    }

    #[test]
    fn frame_width_is_clamped_above() {
        // Width was clamped only below (max(20)): the border
        // allocates width-2 dashes unchecked, so a huge width
        // (bogus terminal size, future caller) means unbounded
        // allocation before any rendering happens.
        let f = frame("T", "hello", "ok", 1_000_000);
        assert!(
            f.lines().all(|l| l.chars().count() <= 1002),
            "frame width unbounded above: {}",
            f.lines().next().map(|l| l.chars().count()).unwrap_or(0)
        );
        // Normal widths unchanged.
        let f = frame("T", "hello", "ok", 72);
        assert!(f.lines().all(|l| l.chars().count() == 72), "{f}");
    }

    #[test]
    fn width_resolution_priority_and_clamps() {
        assert_eq!(width_from(Some(120), Some("80")), 120, "ioctl wins");
        assert_eq!(width_from(None, Some("100")), 100, "COLUMNS next");
        assert_eq!(width_from(None, Some(" 90 ")), 90, "env trimmed");
        assert_eq!(width_from(None, None), 72, "historic default");
        assert_eq!(width_from(Some(10), Some("100")), 100, "ioctl <20 ignored");
        assert_eq!(width_from(None, Some("10")), 72, "env <20 ignored");
        assert_eq!(width_from(None, Some("bogus")), 72, "env garbage ignored");
        assert_eq!(width_from(Some(9999), None), 240, "upper clamp");
    }

    #[test]
    fn status_bar_contents() {
        assert_eq!(status_bar("mock", "m1", 2), "autobuild · mock · m1 · turns 2");
    }

    #[test]
    fn status_bar_with_usage_appends_tokens_and_cost() {
        assert_eq!(
            status_bar_with_usage("http", "m1", 8, Some((150, 15, 0.35)), false),
            "autobuild · http · m1 · turns 8 · tok 150+15 $0.3500"
        );
        assert_eq!(
            status_bar_with_usage("http", "m1", 8, None, false),
            status_bar("http", "m1", 8)
        );
    }

    #[test]
    fn status_bar_marks_reasoning_dropped() {
        // Sticky reasoning-drop state (cycle 591): the TUI
        // bar marks the degraded mode (doctor parity,
        // cycles 587/588/590); absent state stays silent.
        assert_eq!(
            status_bar_with_usage("http", "m1", 8, Some((150, 15, 0.35)), true),
            "autobuild · http · m1 · turns 8 · tok 150+15 $0.3500 · reasoning dropped"
        );
        assert_eq!(
            status_bar_with_usage("http", "m1", 8, None, true),
            "autobuild · http · m1 · turns 8 · reasoning dropped"
        );
        assert!(!status_bar_with_usage("http", "m1", 8, None, false).contains("reasoning"));
    }

    #[test]
    fn status_bar_marks_blank_and_unknown_providers() {
        // Doctor parity (cycles 272/121): the TUI bar rendered a
        // blank segment for blank provider names and a bare
        // "error" (the factory's effective name) for unknown
        // configured names - neither says what is wrong.
        assert_eq!(status_bar("", "m", 0), "autobuild · (default) · m · turns 0");
        assert_eq!(status_bar("  ", "m", 0), "autobuild · (default) · m · turns 0");
        assert_eq!(status_bar("bogus", "m", 0), "autobuild · bogus (unknown) · m · turns 0");
        assert_eq!(status_bar("HTTP", "m", 1), "autobuild · http · m · turns 1");
    }
}
