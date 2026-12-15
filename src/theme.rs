//! Automata brand theme for the terminal.
//!
//! Palette is taken from the Autobuild mark (`branding/logo.png`): deep
//! navy backgrounds, the silver robot steel, and the gear's amber as the
//! single warm accent. This module is the single source of truth in Rust;
//! `branding/tokens.json` mirrors it for web/docs use.

pub const VERSION: &str = "0.3.0";

pub const BG: &str = "#0a0d18";
pub const BG_ELEV: &str = "#111524";
pub const BG_CARD: &str = "#171c2e";
pub const BG_HOVER: &str = "#20273d";
pub const BORDER: &str = "#232a42";
pub const BORDER_STRONG: &str = "#37415f";
pub const TEXT: &str = "#eceef1";
pub const TEXT_DIM: &str = "#9ba1ab";
pub const TEXT_FAINT: &str = "#666c76";
pub const ACCENT: &str = "#c9ced6";
pub const ACCENT_STRONG: &str = "#f2f4f7";
pub const ACCENT_INK: &str = "#111317";
pub const OK: &str = "#46a866";
pub const WARN: &str = "#d0a92b";
pub const ERR: &str = "#cf4a43";
/// The gear amber: the one warm note in the system, sampled from
/// the brand mark's gear ring.
pub const GEAR_AMBER: &str = "#f0a22e";
/// The robot's antenna light, in the mark's glowing amber.
pub const ANTENNA_AMBER: &str = "#f7b733";
/// Background baked into `branding/logo.png` (matches BG).
pub const LOGO_BG: &str = "#0a0d18";

/// Every brand token by role — the Rust mirror of `branding/tokens.json`.
/// Future TUI surfaces (and tests) consume the palette through here.
pub fn palette() -> [(&'static str, &'static str); 18] {
    [
        ("bg", BG),
        ("bg-elev", BG_ELEV),
        ("bg-card", BG_CARD),
        ("bg-hover", BG_HOVER),
        ("border", BORDER),
        ("border-strong", BORDER_STRONG),
        ("text", TEXT),
        ("text-dim", TEXT_DIM),
        ("text-faint", TEXT_FAINT),
        ("accent", ACCENT),
        ("accent-strong", ACCENT_STRONG),
        ("accent-ink", ACCENT_INK),
        ("ok", OK),
        ("warn", WARN),
        ("err", ERR),
        ("gear-amber", GEAR_AMBER),
        ("antenna-amber", ANTENNA_AMBER),
        ("logo-bg", LOGO_BG),
    ]
}

/// True-colour foreground escape. No-ops gracefully on dumb terminals
/// because callers gate on [`use_color`].
pub fn fg(hex: &str, s: &str) -> String {
    let rgb = hex_to_rgb(hex);
    match rgb {
        Some((r, g, b)) => format!("\x1b[38;2;{r};{g};{b}m{s}\x1b[0m"),
        None => s.to_string(),
    }
}

pub fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(h.get(0..2)?, 16).ok()?;
    let g = u8::from_str_radix(h.get(2..4)?, 16).ok()?;
    let b = u8::from_str_radix(h.get(4..6)?, 16).ok()?;
    Some((r, g, b))
}

/// Pure color-gating predicate (testable without a TTY):
/// color only when NO_COLOR is absent/empty (no-color.org
/// standard: present AND non-empty disables), TERM is not
/// "dumb", and stdout is a terminal (pipes/logs stay plain).
fn color_enabled(no_color: Option<&std::ffi::OsStr>, term: Option<String>, is_tty: bool) -> bool {
    let no_color_set = no_color.map(|v| !v.is_empty()).unwrap_or(false);
    !no_color_set && term.map(|t| t != "dumb").unwrap_or(true) && is_tty
}

