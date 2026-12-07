//! Terminal frame rendering (pure functions over strings, so the layout
//! is unit-testable without a TTY). The v0.2 TUI draws a steel-gray box:
//! title bar, body, status bar. A full ratatui screen is a later slice;
//! this frame already gives the product its pro silhouette in any shell.

fn fit(s: &str, width: usize) -> String {
    let inner = width.saturating_sub(4); // "| " + " |"
    let clipped: String = s.chars().take(inner).collect();
    let pad = inner.saturating_sub(clipped.chars().count());
    format!("| {clipped}{} |", " ".repeat(pad))
}

pub fn frame(title: &str, body: &str, status: &str, width: usize) -> String {
    let width = width.max(20);
    let bar = format!("+{}+", "-".repeat(width - 2));
    let mut out = vec![bar.clone(), fit(title, width), fit(&"-".repeat(width - 4), width)];
    for line in body.lines() {
        out.push(fit(line, width));
    }
    if body.is_empty() {
        out.push(fit("", width));
    }
    out.push(fit(status, width));
    out.push(bar);
    out.join("\n")
}

pub fn status_bar(provider: &str, model: &str, turns: usize) -> String {
    format!("autobuild · {provider} · {model} · turns {turns}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_boxed_and_padded() {
        let f = frame("T", "hello", "ok", 20);
        let lines: Vec<&str> = f.lines().collect();
        assert!(lines[0].starts_with('+') && lines[0].ends_with('+'));
        assert!(lines.iter().all(|l| l.chars().count() == 20), "{f}");
    }

    #[test]
    fn status_bar_contents() {
        assert_eq!(status_bar("mock", "m1", 2), "autobuild · mock · m1 · turns 2");
    }
}
