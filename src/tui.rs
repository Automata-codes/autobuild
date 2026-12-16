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

fn fit(s: &str, width: usize) -> String {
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

/// Display width of a string under [`char_width`].
fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// Wrap one logical line to `inner` display cells, preserving
/// formatting: a line that already fits is returned verbatim
/// (code alignment, table columns and double-spacing survive);
/// an overflowing line breaks at the last space that fits
/// (hard-breaking a single over-wide word by cells), preserving
/// internal spacing within each segment. Continuation lines get
/// a hanging indent matched to a list marker (`- `, `1. `, `> `)
/// when present, else the line's own indentation. Control chars
/// are dropped (CWE-150, as in `fit`); tabs expand to the next
/// multiple-of-4 column. Every non-whitespace char of the input
/// appears in exactly one output segment, in order.
fn wrap_segments(line: &str, inner: usize) -> Vec<String> {
    if inner == 0 {
        return vec![String::new()];
    }
    // Clean: drop controls, expand tabs to 4-col tab stops.
    let mut clean = String::with_capacity(line.len());
    let mut col = 0usize;
    for c in line.chars() {
        if c == '\t' {
            let n = 4 - (col % 4);
            for _ in 0..n {
                clean.push(' ');
            }
            col += n;
        } else if !c.is_control() {
            clean.push(c);
            col += char_width(c);
        }
    }
    if display_width(&clean) <= inner {
        return vec![clean.trim_end().to_string()];
    }
    let indent_w = (clean.len() - clean.trim_start_matches(' ').len()).min(inner.saturating_sub(1));
    // Hanging indent: list/quote markers align continuations
    // under the text, not under the marker.
    let rest = &clean[indent_w.min(clean.len())..];
    let marker_w = {
        let b = rest.as_bytes();
        if b.len() >= 2
            && (b[0] == b'-' || b[0] == b'*' || b[0] == b'+' || b[0] == b'>')
            && b[1] == b' '
        {
            if b.len() >= 3 && b[2] == b' ' {
                3
            } else {
                2
            }
        } else {
            let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0
                && digits < 6
                && b.get(digits)
                    .map(|c| *c == b'.' || *c == b')')
                    .unwrap_or(false)
                && b.get(digits + 1) == Some(&b' ')
            {
                digits + 2
            } else {
                0
            }
        }
    };
    let hang_w = (indent_w + marker_w).min(inner.saturating_sub(1));
    let hang = " ".repeat(hang_w);
    let mut segments: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    // Byte index in `cur` just past the last space we could
    // break at (and cur's width there), for overflow handling.
    let mut last_break: Option<(usize, usize)> = None;
    for c in clean.chars() {
        let cw = char_width(c);
        if cur_w + cw > inner && cur_w > 0 {
            match last_break {
                Some((at, _))
                    if at > hang_w
                        && hang_w + display_width(cur[at..].trim_start_matches(' ')) <= inner =>
                {
                    let tail: String = cur[at..].trim_start_matches(' ').to_string();
                    segments.push(cur[..at].trim_end().to_string());
                    cur = format!("{hang}{tail}");
                    cur_w = display_width(&cur);
                    last_break = None;
                }
                _ => {
                    segments.push(cur.trim_end().to_string());
                    cur = hang.clone();
                    cur_w = hang_w;
                    last_break = None;
                }
            }
        }
        // The break above can leave a full line (hang+tail at
        // exactly `inner`); the pending char must not push it
        // over — flush and start a fresh continuation instead.
        if cur_w + cw > inner && cur_w > 0 {
            segments.push(cur.trim_end().to_string());
            cur = hang.clone();
            cur_w = hang_w;
            last_break = None;
            // Degenerate indent (e.g. 15 spaces at inner=16) plus
            // a wide char still overflows: shrink this segment's
            // indent so the char fits rather than clipping it.
            if cur_w + cw > inner {
                cur_w = inner.saturating_sub(cw);
                cur = " ".repeat(cur_w);
            }
        }
        if c == ' ' {
            last_break = Some((cur.len() + 1, cur_w + 1));
        }
        cur.push(c);
        cur_w += cw;
    }
    segments.push(cur.trim_end().to_string());
    debug_assert!(
        segments.iter().all(|s| display_width(s) <= inner),
        "wrap segment over inner={inner}: {:?} from {line:?}",
        segments
            .iter()
            .filter(|s| display_width(s) > inner)
            .collect::<Vec<_>>()
    );
    segments
}

/// Wrap plain text (no frame) to `width` cells per line — the
/// `/full` scrollback reprint. Same wrapping rules as the frame
/// body; existing line breaks are preserved.
pub fn wrap_plain(text: &str, width: usize) -> String {
    let width = width.max(20).min(1000);
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        out.extend(wrap_segments(line, width));
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out.join("\n")
}

/// Safety bound on wrapped body lines in one frame. Normal
/// agent replies (even long `/deep` summaries) wrap to far fewer
/// than this; the cap only guards pathological output, and any
/// elision is quantified in a marker line (use `/full` for the
/// complete text).
pub const MAX_BODY_LINES: usize = 1000;

pub fn frame(title: &str, body: &str, status: &str, width: usize) -> String {
    // Clamp both bounds: the border allocates width-2 dashes,
    // so an unbounded width is unbounded allocation.
    let width = width.max(20).min(1000);
    let inner = width.saturating_sub(4);
    let bar = format!("+{}+", "-".repeat(width - 2));
    let mut out = vec![
        bar.clone(),
        fit(title, width),
        fit(&"-".repeat(width - 4), width),
    ];
    // Body lines WRAP to the frame width instead of clipping:
    // agent message text is never truncated in display (only
    // title/status chrome clips, quantified, via fit()).
    let mut segments: Vec<String> = Vec::new();
    for line in body.lines() {
        segments.extend(wrap_segments(line, inner));
    }
    if segments.is_empty() {
        segments.push(String::new());
    }
    if segments.len() > MAX_BODY_LINES {
        let head = MAX_BODY_LINES / 2;
        let tail = MAX_BODY_LINES - head - 1;
        let omitted = segments.len() - head - tail;
        for seg in &segments[..head] {
            out.push(fit(seg, width));
        }
        out.push(fit(
            &format!("… ({omitted} lines elided in display — /full shows all)"),
            width,
        ));
        for seg in &segments[segments.len() - tail..] {
            out.push(fit(seg, width));
        }
    } else {
        for seg in &segments {
            out.push(fit(seg, width));
        }
    }
    out.push(fit(status, width));
    out.push(bar);
    out.join("\n")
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
    let model = if model.trim().is_empty() {
        "(empty)"
    } else {
        model
    };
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
            ('a', 1),
            (' ', 1),
            ('\n', 1),
            ('\u{7f}', 1),
            ('…', 1),
            ('\u{200d}', 1),
            ('\u{20d0}', 1),
            ('\u{fe20}', 1),
            ('\u{a000}', 1),
            ('\u{ff61}', 1),
            ('\u{1160}', 1),
            ('\u{2ff}', 1),
            ('\u{300}', 0),
            ('\u{345}', 0),
            ('\u{36f}', 0),
            ('\u{370}', 1),
            ('\u{10ff}', 1),
            ('\u{1100}', 2),
            ('\u{115f}', 2),
            ('\u{2e7f}', 1),
            ('\u{2e80}', 2),
            ('\u{9fff}', 2),
            ('\u{d7a3}', 2),
            ('\u{d7a4}', 1),
            ('\u{f900}', 2),
            ('\u{faff}', 2),
            ('\u{fb00}', 1),
            ('\u{fe6f}', 2),
            ('\u{fe70}', 1),
            ('\u{ff00}', 2),
            ('\u{ff60}', 2),
            ('\u{ffe0}', 2),
            ('\u{ffe6}', 2),
            ('\u{ffe7}', 1),
            ('\u{1f300}', 2),
            ('\u{1f600}', 2),
            ('\u{1faff}', 2),
            ('\u{1fb00}', 1),
            ('\u{20000}', 2),
            ('\u{3fffd}', 2),
            ('\u{3fffe}', 1),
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
        // frame() semantics changed from clip+elide to
        // wrap-never-drop: the exact frame_ref restatement is
        // replaced by invariants (width per line, no controls,
        // every non-whitespace body char preserved in order,
        // title/status still fit_ref-clipped chrome).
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
            (0..n)
                .map(|_| pool[(next() as usize) % pool.len()])
                .collect()
        };
        let widths = [
            0usize, 1, 2, 3, 4, 5, 6, 7, 8, 10, 19, 20, 21, 24, 40, 72, 100,
        ];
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
            let clamped = w.max(20).min(1000);
            let glines: Vec<&str> = got.lines().collect();
            for line in &glines {
                let disp: usize = line.chars().map(width_ref).sum();
                assert_eq!(disp, clamped, "line width w={w} line={line:?}");
                assert!(
                    !line.chars().any(|c| c.is_control()),
                    "control leaked: {line:?}"
                );
            }
            assert_eq!(glines[1], fit_ref(&title, clamped), "title chrome w={w}");
            assert_eq!(
                glines[glines.len() - 2],
                fit_ref(&status, clamped),
                "status chrome w={w}"
            );
            assert!(
                glines.len() <= MAX_BODY_LINES + 6,
                "frame unbounded: {}",
                glines.len()
            );
            // Content preservation: the non-whitespace chars of
            // the body appear, in order, inside the frame body
            // region (below cap, so no elision marker in fuzz).
            if !body.is_empty() {
                let region: String = glines[3..glines.len() - 2]
                    .iter()
                    .flat_map(|l| {
                        l.strip_prefix("| ")
                            .and_then(|r| r.strip_suffix(" |"))
                            .unwrap_or(l)
                            .chars()
                    })
                    .filter(|c| !c.is_whitespace())
                    .collect();
                let expect: String = body
                    .chars()
                    .filter(|c| !c.is_control() && !c.is_whitespace())
                    .collect();
                assert_eq!(
                    region, expect,
                    "body chars lost/reordered w={w} body={body:?}"
                );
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
            let model = if model.trim().is_empty() {
                "(empty)"
            } else {
                model
            };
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
            String::new(),
            " ".into(),
            "http".into(),
            "HTTP".into(),
            " Http ".into(),
            "mock".into(),
            "bogus".into(),
            "x".repeat(50),
        ];
        let models_owned: Vec<String> = vec![
            String::new(),
            " ".into(),
            "m1".into(),
            "meta/muse-ember-1.1:free".into(),
            "x".repeat(80),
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
        assert_eq!(
            status_bar("http", "m", 0),
            status_ref("http", "m", 0, None, false)
        );
    }

    #[test]
    fn status_bar_marks_empty_model() {
        // Doctor//model mark blank models "(empty)" (cycles
        // 270-271); the TUI bar rendered a blank segment instead.
        assert_eq!(
            status_bar("http", "", 3),
            "autobuild · http · (empty) · turns 3"
        );
        assert_eq!(
            status_bar("http", "   ", 0),
            "autobuild · http · (empty) · turns 0"
        );
        assert_eq!(
            status_bar("http", "some/model", 2),
            "autobuild · http · some/model · turns 2"
        );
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
        assert!(
            f.contains("evil") && f.contains("text"),
            "printable text lost:\n{f}"
        );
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
    fn frame_wraps_long_lines_instead_of_clipping() {
        // Display contract (user request): agent message text is
        // NEVER truncated in the frame. A 40-char line at width
        // 20 (inner 16) wraps 16+16+8; all 40 chars shown, no
        // ellipsis marker on body lines.
        let f = frame("T", &"x".repeat(40), "ok", 20);
        let body_lines: Vec<&str> = f.lines().skip(3).take(3).collect();
        assert_eq!(
            body_lines[0].chars().filter(|c| *c == 'x').count(),
            16,
            "{f}"
        );
        assert_eq!(
            body_lines[1].chars().filter(|c| *c == 'x').count(),
            16,
            "{f}"
        );
        assert_eq!(
            body_lines[2].chars().filter(|c| *c == 'x').count(),
            8,
            "{f}"
        );
        assert!(!f.contains('…'), "body text elided:\n{f}");
        assert!(f.lines().all(|l| l.chars().count() == 20), "{f}");
        // Word wrap: breaks at spaces, words intact.
        let f = frame("T", "alpha beta gamma delta", "ok", 20);
        assert!(f.contains("alpha beta"), "{f}");
        assert!(f.contains("gamma"), "{f}");
        assert_eq!(f.matches("delta").count(), 1, "{f}");
    }

    #[test]
    fn frame_wraps_wide_chars_preserving_cells() {
        // Wide chars wrap by display cells (8 per inner-16 line),
        // never dropped, every framed line exactly 20 cells.
        let f = frame("T", &"你".repeat(20), "ok", 20);
        assert_eq!(f.matches('你').count(), 20, "wide char lost:\n{f}");
        for line in f.lines() {
            let cells: usize = line.chars().map(char_width).sum();
            assert_eq!(cells, 20, "frame line cell width drifted:\n{f}");
        }
    }

    #[test]
    fn frame_body_lines_are_bounded_only_at_pathological_size() {
        // Normal long replies display in full (100 lines shown,
        // no elision). Only past MAX_BODY_LINES does the frame
        // elide its middle, with the count quantified.
        let body: Vec<String> = (0..100).map(|i| format!("line{i}")).collect();
        let f = frame("T", &body.join("\n"), "ok", 72);
        assert!(
            f.contains("line0") && f.contains("line50") && f.contains("line99"),
            "{f}"
        );
        assert!(!f.contains("elided"), "normal reply elided:\n{f}");
        let body: Vec<String> = (0..1200).map(|i| format!("line{i}")).collect();
        let f = frame("T", &body.join("\n"), "ok", 72);
        let lines: Vec<&str> = f.lines().collect();
        assert!(
            lines.len() <= MAX_BODY_LINES + 6,
            "frame body unbounded: {} lines",
            lines.len()
        );
        assert!(
            f.contains("line0") && f.contains("line1199"),
            "head/tail lost:\n{f}"
        );
        assert!(f.contains("lines elided"), "no elision marker:\n{f}");
        assert!(!f.contains("| line600"), "body middle not elided:\n{f}");
    }

    #[test]
    fn wrap_plain_preserves_all_words() {
        let text = "one two three\nfour";
        let w = wrap_plain(text, 20);
        for word in ["one", "two", "three", "four"] {
            assert!(w.contains(word), "{w}");
        }
        assert!(w.lines().all(|l| l.chars().count() <= 20), "{w}");
        // Long single token hard-breaks, nothing dropped.
        let w = wrap_plain(&"y".repeat(50), 20);
        assert_eq!(w.matches('y').count(), 50, "{w}");
        assert_eq!(wrap_plain("", 72), "");
    }

    #[test]
    fn wrap_preserves_formatting_when_line_fits() {
        // Code alignment / table columns / double spaces must
        // survive verbatim when the line fits (T10): the old
        // word-reflow collapsed every run of spaces to one.
        let code = "    x =  1  +  22";
        assert_eq!(wrap_plain(code, 72), code);
        let table = "| name |  value |";
        assert_eq!(wrap_plain(table, 72), table);
        // Tabs expand to 4-col stops, not one space.
        assert_eq!(wrap_plain("a\tb", 72), "a   b");
        assert_eq!(wrap_plain("ab\tc", 72), "ab  c");
    }

    #[test]
    fn wrap_overflowing_list_uses_hanging_indent() {
        let w = wrap_plain("- alpha beta gamma delta epsilon", 20);
        let lines: Vec<&str> = w.lines().collect();
        assert!(lines.len() >= 2, "{w}");
        assert!(lines[0].starts_with("- alpha"), "{w}");
        assert!(
            lines[1].starts_with("  "),
            "continuation not indented: {w:?}"
        );
        for word in ["alpha", "beta", "gamma", "delta", "epsilon"] {
            assert!(w.contains(word), "{w}");
        }
        // Overflowing code keeps internal double-spacing per segment.
        let w = wrap_plain("    x =  1  +  22  +  333  +  4444", 20);
        assert!(w.contains("x =  1"), "spacing collapsed:\n{w}");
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
    fn status_bar_contents() {
        assert_eq!(
            status_bar("mock", "m1", 2),
            "autobuild · mock · m1 · turns 2"
        );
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
        assert_eq!(
            status_bar("", "m", 0),
            "autobuild · (default) · m · turns 0"
        );
        assert_eq!(
            status_bar("  ", "m", 0),
            "autobuild · (default) · m · turns 0"
        );
        assert_eq!(
            status_bar("bogus", "m", 0),
            "autobuild · bogus (unknown) · m · turns 0"
        );
        assert_eq!(status_bar("HTTP", "m", 1), "autobuild · http · m · turns 1");
    }
}