pub fn use_color() -> bool {
    use std::io::IsTerminal as _;
    color_enabled(
        std::env::var_os("NO_COLOR").as_deref(),
        std::env::var("TERM").ok(),
        std::io::stdout().is_terminal(),
    )
}

pub fn paint(hex: &str, s: &str) -> String {
    if use_color() {
        fg(hex, s)
    } else {
        s.to_string()
    }
}

/// Truecolor capability predicate (pure, testable): COLORTERM or
/// TERM_PROGRAM naming a truecolor terminal, a truecolor TERM, or
/// xterm-256color (xterm.js / GNOME / most modern terminals render
/// 24-bit sequences even under that TERM name).
fn truecolor_enabled(
    colorterm: Option<&str>,
    term_program: Option<&str>,
    term: Option<&str>,
) -> bool {
    let has = |v: Option<&str>, words: &[&str]| {
        v.map(|s| {
            let s = s.trim().to_ascii_lowercase();
            words.iter().any(|w| s.contains(w))
        })
        .unwrap_or(false)
    };
    has(colorterm, &["truecolor", "24bit"])
        || has(
            term_program,
            &["iterm", "wezterm", "vscode", "ghostty", "kitty", "alacritty"],
        )
        || has(
            term,
            &["kitty", "wezterm", "ghostty", "alacritty", "24bit", "truecolor"],
        )
        || term.map(|t| t.trim() == "xterm-256color").unwrap_or(false)
}

pub fn truecolor() -> bool {
    truecolor_enabled(
        std::env::var("COLORTERM").ok().as_deref(),
        std::env::var("TERM_PROGRAM").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    )
}

fn paint_if(on: bool, hex: &str, s: &str) -> String {
    if on {
        fg(hex, s)
    } else {
        s.to_string()
    }
}

/// Terminal splash: the Autobuild mark rendered from
/// `branding/logo.png` (see `crate::logo_art`). Tiers degrade
/// gracefully — truecolor half-blocks, then monochrome braille,
/// then the plain wordmark for pipes/logs.
pub fn splash() -> String {
    let color = use_color();
    splash_render(color, color && truecolor())
}

