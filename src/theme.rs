//! Automata brand theme for the terminal.
//!
//! Palette is taken from the Automata product family (the `auta` control
//! plane): a restrained steel-gray system on near-black, with a single red
//! antenna accent. This module is the single source of truth in Rust;
//! `branding/tokens.json` mirrors it for web/docs use.

pub const VERSION: &str = "0.2.0";

pub const BG: &str = "#0c0e10";
pub const BG_ELEV: &str = "#141619";
pub const BG_CARD: &str = "#181b1f";
pub const BG_HOVER: &str = "#20242a";
pub const BORDER: &str = "#262a30";
pub const BORDER_STRONG: &str = "#363b43";
pub const TEXT: &str = "#eceef1";
pub const TEXT_DIM: &str = "#9ba1ab";
pub const TEXT_FAINT: &str = "#666c76";
pub const ACCENT: &str = "#c9ced6";
pub const ACCENT_STRONG: &str = "#f2f4f7";
pub const ACCENT_INK: &str = "#111317";
pub const OK: &str = "#46a866";
pub const WARN: &str = "#d0a92b";
pub const ERR: &str = "#cf4a43";
/// The one warm note in the system: the gear-robot's antenna light.
pub const ANTENNA_RED: &str = "#c43b3b";

/// Every brand token by role — the Rust mirror of `branding/tokens.json`.
/// Future TUI surfaces (and tests) consume the palette through here.
pub fn palette() -> [(&'static str, &'static str); 16] {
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
        ("antenna-red", ANTENNA_RED),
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
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn use_color() -> bool {
    std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true)
}

pub fn paint(hex: &str, s: &str) -> String {
    if use_color() {
        fg(hex, s)
    } else {
        s.to_string()
    }
}

/// Terminal splash: the Autobuild gear-robot in ASCII.
/// Gear ring on top, smiling face, red antenna dot (rendered as `*`).
pub const SPLASH: &str = r"
        . - ~ * ~ - .
      /   \ | | | /   \
     |  .------------.  |
     | |  o        o  | |
     | |      __      | |
  ---| |     |  |     | |---
     | |     \__/     | |
     |  '------------'  |
      \   / | | | \   /
        ' - ~   ~ - '
";

pub fn splash() -> String {
    let mut out = String::new();
    out.push_str(&paint(ACCENT_STRONG, "  AUTOBUILD"));
    out.push_str(&paint(
        TEXT_DIM,
        &format!("  by Automata  ·  autocodes {VERSION}"),
    ));
    out.push('\n');
    // Antenna dot in brand red, rest of the mark in steel gray.
    let art = SPLASH.replace("* ~", "* ~").replace(". -", ". -");
    for line in art.lines() {
        if line.contains('*') {
            let (a, b) = line.split_once('*').unwrap_or((line, ""));
            out.push_str(&paint(ACCENT, a));
            out.push_str(&paint(ANTENNA_RED, "*"));
            out.push_str(&paint(ACCENT, b));
        } else {
            out.push_str(&paint(ACCENT, line));
        }
        out.push('\n');
    }
    out.push_str(&paint(
        TEXT_DIM,
        "  A professional coding agent in your terminal. Type /help for commands.\n",
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_automata_system() {
        assert_eq!(BG, "#0c0e10");
        assert_eq!(BG_CARD, "#181b1f");
        assert_eq!(TEXT, "#eceef1");
        assert_eq!(ACCENT, "#c9ced6");
        assert_eq!(ANTENNA_RED, "#c43b3b");
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(hex_to_rgb("#0c0e10"), Some((12, 14, 16)));
        assert_eq!(hex_to_rgb("nope"), None);
        assert_eq!(hex_to_rgb("#abc"), None);
    }

    #[test]
    fn splash_names_the_product() {
        let s = splash();
        assert!(s.contains("AUTOBUILD"));
        assert!(s.contains("Automata"));
    }
}
