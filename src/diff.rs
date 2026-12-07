//! Minimal line diff (LCS over lines). Used to preview edits before the
//! user approves them — pros audit a diff, not a leap of faith.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Context(String),
    Remove(String),
    Add(String),
}

pub fn line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // LCS table, (a+1) x (b+1). Files here are agent-scale, not kernels.
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine::Context(a[i].to_string()));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine::Remove(a[i].to_string()));
            i += 1;
        } else {
            out.push(DiffLine::Add(b[j].to_string()));
            j += 1;
        }
    }
    while i < a.len() {
        out.push(DiffLine::Remove(a[i].to_string()));
        i += 1;
    }
    while j < b.len() {
        out.push(DiffLine::Add(b[j].to_string()));
        j += 1;
    }
    out
}

pub fn render_diff(old: &str, new: &str) -> String {
    let mut s = String::new();
    for line in line_diff(old, new) {
        match line {
            DiffLine::Context(c) => s.push_str(&format!("  {c}\n")),
            DiffLine::Remove(r) => s.push_str(&format!("- {r}\n")),
            DiffLine::Add(a) => s.push_str(&format!("+ {a}\n")),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_changes() {
        let d = line_diff("a\nb\nc\n", "a\nx\nc\nd\n");
        assert!(d.contains(&DiffLine::Remove("b".into())));
        assert!(d.contains(&DiffLine::Add("x".into())));
        assert!(d.contains(&DiffLine::Add("d".into())));
        assert_eq!(d.iter().filter(|l| matches!(l, DiffLine::Context(_))).count(), 2);
    }

    #[test]
    fn identical_has_no_changes() {
        assert!(line_diff("same\n", "same\n")
            .iter()
            .all(|l| matches!(l, DiffLine::Context(_))));
    }
}