fn splash_render(color: bool, truecolor: bool) -> String {
    let mut out = String::new();
    let mut art_width = 0usize;
    if truecolor {
        out.push_str(crate::logo_art::LOGO_ART);
        out.push('\n');
        art_width = 72;
    } else if color {
        for line in crate::logo_art::LOGO_BRAILLE.lines() {
            out.push_str(&paint_if(true, ACCENT, line));
            out.push('\n');
        }
        art_width = 36;
    }
    if art_width > 0 {
        // Amber rule under the mark, sized to the art.
        out.push_str(&paint_if(color, GEAR_AMBER, &"─".repeat(art_width)));
        out.push('\n');
    }
    let indent = if art_width >= 72 {
        "               "
    } else if art_width > 0 {
        "   "
    } else {
        "  "
    };
    out.push_str(&paint_if(color, ACCENT_STRONG, &format!("{indent}AUTOBUILD")));
    out.push_str(&paint_if(
        color,
        TEXT_DIM,
        &format!("  by Automata  ·  autocodes {VERSION}"),
    ));
    out.push('\n');
    out.push_str(&paint_if(
        color,
        TEXT_DIM,
        &format!("{indent}A professional coding agent in your terminal. Type /help for commands.\n"),
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fg_hex_literal_pin_net() {
        // fg/hex_to_rgb literal pins (cycle 767): cycle 658
        // fuzzed the theme surface against models, but the
        // exact ANSI byte form and hex-parser slice edges
        // (multi-byte input must fail cleanly, never panic
        // on a char boundary) are pinned literally here,
        // plus VERSION drift against the crate version.
        assert_eq!(fg("#46a866", "x"), "\x1b[38;2;70;168;102mx\x1b[0m");
        assert_eq!(fg("#000000", ""), "\x1b[38;2;0;0;0m\x1b[0m");
        assert_eq!(fg("#AABBCC", "y"), "\x1b[38;2;170;187;204my\x1b[0m");
        for bad in ["red", "#123", "#gggggg", "", "46a866", "#1234567"] {
            assert_eq!(fg(bad, "x"), "x", "fg({bad:?}) must pass through");
        }
        assert_eq!(hex_to_rgb("#000000"), Some((0, 0, 0)));
        assert_eq!(hex_to_rgb("#ffffff"), Some((255, 255, 255)));
        assert_eq!(hex_to_rgb("#FFFFFF"), Some((255, 255, 255)));
        assert_eq!(hex_to_rgb("#12345"), None);
        assert_eq!(hex_to_rgb("#1234567"), None);
        assert_eq!(hex_to_rgb("##123456"), None);
        assert_eq!(hex_to_rgb("#ééé"), None);
        assert_eq!(hex_to_rgb("#éé"), None);
        assert_eq!(hex_to_rgb(""), None);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn theme_differential_fuzz() {
        // Theme differential net (cycle 658): hex parsing,
        // ANSI wrapping, color gating and palette/splash
        // invariants were hand-spot-checked only. Generated
        // hex strings (valid encodings in mixed case,
        // wrong lengths, non-hex and multibyte-boundary
        // inputs) are cross-checked against a reference
        // nibble decoder; fg output, the color_enabled
        // matrix over generated env shapes, palette
        // well-formedness/mirroring, and splash art
        // reconstruction after stripping escapes are
        // asserted exactly.
        fn nibble(c: u8) -> Option<u8> {
            match c {
                b'0'..=b'9' => Some(c - b'0'),
                b'a'..=b'f' => Some(c - b'a' + 10),
                b'A'..=b'F' => Some(c - b'A' + 10),
                _ => None,
            }
        }
        fn hex_ref(hex: &str) -> Option<(u8, u8, u8)> {
            let h: &[u8] = hex.strip_prefix('#')?.as_bytes();
            if h.len() != 6 {
                return None;
            }
            let mut out = [0u8; 3];
            for i in 0..3 {
                out[i] = nibble(h[2 * i])? * 16 + nibble(h[2 * i + 1])?;
            }
            Some((out[0], out[1], out[2]))
        }
        let mut state: u64 = 0x7468_656d_6566_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let hexchars: &[u8] = b"0123456789abcdefABCDEFxyzG# ";
        let texts = ["", "x", "héllo\nworld", "\x1b[31mred\x1b[0m", "  padded  "];
        for _ in 0..3000 {
            let len = (next() % 10) as usize;
            let mut s = String::new();
            if next() % 3 != 0 {
                s.push('#');
            }
            for _ in 0..len {
                if next() % 10 == 0 {
                    s.push('é');
                } else {
                    s.push(hexchars[(next() as usize) % hexchars.len()] as char);
                }
            }
            let want = hex_ref(&s);
            assert_eq!(hex_to_rgb(&s), want, "hex={s:?}");
            let text = texts[(next() as usize) % texts.len()];
            let want_fg = match want {
                Some((r, g, b)) => format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m"),
                None => text.to_string(),
            };
            assert_eq!(fg(&s, text), want_fg, "fg hex={s:?} text={text:?}");
        }
        // Valid encodings round-trip exact bytes in both cases.
        for _ in 0..500 {
            let bytes = [
                (next() % 256) as u8,
                (next() % 256) as u8,
                (next() % 256) as u8,
            ];
            let lower = format!("#{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2]);
            let upper = format!("#{:02X}{:02X}{:02X}", bytes[0], bytes[1], bytes[2]);
            assert_eq!(hex_to_rgb(&lower), Some((bytes[0], bytes[1], bytes[2])));
            assert_eq!(hex_to_rgb(&upper), Some((bytes[0], bytes[1], bytes[2])));
        }
        // Color gating matrix over generated env shapes.
        let no_colors: [Option<&str>; 4] = [None, Some(""), Some("1"), Some(" ")];
        let terms: [Option<&str>; 5] = [None, Some("dumb"), Some("DUMB"), Some("xterm"), Some("")];
        for nc in no_colors {
            for term in terms {
                for tty in [true, false] {
                    let want = !nc.map(|v| !v.is_empty()).unwrap_or(false)
                        && term.map(|t| t != "dumb").unwrap_or(true)
                        && tty;
                    let got = color_enabled(
                        nc.map(std::ffi::OsStr::new),
                        term.map(|t| t.to_string()),
                        tty,
                    );
                    assert_eq!(got, want, "nc={nc:?} term={term:?} tty={tty}");
                }
            }
        }
        // Palette: 18 unique roles, every value valid hex,
        // constants mirrored by role.
        let pal = palette();
        assert_eq!(pal.len(), 18);
        let mut roles: Vec<&str> = pal.iter().map(|(r, _)| *r).collect();
        roles.sort();
        roles.dedup();
        assert_eq!(roles.len(), 18, "duplicate palette roles");
        for (_, v) in pal {
            assert!(hex_to_rgb(v).is_some(), "palette value invalid: {v}");
            assert!(v.starts_with('#') && v.len() == 7 && v == v.to_ascii_lowercase());
        }
        let by_role: std::collections::HashMap<&str, &str> = pal.iter().cloned().collect();
        for (role, konst) in [
            ("bg", BG), ("bg-elev", BG_ELEV), ("bg-card", BG_CARD),
            ("bg-hover", BG_HOVER), ("border", BORDER),
            ("border-strong", BORDER_STRONG), ("text", TEXT),
            ("text-dim", TEXT_DIM), ("text-faint", TEXT_FAINT),
            ("accent", ACCENT), ("accent-strong", ACCENT_STRONG),
            ("accent-ink", ACCENT_INK), ("ok", OK), ("warn", WARN),
            ("err", ERR), ("gear-amber", GEAR_AMBER),
            ("antenna-amber", ANTENNA_AMBER), ("logo-bg", LOGO_BG),
        ] {
            assert_eq!(by_role.get(role), Some(&konst), "role {role}");
        }
        // Splash tiers: stripping ANSI escapes always leaves the
        // wordmark; the truecolor tier carries half-block art and
        // the color tier carries braille dots; the plain tier is
        // escape-free (pipes/logs stay clean).
        fn strip_ansi(raw: &str) -> String {
            let mut stripped = String::new();
            let mut chars = raw.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\x1b' {
                    if chars.peek() == Some(&'[') {
                        chars.next();
                        for c2 in chars.by_ref() {
                            if c2 == 'm' {
                                break;
                            }
                        }
                    }
                } else {
                    stripped.push(c);
                }
            }
            stripped
        }
        for (color, truecolor) in [(false, false), (true, false), (true, true)] {
            let raw = splash_render(color, truecolor);
            let stripped = strip_ansi(&raw);
            assert!(stripped.contains("AUTOBUILD"), "{stripped}");
            assert!(stripped.contains("Automata"), "{stripped}");
            if truecolor {
                assert!(stripped.contains('▀'), "half-block art lost");
            }
            if color && !truecolor {
                assert!(
                    stripped.chars().any(|c| ('\u{2800}'..='\u{28ff}').contains(&c)),
                    "braille art lost"
                );
            }
            if !color {
                assert!(!raw.contains('\x1b'), "plain tier must not emit escapes");
                assert!(!stripped.contains('▀'), "plain tier must not emit art");
            }
        }
    }

    #[test]
    fn palette_matches_automata_system() {
        assert_eq!(BG, "#0a0d18");
        assert_eq!(BG_CARD, "#171c2e");
        assert_eq!(TEXT, "#eceef1");
        assert_eq!(ACCENT, "#c9ced6");
        assert_eq!(GEAR_AMBER, "#f0a22e");
        assert_eq!(ANTENNA_AMBER, "#f7b733");
        assert_eq!(LOGO_BG, "#0a0d18");
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(hex_to_rgb("#0a0d18"), Some((10, 13, 24)));
        assert_eq!(hex_to_rgb("nope"), None);
        assert_eq!(hex_to_rgb("#abc"), None);
        // 6-byte strings with multibyte chars spanning a slice
        // boundary must return None, not panic.
        assert_eq!(hex_to_rgb("#aéabc"), None);
        assert_eq!(hex_to_rgb("#éabcd"), None);
    }

    #[test]
    fn use_color_and_paint_no_color_pins() {
        // Direct pins (cycle 919): use_color (the env/tty
        // wrapper) had no direct tests and paint (the gated
        // colorizer behind splash/session rendering) only
        // composed coverage. Deterministic branch: a
        // non-empty NO_COLOR forces color off regardless of
        // tty/TERM, so paint passes text through verbatim
        // and use_color reads false. Save/restore env like
        // the shell-env net precedent.
        let old = std::env::var_os("NO_COLOR");
        std::env::set_var("NO_COLOR", "1");
        assert!(!use_color());
        assert_eq!(paint("#46a866", "hello"), "hello");
        assert_eq!(paint("#nothex", "hello"), "hello");
        match old {
            Some(v) => std::env::set_var("NO_COLOR", v),
            None => std::env::remove_var("NO_COLOR"),
        }
    }

    #[test]
    fn color_enabled_matrix() {
        fn nc(v: Option<&'static str>) -> Option<&'static std::ffi::OsStr> {
            v.map(std::ffi::OsStr::new)
        }
        // TTY + clean env -> color on.
        assert!(color_enabled(nc(None), Some("xterm".into()), true));
        // Piped/redirected output -> never paint (logs stay clean).
        assert!(!color_enabled(nc(None), Some("xterm".into()), false));
        // NO_COLOR non-empty disables even on a TTY (no-color.org).
        assert!(!color_enabled(nc(Some("1")), Some("xterm".into()), true));
        // NO_COLOR empty does NOT disable (standard: present AND non-empty).
        assert!(color_enabled(nc(Some("")), Some("xterm".into()), true));
        // TERM=dumb disables; missing TERM on a TTY still colors.
        assert!(!color_enabled(nc(None), Some("dumb".into()), true));
        assert!(color_enabled(nc(None), None, true));
    }

    #[test]
    fn splash_names_the_product() {
        let s = splash();
        assert!(s.contains("AUTOBUILD"));
        assert!(s.contains("Automata"));
    }

    #[test]
    fn truecolor_capability_matrix() {
        // Explicit truecolor signals win.
        assert!(truecolor_enabled(Some("truecolor"), None, None));
        assert!(truecolor_enabled(Some("24bit"), None, None));
        assert!(truecolor_enabled(None, Some("iTerm.app"), None));
        assert!(truecolor_enabled(None, Some("vscode"), None));
        // Known truecolor TERM families.
        assert!(truecolor_enabled(None, None, Some("xterm-kitty")));
        assert!(truecolor_enabled(None, None, Some("wezterm")));
        assert!(truecolor_enabled(None, None, Some("xterm-ghostty")));
        // Web terminals (ttyd/xterm.js) report xterm-256color and
        // render 24-bit sequences.
        assert!(truecolor_enabled(None, None, Some("xterm-256color")));
        // Plain/dumb/unknown terms stay on the braille/plain tiers.
        assert!(!truecolor_enabled(None, None, Some("xterm")));
        assert!(!truecolor_enabled(None, None, Some("screen")));
        assert!(!truecolor_enabled(None, None, Some("dumb")));
        assert!(!truecolor_enabled(None, None, None));
        assert!(!truecolor_enabled(Some(""), Some(""), Some("")));
    }
}
