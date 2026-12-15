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
    // Trim common prefix/suffix first (most edits are localized):
    // the LCS table then only spans the changed middle. Without
    // this, an 8,000-line file pair allocated a 64M-cell table.
    let mut start = 0usize;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let mut enda = a.len();
    let mut endb = b.len();
    while enda > start && endb > start && a[enda - 1] == b[endb - 1] {
        enda -= 1;
        endb -= 1;
    }
    let mut out: Vec<DiffLine> = a[..start].iter().map(|l| DiffLine::Context(l.to_string())).collect();
    let ma = &a[start..enda];
    let mb = &b[start..endb];
    let cells = ma.len().checked_mul(mb.len()).unwrap_or(usize::MAX);
    if cells > 4_000_000 {
        // Bounded fallback for huge wholly-changed middles: coarse
        // remove-all/add-all (preview-grade, memory O(n+m)).
        for l in ma {
            out.push(DiffLine::Remove(l.to_string()));
        }
        for l in mb {
            out.push(DiffLine::Add(l.to_string()));
        }
    } else {
        // LCS table over the middle slices only.
        let mut dp = vec![vec![0usize; mb.len() + 1]; ma.len() + 1];
        for i in (0..ma.len()).rev() {
            for j in (0..mb.len()).rev() {
                dp[i][j] = if ma[i] == mb[j] {
                    dp[i + 1][j + 1] + 1
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < ma.len() && j < mb.len() {
            if ma[i] == mb[j] {
                out.push(DiffLine::Context(ma[i].to_string()));
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                out.push(DiffLine::Remove(ma[i].to_string()));
                i += 1;
            } else {
                out.push(DiffLine::Add(mb[j].to_string()));
                j += 1;
            }
        }
        while i < ma.len() {
            out.push(DiffLine::Remove(ma[i].to_string()));
            i += 1;
        }
        while j < mb.len() {
            out.push(DiffLine::Add(mb[j].to_string()));
            j += 1;
        }
    }
    out.extend(a[enda..].iter().map(|l| DiffLine::Context(l.to_string())));
    out
}

pub fn render_diff(old: &str, new: &str) -> String {
    // Elide every long same-kind run (keep 3 head + marker + 3
    // tail): previews are for auditing changes, not re-printing
    // the file — a whole-file write previously dumped every
    // added line (and any giant line unbounded) into the REPL.
    fn capped(content: &str) -> String {
        let count = content.chars().count();
        if count <= 200 {
            content.to_string()
        } else {
            let kept: String = content.chars().take(200).collect();
            format!("{kept}… (+{} chars)", count - 200)
        }
    }
    fn fmt(line: &DiffLine) -> String {
        match line {
            DiffLine::Context(c) => format!("  {}\n", capped(c)),
            DiffLine::Remove(r) => format!("- {}\n", capped(r)),
            DiffLine::Add(a) => format!("+ {}\n", capped(a)),
        }
    }
    fn kind(line: &DiffLine) -> u8 {
        match line {
            DiffLine::Context(_) => 0,
            DiffLine::Remove(_) => 1,
            DiffLine::Add(_) => 2,
        }
    }
    let diff = line_diff(old, new);
    let mut s = String::new();
    // Global rendered-line budget: per-run elision alone does
    // not bound alternating single-line changes (every run is
    // length 1), which rendered ~1.5 lines per source line.
    const MAX_RENDER_LINES: usize = 240;
    let mut emitted = 0usize;
    // Diff lines actually rendered (markers excluded): the
    // global elision marker quantifies diff.len() - this.
    let mut emitted_diff_lines = 0usize;
    let mut elided = false;
    let mut i = 0usize;
    'outer: while i < diff.len() {
        if emitted >= MAX_RENDER_LINES {
            elided = true;
            break;
        }
        let k = kind(&diff[i]);
        let run_start = i;
        while i < diff.len() && kind(&diff[i]) == k {
            i += 1;
        }
        let run = &diff[run_start..i];
        if run.len() > 6 {
            for l in &run[..3] {
                s.push_str(&fmt(l));
                emitted += 1;
                emitted_diff_lines += 1;
                if emitted >= MAX_RENDER_LINES {
                    elided = true;
                    break 'outer;
                }
            }
            let what = match k {
                0 => "unchanged lines",
                1 => "removed lines",
                _ => "added lines",
            };
            s.push_str(&format!("  … ({} {what})\n", run.len() - 6));
            emitted += 1;
            for l in &run[run.len() - 3..] {
                if emitted >= MAX_RENDER_LINES {
                    elided = true;
                    break 'outer;
                }
                s.push_str(&fmt(l));
                emitted += 1;
                emitted_diff_lines += 1;
            }
        } else {
            for l in run {
                if emitted >= MAX_RENDER_LINES {
                    elided = true;
                    break 'outer;
                }
                s.push_str(&fmt(l));
                emitted += 1;
                emitted_diff_lines += 1;
            }
        }
    }
    if elided {
        let remaining = diff.len() - emitted_diff_lines;
        s.push_str(&format!("  … ({remaining} further change lines elided in display)\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_diff_budget_boundary_pin_net() {
        // Render-budget boundary pins (cycle 772):
        // render_diff_bounds_alternating_changes bounds the
        // 240-line budget loosely (<=260 lines, marker with
        // a digit). Pinned exactly here: at-budget renders
        // have no elision marker, one diff line over the
        // budget elides exactly the remainder, mid-run
        // budget exhaustion inside a long run's head still
        // emits that run's quantified marker before the
        // global one, and the global marker count equals
        // diff lines minus diff lines actually emitted
        // (markers excluded).
        fn alternating(pairs: usize) -> (String, String) {
            let mut old = Vec::new();
            let mut new = Vec::new();
            for i in 0..pairs {
                old.push(format!("same{i}"));
                new.push(format!("same{i}"));
                old.push(format!("old{i}"));
                new.push(format!("new{i}"));
            }
            (old.join("\n"), new.join("\n"))
        }
        // Exactly at budget: 80 pairs = 240 diff lines, all
        // rendered, no marker.
        let (o, n) = alternating(80);
        let s = render_diff(&o, &n);
        assert_eq!(s.lines().count(), 240);
        assert!(!s.contains("elided"), "{s}");
        // One pair over: 243 diff lines, 240 emitted, the
        // remaining 3 quantified in the global marker.
        let (o, n) = alternating(81);
        let s = render_diff(&o, &n);
        assert_eq!(s.lines().count(), 241);
        assert!(s.contains("  … (3 further change lines elided in display)"), "{s}");
        // 300 pairs: 900 diff lines, 240 emitted, 660 left.
        let (o, n) = alternating(300);
        let s = render_diff(&o, &n);
        assert_eq!(s.lines().count(), 241);
        assert!(s.contains("  … (660 further change lines elided in display)"), "{s}");
        // Budget exhausts inside a long remove run's head:
        // 79 pairs (237 emitted) + 100 removes + 100 adds.
        let mut old = Vec::new();
        let mut new = Vec::new();
        for i in 0..79 {
            old.push(format!("same{i}"));
            new.push(format!("same{i}"));
            old.push(format!("old{i}"));
            new.push(format!("new{i}"));
        }
        for i in 0..100 {
            old.push(format!("r{i}"));
        }
        for i in 0..100 {
            new.push(format!("a{i}"));
        }
        let s = render_diff(&old.join("\n"), &new.join("\n"));
        // 235 emitted before the remove run (79 contexts +
        // 78 full pairs); the run merges the last pair's
        // remove (101 lines): 3 head + marker (the marker
        // itself consumes a budget slot) + 1 tail line reach
        // 240, so 241 lines total and 437-239=198 elided.
        assert_eq!(s.lines().count(), 241, "{s}");
        assert!(s.contains("  … (95 removed lines)"), "{s}");
        assert!(s.contains("  … (198 further change lines elided in display)"), "{s}");
    }

    #[test]
    fn render_diff_bounds_alternating_changes() {
        // Per-run elision only caps LONG same-kind runs: edits
        // alternating every line produce runs of length 1, so a
        // 600-line file rendered ~1800 lines. Total rendered
        // lines must be bounded regardless of run structure.
        let old: Vec<String> = (0..600)
            .map(|i| if i % 2 == 0 { format!("same{i}") } else { format!("old{i}") })
            .collect();
        let new: Vec<String> = (0..600)
            .map(|i| if i % 2 == 0 { format!("same{i}") } else { format!("new{i}") })
            .collect();
        let s = render_diff(&old.join("\n"), &new.join("\n"));
        let n = s.lines().count();
        assert!(n <= 260, "alternating diff unbounded: {n} lines");
        assert!(s.contains("further change lines elided"), "no global elision marker:\n{}", &s[..400.min(s.len())]);
        assert!(s.contains("- old1"), "first change lost:\n{s}");
        // The elided remainder is quantified exactly, not just
        // announced: the marker line must carry a digit count.
        let marker_line = s
            .lines()
            .find(|l| l.contains("further change lines elided"))
            .expect("elision marker line");
        assert!(
            marker_line.chars().any(|c| c.is_ascii_digit()),
            "elision count missing from marker: {marker_line}"
        );
    }

    #[test]
    fn marks_changes() {
        let d = line_diff("a\nb\nc\n", "a\nx\nc\nd\n");
        assert!(d.contains(&DiffLine::Remove("b".into())));
        assert!(d.contains(&DiffLine::Add("x".into())));
        assert!(d.contains(&DiffLine::Add("d".into())));
        assert_eq!(d.iter().filter(|l| matches!(l, DiffLine::Context(_))).count(), 2);
    }

    #[test]
    fn large_diff_falls_back_without_quadratic_table() {
        // 8,000 x 8,000 lines: the old full LCS table is 64M cells.
        // Prefix/suffix trim + bounded fallback must stay fast and
        // still report every removed/added line.
        let old: Vec<String> = (0..8000).map(|i| format!("a{i}")).collect();
        let new: Vec<String> = (0..8000).map(|i| format!("b{i}")).collect();
        let start = std::time::Instant::now();
        let d = line_diff(&old.join("\n"), &new.join("\n"));
        assert!(start.elapsed().as_secs() < 5, "too slow: {:?}", start.elapsed());
        assert_eq!(d.iter().filter(|l| matches!(l, DiffLine::Remove(_))).count(), 8000);
        assert_eq!(d.iter().filter(|l| matches!(l, DiffLine::Add(_))).count(), 8000);
    }

    #[test]
    fn render_diff_elides_long_change_runs_and_lines() {
        // Context runs were elided (cycle 35) but Add/Remove runs
        // render in full: a whole-file write preview dumps every
        // line (and any giant line unbounded) into the terminal.
        let new: Vec<String> = (0..100).map(|i| format!("new{i}")).collect();
        let rendered = render_diff("old0\n", &new.join("\n"));
        assert!(rendered.contains("+ new0"), "head of add run lost:\n{rendered}");
        assert!(rendered.contains("+ new99"), "tail of add run lost:\n{rendered}");
        assert!(rendered.contains("added lines"), "no add-run elision marker:\n{rendered}");
        assert!(!rendered.contains("\n+ new50\n"), "middle of add run not elided:\n{rendered}");
        // Giant single lines are capped per rendered line.
        let long_old = "x".repeat(5_000);
        let rendered2 = render_diff(&long_old, "y");
        let max_line = rendered2.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        assert!(max_line <= 230, "rendered line unbounded: {max_line} chars");
        assert!(rendered2.contains('…'), "long-line truncation unmarked");
        // Per-line elision is quantified exactly (5000 -> 200 kept).
        assert!(rendered2.contains("(+4800 chars)"), "line elision unquantified:\n{rendered2}");
    }

    #[test]
    fn render_diff_elides_long_context_runs() {
        let old: Vec<String> = (0..20).map(|i| format!("l{i}")).collect();
        let mut new = old.clone();
        new[10] = "changed".to_string();
        let rendered = render_diff(&old.join("\n"), &new.join("\n"));
        assert!(rendered.contains("- l10"), "{rendered}");
        assert!(rendered.contains("+ changed"), "{rendered}");
        assert!(rendered.contains("unchanged lines"), "{rendered}");
        assert!(!rendered.contains("\n  l5\n"), "middle context not elided:\n{rendered}");
    }

    #[test]
    fn line_diff_lcs_fallback_pin_net() {
        // LCS-fallback threshold pins (cycle 771): the
        // cycle-652 fuzz shapes were small, so the
        // >4,000,000-cell bounded fallback (remove-all/
        // add-all over the changed middle) never fired.
        // Pinned: over-threshold wholly-changed middles
        // take the fallback with replay-exact output and
        // quantified render markers; exactly-at-threshold
        // middles (4,000,000 cells, not over) still take
        // the LCS path and keep their common lines; one
        // line past the threshold loses even a long common
        // subsequence to the fallback (the disclosed
        // preview-grade tradeoff).
        fn counts(diff: &[DiffLine]) -> (usize, usize, usize) {
            let mut c = 0usize;
            let mut r = 0usize;
            let mut a = 0usize;
            for l in diff {
                match l {
                    DiffLine::Context(_) => c += 1,
                    DiffLine::Remove(_) => r += 1,
                    DiffLine::Add(_) => a += 1,
                }
            }
            (c, r, a)
        }
        // 1) Over threshold, wholly changed: fallback.
        let old: Vec<String> = (0..2100).map(|i| format!("a{i}")).collect();
        let new: Vec<String> = (0..2100).map(|i| format!("b{i}")).collect();
        let old_t = old.join("\n");
        let new_t = new.join("\n");
        let diff = line_diff(&old_t, &new_t);
        assert_eq!(counts(&diff), (0, 2100, 2100));
        // Replay: Context+Remove == old, Context+Add == new.
        let replay_old: Vec<&str> = diff.iter().filter_map(|l| match l {
            DiffLine::Context(s) | DiffLine::Remove(s) => Some(s.as_str()),
            DiffLine::Add(_) => None,
        }).collect();
        let replay_new: Vec<&str> = diff.iter().filter_map(|l| match l {
            DiffLine::Context(s) | DiffLine::Add(s) => Some(s.as_str()),
            DiffLine::Remove(_) => None,
        }).collect();
        assert_eq!(replay_old, old.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        assert_eq!(replay_new, new.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let rendered = render_diff(&old_t, &new_t);
        assert!(rendered.contains("… (2094 removed lines)"), "{rendered}");
        assert!(rendered.contains("… (2094 added lines)"), "{rendered}");
        // 2) Exactly at threshold (2000x2000 cells): LCS path.
        let commons: Vec<String> = (0..1998).map(|i| format!("c{i}")).collect();
        let mut a_lines = vec!["A0".to_string()];
        a_lines.extend(commons.iter().cloned());
        a_lines.push("A1".to_string());
        let mut b_lines = vec!["B0".to_string()];
        b_lines.extend(commons.iter().cloned());
        b_lines.push("B1".to_string());
        let diff = line_diff(&a_lines.join("\n"), &b_lines.join("\n"));
        assert_eq!(counts(&diff), (1998, 2, 2));
        // 3) One past the threshold (2001x2001): fallback
        // drops even the 1999-line common subsequence.
        let commons: Vec<String> = (0..1999).map(|i| format!("c{i}")).collect();
        let mut a_lines = vec!["A0".to_string()];
        a_lines.extend(commons.iter().cloned());
        a_lines.push("A1".to_string());
        let mut b_lines = vec!["B0".to_string()];
        b_lines.extend(commons.iter().cloned());
        b_lines.push("B1".to_string());
        let diff = line_diff(&a_lines.join("\n"), &b_lines.join("\n"));
        assert_eq!(counts(&diff), (0, 2001, 2001));
    }

    #[test]
    fn line_diff_roundtrip_and_render_accounting_fuzz() {
        // Diff differential net (cycle 652): hand tests
        // cover specific cases, but the roundtrip property
        // (Context+Remove replays old, Context+Add replays
        // new), LCS minimality (context count equals an
        // independent DP LCS length), and render marker
        // arithmetic (global elision count equals diff
        // lines not rendered; total rendered lines bounded
        // by the 240 budget plus the final marker) were
        // never checked over generated shapes.
        fn lcs_len(a: &[String], b: &[String]) -> usize {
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
            dp[0][0]
        }
        let mut state: u64 = 0x6469_6666_7a7a_6521;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let toks = ["alpha", "beta", "gamma", "alpha", "delta", ""];
        let gen = |next: &mut dyn FnMut() -> u64, max_lines: usize| -> String {
            let n = (next() % (max_lines as u64 + 1)) as usize;
            let mut lines: Vec<String> = Vec::new();
            for _ in 0..n {
                match next() % 24 {
                    0 => lines.push("L".repeat(300)),
                    _ => lines.push(toks[(next() as usize) % toks.len()].to_string()),
                }
            }
            lines.join("\n")
        };
        for _ in 0..1500 {
            let old = gen(&mut next, 14);
            let new = gen(&mut next, 14);
            let a: Vec<String> = old.lines().map(|s| s.to_string()).collect();
            let b: Vec<String> = new.lines().map(|s| s.to_string()).collect();
            let d = line_diff(&old, &new);
            let mut recon_old: Vec<String> = Vec::new();
            let mut recon_new: Vec<String> = Vec::new();
            let (mut ctx, mut rem, mut add) = (0usize, 0usize, 0usize);
            for l in &d {
                match l {
                    DiffLine::Context(c) => {
                        recon_old.push(c.clone());
                        recon_new.push(c.clone());
                        ctx += 1;
                    }
                    DiffLine::Remove(r) => {
                        recon_old.push(r.clone());
                        rem += 1;
                    }
                    DiffLine::Add(x) => {
                        recon_new.push(x.clone());
                        add += 1;
                    }
                }
            }
            assert_eq!(recon_old, a, "old replay old={old:?} new={new:?}");
            assert_eq!(recon_new, b, "new replay old={old:?} new={new:?}");
            let lcs = lcs_len(&a, &b);
            assert_eq!(ctx, lcs, "context count not LCS old={old:?} new={new:?}");
            assert_eq!(rem, a.len() - lcs, "remove count old={old:?} new={new:?}");
            assert_eq!(add, b.len() - lcs, "add count old={old:?} new={new:?}");
        }
        for _ in 0..800 {
            let old = gen(&mut next, 260);
            let new = gen(&mut next, 260);
            let d = line_diff(&old, &new);
            let rendered = render_diff(&old, &new);
            let rlines: Vec<&str> = rendered.lines().collect();
            assert!(rlines.len() <= 241, "render unbounded: {} lines", rlines.len());
            let max_line = rlines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            assert!(max_line <= 230, "rendered line {max_line} chars");
            let rendered_diff_lines = rlines
                .iter()
                .filter(|l| {
                    (l.starts_with("+ ") || l.starts_with("- ") || l.starts_with("  "))
                        && !l.trim_start().starts_with('…')
                })
                .count();
            let run_elided: usize = rlines
                .iter()
                .filter(|l| {
                    l.trim_start().starts_with('…')
                        && (l.contains("unchanged lines")
                            || l.contains("removed lines")
                            || l.contains("added lines"))
                })
                .map(|l| {
                    let s = l.find('(').unwrap() + 1;
                    l[s..].split_whitespace().next().unwrap().parse::<usize>().unwrap()
                })
                .sum();
            let global_claimed: usize = rlines
                .iter()
                .find(|l| l.contains("further change lines elided"))
                .map(|marker| {
                    let start = marker.find('(').unwrap() + 1;
                    let end = marker.find(" further").unwrap();
                    marker[start..end].parse().unwrap()
                })
                .unwrap_or(0);
            if global_claimed > 0 {
                // Global marker counts every diff line not
                // rendered, run-elided ones included.
                assert_eq!(
                    rendered_diff_lines + global_claimed,
                    d.len(),
                    "render accounting off: rendered={rendered_diff_lines} run_elided={run_elided} global={global_claimed} diff={}",
                    d.len()
                );
                assert!(run_elided <= global_claimed, "run elision exceeds global");
            } else {
                assert_eq!(
                    rendered_diff_lines + run_elided,
                    d.len(),
                    "render accounting off: rendered={rendered_diff_lines} run_elided={run_elided} diff={}",
                    d.len()
                );
            }
        }
    }

    #[test]
    fn identical_has_no_changes() {
        assert!(line_diff("same\n", "same\n")
            .iter()
            .all(|l| matches!(l, DiffLine::Context(_))));
    }
}
