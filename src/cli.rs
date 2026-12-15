//! Argument parsing as a pure, testable function. `main.rs` only maps
//! the result onto config + dispatch.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Interactive,
    Once(String),
    Doctor,
    Init,
    Help,
    Version,
    McpServe,
    Traces,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedArgs {
    pub action: Action,
    pub approved: bool,
    pub allow_shell: bool,
    pub sandbox_shell: bool,
    pub unattended: bool,
    pub tui: bool,
    pub json: bool,
    pub session: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub endpoint: Option<String>,
    pub max_turns: Option<usize>,
    pub verify_command: Option<String>,
    pub verify_commands: Option<String>,
    pub lessons_file: Option<String>,
    pub deny_tools: Option<String>,
    pub allow_tools: Option<String>,
    pub allow_shell_prefixes: Option<String>,
}

impl Default for ParsedArgs {
    fn default() -> Self {
        Self {
            action: Action::Interactive,
            approved: false,
            allow_shell: false,
            sandbox_shell: false,
            unattended: false,
            tui: false,
            json: false,
            session: None,
            model: None,
            provider: None,
            endpoint: None,
            max_turns: None,
            verify_command: None,
            verify_commands: None,
            lessons_file: None,
            deny_tools: None,
            allow_tools: None,
            allow_shell_prefixes: None,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut out = ParsedArgs::default();
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut prompt_only = false;
    let mut prompt_only_consumed = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--" if !prompt_only => prompt_only = true,
            _ if prompt_only => {
                prompt_only_consumed = true;
                prompt_parts.push(a.clone())
            }
            "--help" | "-h" => {
                out.action = Action::Help;
                return Ok(out);
            }
            "--version" | "-V" => {
                out.action = Action::Version;
                return Ok(out);
            }
            "--yes" | "-y" => out.approved = true,
            "--allow-shell" => out.allow_shell = true,
            "--sandbox-shell" => out.sandbox_shell = true,
            "--unattended" => out.unattended = true,
            "--tui" => out.tui = true,
            "--json" => out.json = true,
            "--session" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--session needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--session needs a value".into());
                }
                out.session = Some(v);
            }
            "--model" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--model needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--model needs a value".into());
                }
                out.model = Some(v);
            }
            "--provider" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--provider needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--provider needs a value".into());
                }
                out.provider = Some(v);
            }
            "--max-turns" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--max-turns needs a value")?;
                out.max_turns = Some(v.parse::<usize>().map_err(|_| format!("--max-turns needs a number, got: {v}"))?);
            }
            "--endpoint" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--endpoint needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--endpoint needs a value".into());
                }
                out.endpoint = Some(v);
            }
            "--verify" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--verify needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--verify needs a value".into());
                }
                out.verify_command = Some(v);
            }
            "--verify-commands" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--verify-commands needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--verify-commands needs a value".into());
                }
                out.verify_commands = Some(v);
            }
            "--lessons" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--lessons needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--lessons needs a value".into());
                }
                out.lessons_file = Some(v);
            }
            "--deny-tools" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--deny-tools needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--deny-tools needs a value".into());
                }
                out.deny_tools = Some(v);
            }
            "--allow-tools" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--allow-tools needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--allow-tools needs a value".into());
                }
                out.allow_tools = Some(v);
            }
            "--allow-shell-prefixes" => {
                i += 1;
                let v = args.get(i).cloned().ok_or("--allow-shell-prefixes needs a value")?;
                if v.trim().is_empty() || v.starts_with("--") {
                    return Err("--allow-shell-prefixes needs a value".into());
                }
                out.allow_shell_prefixes = Some(v);
            }
            x if x.starts_with("--model=") => {
                let val = &x["--model=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--model needs a value".into());
                }
                out.model = Some(val.into())
            }
            x if x.starts_with("--provider=") => {
                let val = &x["--provider=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--provider needs a value".into());
                }
                out.provider = Some(val.into())
            }
            x if x.starts_with("--max-turns=") => {
                let v = &x["--max-turns=".len()..];
                out.max_turns = Some(v.parse::<usize>().map_err(|_| format!("--max-turns needs a number, got: {v}"))?)
            }
            x if x.starts_with("--endpoint=") => {
                let val = &x["--endpoint=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--endpoint needs a value".into());
                }
                out.endpoint = Some(val.into())
            }
            x if x.starts_with("--session=") => {
                let val = &x["--session=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--session needs a value".into());
                }
                out.session = Some(val.into())
            }
            x if x.starts_with("--verify=") => {
                let val = &x["--verify=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--verify needs a value".into());
                }
                out.verify_command = Some(val.into())
            }
            x if x.starts_with("--verify-commands=") => {
                let val = &x["--verify-commands=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--verify-commands needs a value".into());
                }
                out.verify_commands = Some(val.into())
            }
            x if x.starts_with("--lessons=") => {
                let val = &x["--lessons=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--lessons needs a value".into());
                }
                out.lessons_file = Some(val.into())
            }
            x if x.starts_with("--deny-tools=") => {
                let val = &x["--deny-tools=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--deny-tools needs a value".into());
                }
                out.deny_tools = Some(val.into())
            }
            x if x.starts_with("--allow-tools=") => {
                let val = &x["--allow-tools=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--allow-tools needs a value".into());
                }
                out.allow_tools = Some(val.into())
            }
            x if x.starts_with("--allow-shell-prefixes=") => {
                let val = &x["--allow-shell-prefixes=".len()..];
                if val.trim().is_empty() || val.starts_with("--") {
                    return Err("--allow-shell-prefixes needs a value".into());
                }
                out.allow_shell_prefixes = Some(val.into())
            }
            x if x.starts_with("--") => return Err(format!("unknown flag: {x}")),
            x if x.starts_with('-') && x.len() > 1 => return Err(format!("unknown flag: {x}")),
            // Subcommand words fold case (Doctor, MCP-SERVE);
            // flags above stay exact, and prompt words keep
            // their original casing in the fallthrough below.
            // Bare help/version fall through to prompt_parts
            // here and dispatch post-loop only when sole word,
            // so `help me fix bug` stays a task prompt.
            x if prompt_parts.is_empty() && x.eq_ignore_ascii_case("doctor") => out.action = Action::Doctor,
            x if prompt_parts.is_empty() && x.eq_ignore_ascii_case("traces") => out.action = Action::Traces,
            x if prompt_parts.is_empty() && x.eq_ignore_ascii_case("init") => out.action = Action::Init,
            x if prompt_parts.is_empty()
                && (x.eq_ignore_ascii_case("serve") || x.eq_ignore_ascii_case("mcp-serve")) =>
            {
                out.action = Action::McpServe
            }
            other => prompt_parts.push(other.to_string()),
        }
        i += 1;
    }
    if matches!(out.action, Action::Doctor | Action::Init | Action::McpServe | Action::Traces)
        && !prompt_parts.is_empty()
    {
        return Err(format!(
            "unexpected arguments: {}",
            prompt_parts.join(" ")
        ));
    }
    // Bare help/version dispatch only as the sole bare word
    // (flags around them are fine, like doctor --model x),
    // and never for a word consumed after `--` (literal prompt).
    if out.action == Action::Interactive && prompt_parts.len() == 1 && !prompt_only_consumed {
        let only = &prompt_parts[0];
        if only.eq_ignore_ascii_case("help") {
            out.action = Action::Help;
        } else if only.eq_ignore_ascii_case("version") {
            out.action = Action::Version;
        }
    }
    if !prompt_parts.is_empty() && out.action == Action::Interactive {
        out.action = Action::Once(prompt_parts.join(" "));
    }
    // --tui frames only the interactive session; combined with
    // a prompt/subcommand it was silently ignored. Reject.
    if out.tui && out.action != Action::Interactive {
        return Err(
            "--tui is only for interactive sessions (drop it for one-shot and subcommand runs)"
                .into(),
        );
    }
    // --json shapes one-shot output; interactive already has
    // a live terminal renderer and subcommands have their own
    // output contracts.
    if out.json && !matches!(out.action, Action::Once(_)) {
        return Err(
            "--json only applies to one-shot runs (drop it for interactive sessions and subcommands)"
                .into(),
        );
    }
    if let Some(name) = &out.session {
        if matches!(
            out.action,
            Action::Doctor | Action::Init | Action::McpServe | Action::Help | Action::Version
        ) {
            return Err(
                "--session only applies to interactive, one-shot, and traces runs (drop it here)"
                    .into(),
            );
        }
        crate::session_store::validate_session_name(name)?;
    }
    // --yes approves writes/edits for run actions only; on
    // subcommands it was silently dropped (mcp-serve gates on
    // config auto_approve, not this flag).
    if out.approved
        && matches!(
            out.action,
            Action::Doctor | Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version
        )
    {
        return Err(
            "--yes only approves writes/edits for interactive and one-shot runs (drop it for subcommands)"
                .into(),
        );
    }
    // --verify/--lessons drive the agent loop and are displayed
    // by doctor; mcp-serve/init/help/version never read them.
    let run_only_flag = if out.verify_command.is_some() {
        Some("--verify")
    } else if out.verify_commands.is_some() {
        Some("--verify-commands")
    } else if out.lessons_file.is_some() {
        Some("--lessons")
    } else {
        None
    };
    if let Some(flag) = run_only_flag {
        if matches!(
            out.action,
            Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version
        ) {
            return Err(format!(
                "{flag} only applies to interactive, one-shot, and doctor runs (drop it here)"
            ));
        }
    }
    // Agent-loop config flags (--model/--provider/--endpoint/
    // --max-turns): legitimately displayed by doctor, but init
    // writes a hardcoded template and mcp-serve never builds
    // an agent - silently ignored there. Reject likewise.
    let config_flag = if out.model.is_some() {
        Some("--model")
    } else if out.provider.is_some() {
        Some("--provider")
    } else if out.endpoint.is_some() {
        Some("--endpoint")
    } else if out.max_turns.is_some() {
        Some("--max-turns")
    } else if out.deny_tools.is_some() {
        Some("--deny-tools")
    } else if out.allow_tools.is_some() {
        Some("--allow-tools")
    } else if out.allow_shell_prefixes.is_some() {
        Some("--allow-shell-prefixes")
    } else {
        None
    };
    if let Some(flag) = config_flag {
        if matches!(
            out.action,
            Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version
        ) {
            return Err(format!(
                "{flag} only applies to interactive, one-shot, and doctor runs (drop it here)"
            ));
        }
    }
    // Gate flags (--allow-shell/--unattended) have consumers in
    // run actions, doctor (displayed cfg), and mcp-serve
    // (mutation gates) - but init (hardcoded template) and
    // sole-word help/version never read them.
    let gate_flag = if out.allow_shell {
        Some("--allow-shell")
    } else if out.unattended {
        Some("--unattended")
    } else if out.sandbox_shell {
        Some("--sandbox-shell")
    } else {
        None
    };
    if let Some(flag) = gate_flag {
        if matches!(out.action, Action::Init | Action::Traces | Action::Help | Action::Version) {
            return Err(format!(
                "{flag} only applies to interactive, one-shot, doctor, and mcp-serve runs (drop it here)"
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_args_differential_fuzz() {
        // CLI differential net (cycle 654): parse_args has
        // many hand tests, but its precedence rules (early
        // help/version return, `--` prompt-only mode, value
        // consumption and rejection, case-folded subcommands
        // gated on empty prompt parts, sole-word bare
        // help/version, post-loop flag/action validation
        // ordering) were never cross-checked over generated
        // argv. A reference model re-derives the documented
        // semantics; Ok results must equal the full
        // ParsedArgs and Err strings must match exactly.
        fn need_value(flag: &str, v: &str) -> Result<String, String> {
            if v.trim().is_empty() || v.starts_with("--") {
                Err(format!("{flag} needs a value"))
            } else {
                Ok(v.to_string())
            }
        }
        fn expected(args: &[String]) -> Result<ParsedArgs, String> {
            let mut out = ParsedArgs::default();
            let mut prompt_parts: Vec<String> = Vec::new();
            let mut prompt_only = false;
            let mut prompt_only_consumed = false;
            let mut i = 0usize;
            while i < args.len() {
                let a = &args[i];
                if a == "--" && !prompt_only {
                    prompt_only = true;
                } else if prompt_only {
                    prompt_only_consumed = true;
                    prompt_parts.push(a.clone());
                } else if a == "--help" || a == "-h" {
                    out.action = Action::Help;
                    return Ok(out);
                } else if a == "--version" || a == "-V" {
                    out.action = Action::Version;
                    return Ok(out);
                } else if a == "--yes" || a == "-y" {
                    out.approved = true;
                } else if a == "--allow-shell" {
                    out.allow_shell = true;
                } else if a == "--sandbox-shell" {
                    out.sandbox_shell = true;
                } else if a == "--unattended" {
                    out.unattended = true;
                } else if a == "--tui" {
                    out.tui = true;
                } else if a == "--json" {
                    out.json = true;
                } else if a == "--session" {
                    i += 1;
                    let v = args.get(i).cloned().ok_or("--session needs a value")?;
                    let v = need_value("--session", &v)?;
                    out.session = Some(v);
                } else if a == "--model" || a == "--provider" || a == "--endpoint"
                    || a == "--verify" || a == "--verify-commands" || a == "--lessons" || a == "--deny-tools"
                    || a == "--allow-tools" || a == "--allow-shell-prefixes"
                {
                    i += 1;
                    let v = args.get(i).cloned().ok_or(format!("{a} needs a value"))?;
                    let v = need_value(a, &v)?;
                    match a.as_str() {
                        "--model" => out.model = Some(v),
                        "--provider" => out.provider = Some(v),
                        "--endpoint" => out.endpoint = Some(v),
                        "--verify" => out.verify_command = Some(v),
                        "--verify-commands" => out.verify_commands = Some(v),
                        "--deny-tools" => out.deny_tools = Some(v),
                        "--allow-tools" => out.allow_tools = Some(v),
                        "--allow-shell-prefixes" => out.allow_shell_prefixes = Some(v),
                        _ => out.lessons_file = Some(v),
                    }
                } else if a == "--max-turns" {
                    i += 1;
                    let v = args.get(i).cloned().ok_or("--max-turns needs a value")?;
                    out.max_turns = Some(
                        v.parse::<usize>()
                            .map_err(|_| format!("--max-turns needs a number, got: {v}"))?,
                    );
                } else if let Some(val) =
                    a.strip_prefix("--model=").or_else(|| a.strip_prefix("--provider="))
                        .or_else(|| a.strip_prefix("--endpoint="))
                        .or_else(|| a.strip_prefix("--verify=")).or_else(|| a.strip_prefix("--verify-commands="))
                        .or_else(|| a.strip_prefix("--lessons="))
                        .or_else(|| a.strip_prefix("--deny-tools="))
                        .or_else(|| a.strip_prefix("--allow-tools="))
                        .or_else(|| a.strip_prefix("--allow-shell-prefixes="))
                {
                    let v = need_value(
                        if a.starts_with("--model=") {
                            "--model"
                        } else if a.starts_with("--provider=") {
                            "--provider"
                        } else if a.starts_with("--endpoint=") {
                            "--endpoint"
                        } else if a.starts_with("--verify=") {
                            "--verify"
                        } else if a.starts_with("--verify-commands=") {
                            "--verify-commands"
                        } else if a.starts_with("--deny-tools=") {
                            "--deny-tools"
                        } else if a.starts_with("--allow-tools=") {
                            "--allow-tools"
                        } else if a.starts_with("--allow-shell-prefixes=") {
                            "--allow-shell-prefixes"
                        } else {
                            "--lessons"
                        },
                        val,
                    )?;
                    if a.starts_with("--model=") {
                        out.model = Some(v);
                    } else if a.starts_with("--provider=") {
                        out.provider = Some(v);
                    } else if a.starts_with("--endpoint=") {
                        out.endpoint = Some(v);
                    } else if a.starts_with("--verify=") {
                        out.verify_command = Some(v);
                    } else if a.starts_with("--verify-commands=") {
                        out.verify_commands = Some(v);
                    } else if a.starts_with("--deny-tools=") {
                        out.deny_tools = Some(v);
                    } else if a.starts_with("--allow-tools=") {
                        out.allow_tools = Some(v);
                    } else if a.starts_with("--allow-shell-prefixes=") {
                        out.allow_shell_prefixes = Some(v);
                    } else {
                        out.lessons_file = Some(v);
                    }
                } else if let Some(val) = a.strip_prefix("--session=") {
                    let v = need_value("--session", val)?;
                    out.session = Some(v);
                } else if let Some(v) = a.strip_prefix("--max-turns=") {
                    out.max_turns = Some(
                        v.parse::<usize>()
                            .map_err(|_| format!("--max-turns needs a number, got: {v}"))?,
                    );
                } else if a.starts_with("--") {
                    return Err(format!("unknown flag: {a}"));
                } else if a.starts_with('-') && a.len() > 1 {
                    return Err(format!("unknown flag: {a}"));
                } else if prompt_parts.is_empty() && a.eq_ignore_ascii_case("doctor") {
                    out.action = Action::Doctor;
                } else if prompt_parts.is_empty() && a.eq_ignore_ascii_case("traces") {
                    out.action = Action::Traces;
                } else if prompt_parts.is_empty() && a.eq_ignore_ascii_case("init") {
                    out.action = Action::Init;
                } else if prompt_parts.is_empty()
                    && (a.eq_ignore_ascii_case("serve") || a.eq_ignore_ascii_case("mcp-serve"))
                {
                    out.action = Action::McpServe;
                } else {
                    prompt_parts.push(a.clone());
                }
                i += 1;
            }
            if matches!(out.action, Action::Doctor | Action::Init | Action::McpServe | Action::Traces)
                && !prompt_parts.is_empty()
            {
                return Err(format!("unexpected arguments: {}", prompt_parts.join(" ")));
            }
            if out.action == Action::Interactive && prompt_parts.len() == 1 && !prompt_only_consumed {
                let only = &prompt_parts[0];
                if only.eq_ignore_ascii_case("help") {
                    out.action = Action::Help;
                } else if only.eq_ignore_ascii_case("version") {
                    out.action = Action::Version;
                }
            }
            if !prompt_parts.is_empty() && out.action == Action::Interactive {
                out.action = Action::Once(prompt_parts.join(" "));
            }
            if out.tui && out.action != Action::Interactive {
                return Err("--tui is only for interactive sessions (drop it for one-shot and subcommand runs)".into());
            }
            if out.json && !matches!(out.action, Action::Once(_)) {
                return Err("--json only applies to one-shot runs (drop it for interactive sessions and subcommands)".into());
            }
            if let Some(name) = &out.session {
                if matches!(out.action, Action::Doctor | Action::Init | Action::McpServe | Action::Help | Action::Version) {
                    return Err("--session only applies to interactive, one-shot, and traces runs (drop it here)".into());
                }
                crate::session_store::validate_session_name(name)?;
            }
            if out.approved
                && matches!(out.action, Action::Doctor | Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version)
            {
                return Err("--yes only approves writes/edits for interactive and one-shot runs (drop it for subcommands)".into());
            }
            let run_only_flag = if out.verify_command.is_some() {
                Some("--verify")
            } else if out.verify_commands.is_some() {
                Some("--verify-commands")
            } else if out.lessons_file.is_some() {
                Some("--lessons")
            } else {
                None
            };
            if let Some(flag) = run_only_flag {
                if matches!(out.action, Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version) {
                    return Err(format!("{flag} only applies to interactive, one-shot, and doctor runs (drop it here)"));
                }
            }
            let config_flag = if out.model.is_some() {
                Some("--model")
            } else if out.provider.is_some() {
                Some("--provider")
            } else if out.endpoint.is_some() {
                Some("--endpoint")
            } else if out.max_turns.is_some() {
                Some("--max-turns")
            } else if out.deny_tools.is_some() {
                Some("--deny-tools")
            } else if out.allow_tools.is_some() {
                Some("--allow-tools")
            } else if out.allow_shell_prefixes.is_some() {
                Some("--allow-shell-prefixes")
            } else {
                None
            };
            if let Some(flag) = config_flag {
                if matches!(out.action, Action::Init | Action::McpServe | Action::Traces | Action::Help | Action::Version) {
                    return Err(format!("{flag} only applies to interactive, one-shot, and doctor runs (drop it here)"));
                }
            }
            let gate_flag = if out.allow_shell {
                Some("--allow-shell")
            } else if out.unattended {
                Some("--unattended")
            } else if out.sandbox_shell {
                Some("--sandbox-shell")
            } else {
                None
            };
            if let Some(flag) = gate_flag {
                if matches!(out.action, Action::Init | Action::Traces | Action::Help | Action::Version) {
                    return Err(format!("{flag} only applies to interactive, one-shot, doctor, and mcp-serve runs (drop it here)"));
                }
            }
            Ok(out)
        }
        let mut state: u64 = 0x636c_6961_7267_7331;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool = [
            "--help", "-h", "--version", "-V", "--yes", "-y", "--allow-shell", "--sandbox-shell",
            "--unattended", "--tui", "--json", "--session", "--session=work", "--session=", "--session=../x",
            "--session=bad name", "--model", "--provider", "--endpoint",
            "--verify", "--lessons", "--max-turns", "--model=m1", "--model=",
            "--model=--x", "--provider=mock", "--max-turns=5", "--max-turns=abc",
            "--max-turns=", "--endpoint=http://e", "--verify=make test", "--verify-commands=cargo test | make check", "--verify-commands",
            "--lessons=lessons.md", "--deny-tools=run_shell", "--deny-tools=read_file,write_file",
            "--allow-tools=edit_file", "--allow-shell-prefixes=cargo test", "--deny-tools", "--bogus", "-x", "-", "--", "doctor",
            "Doctor", "DOCTOR", "traces", "init", "serve", "mcp-serve",
            "help", "version", "fix", "the", "bug", "m1", "", " ", "5", "0",
            "-1", "abc", "99999999999999999999999", "--flaglike", "-h",
        ];
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        for _ in 0..4000 {
            let n = (next() % 9) as usize;
            let args: Vec<String> = (0..n)
                .map(|_| pool[(next() as usize) % pool.len()].to_string())
                .collect();
            let want = expected(&args);
            let got = parse_args(&args);
            assert_eq!(got, want, "argv={args:?}");
            match got {
                Ok(_) => ok_cases += 1,
                Err(_) => err_cases += 1,
            }
        }
        assert!(ok_cases > 300, "barely ok: {ok_cases}");
        assert!(err_cases > 300, "barely err: {err_cases}");
    }

    #[test]
    fn parses_prompt_flags_and_subcommands() {
        let a = parse_args(&v(&["--yes", "list", "files"])).unwrap();
        assert_eq!(a.action, Action::Once("list files".into()));
        assert!(a.approved);
        assert_eq!(parse_args(&v(&["doctor"])).unwrap().action, Action::Doctor);
        assert_eq!(parse_args(&v(&["--model=x"])).unwrap().model.as_deref(), Some("x"));
        assert!(parse_args(&v(&["--wat"])).is_err());
    }

    #[test]
    fn subcommand_words_are_case_insensitive_prompt_case_preserved() {
        // `Doctor` / `MCP-SERVE` fell through to Once prompts
        // (an agent turn) instead of dispatching. Subcommand
        // recognition folds case like the REPL (cycle 129);
        // prompt words keep their original casing, and a
        // subcommand-shaped word later in a prompt stays text.
        assert_eq!(parse_args(&v(&["Doctor"])).unwrap().action, Action::Doctor);
        assert_eq!(parse_args(&v(&["DOCTOR"])).unwrap().action, Action::Doctor);
        assert_eq!(parse_args(&v(&["Init"])).unwrap().action, Action::Init);
        assert_eq!(parse_args(&v(&["MCP-SERVE"])).unwrap().action, Action::McpServe);
        assert_eq!(parse_args(&v(&["Serve"])).unwrap().action, Action::McpServe);
        assert_eq!(parse_args(&v(&["HELP"])).unwrap().action, Action::Help);
        assert_eq!(parse_args(&v(&["Version"])).unwrap().action, Action::Version);
        assert_eq!(
            parse_args(&v(&["Fix", "Doctor", "Bug"])).unwrap().action,
            Action::Once("Fix Doctor Bug".into())
        );
        assert_eq!(
            parse_args(&v(&["List", "Files"])).unwrap().action,
            Action::Once("List Files".into())
        );
        // Trailing-word rejection still applies in any case.
        assert!(parse_args(&v(&["Doctor", "please"])).is_err());
        // Bare help/version dispatch only when sole bare word:
        // `help me fix the bug` is a task prompt, not the help
        // action (early return used to swallow the task).
        assert_eq!(
            parse_args(&v(&["help", "me", "fix", "bug"])).unwrap().action,
            Action::Once("help me fix bug".into())
        );
        assert_eq!(
            parse_args(&v(&["version", "extra"])).unwrap().action,
            Action::Once("version extra".into())
        );
        assert_eq!(parse_args(&v(&["help"])).unwrap().action, Action::Help);
        assert_eq!(parse_args(&v(&["version"])).unwrap().action, Action::Version);
        // --yes is run-approval only; with sole-word help it is
        // rejected rather than silently dropped (cycle 156).
        assert!(parse_args(&v(&["help", "--yes"])).is_err());
        // `--` makes everything after it literal prompt text:
        // `-- help` sends the prompt "help", it does not
        // dispatch the help action.
        assert_eq!(
            parse_args(&v(&["--", "help"])).unwrap().action,
            Action::Once("help".into())
        );
        assert_eq!(
            parse_args(&v(&["--", "version"])).unwrap().action,
            Action::Once("version".into())
        );
    }

    #[test]
    fn subcommands_reject_trailing_bare_words() {
        // `doctor please` / `init myfile` set the subcommand
        // action and silently dropped the extra words (init did
        // not even create the named file). Bare trailing words
        // after a no-argument subcommand are an error; flags
        // after the subcommand remain fine.
        assert!(parse_args(&v(&["doctor", "please"])).is_err());
        assert!(parse_args(&v(&["init", "myfile"])).is_err());
        assert!(parse_args(&v(&["mcp-serve", "extra"])).is_err());
        assert!(parse_args(&v(&["serve", "extra"])).is_err());
        assert_eq!(
            parse_args(&v(&["doctor", "--model", "x"])).unwrap().action,
            Action::Doctor
        );
        assert_eq!(parse_args(&v(&["doctor"])).unwrap().action, Action::Doctor);
        // Prompt words still form a Once prompt (not subcommands).
        assert_eq!(
            parse_args(&v(&["fix", "doctor", "bug"])).unwrap().action,
            Action::Once("fix doctor bug".into())
        );
    }

    #[test]
    fn traces_subcommand_parses_and_rejects_run_flags() {
        // Trace export (observability): sole word like doctor,
        // no run-only or config flags ride along silently.
        assert_eq!(parse_args(&v(&["traces"])).unwrap().action, Action::Traces);
        assert_eq!(parse_args(&v(&["TRACES"])).unwrap().action, Action::Traces);
        assert!(parse_args(&v(&["traces", "extra"])).is_err());
        assert!(parse_args(&v(&["traces", "--yes"])).is_err());
        assert!(parse_args(&v(&["traces", "--model", "x"])).is_err());
        assert!(parse_args(&v(&["traces", "--verify", "cargo test"])).is_err());
        assert!(parse_args(&v(&["--tui", "traces"])).is_err());
    }

    #[test]
    fn tui_flag_requires_interactive_mode() {
        // --tui frames only the interactive session. Combined
        // with a prompt or subcommand it was silently ignored
        // (one-shot/doctor output never frames). Reject the
        // combination instead of ignoring the flag.
        let a = parse_args(&v(&["--tui"])).unwrap();
        assert_eq!(a.action, Action::Interactive);
        assert!(a.tui);
        assert!(parse_args(&v(&["--tui", "fix", "bug"])).is_err());
        assert!(parse_args(&v(&["doctor", "--tui"])).is_err());
        assert!(parse_args(&v(&["--tui", "doctor"])).is_err());
        assert!(parse_args(&v(&["--tui", "--", "fix bug"])).is_err());
        // --tui after -- is literal prompt text, not the flag.
        assert!(!parse_args(&v(&["--", "--tui"])).unwrap().tui);
        assert_eq!(
            parse_args(&v(&["--", "--tui"])).unwrap().action,
            Action::Once("--tui".into())
        );
    }

    #[test]
    fn json_flag_requires_one_shot() {
        let a = parse_args(&v(&["--json", "fix", "bug"])).unwrap();
        assert_eq!(a.action, Action::Once("fix bug".into()));
        assert!(a.json);
        // --json only shapes one-shot output.
        assert!(parse_args(&v(&["--json"])).is_err());
        assert!(parse_args(&v(&["--json", "doctor"])).is_err());
        assert!(parse_args(&v(&["doctor", "--json"])).is_err());
        assert!(parse_args(&v(&["--json", "traces"])).is_err());
        // After -- it is literal prompt text, not the flag.
        let a = parse_args(&v(&["--", "--json"])).unwrap();
        assert!(!a.json);
        assert_eq!(a.action, Action::Once("--json".into()));
    }

    #[test]
    fn session_flag_parses_names_and_rejects_traversal() {
        let a = parse_args(&v(&["--session", "work-1", "fix", "bug"])).unwrap();
        assert_eq!(a.action, Action::Once("fix bug".into()));
        assert_eq!(a.session.as_deref(), Some("work-1"));
        let a = parse_args(&v(&["--session=work.2"])).unwrap();
        assert_eq!(a.action, Action::Interactive);
        assert_eq!(a.session.as_deref(), Some("work.2"));
        let a = parse_args(&v(&["--session", "work", "traces"])).unwrap();
        assert_eq!(a.action, Action::Traces);
        assert_eq!(a.session.as_deref(), Some("work"));
        // Name validation: traversal and unsafe names are refused.
        for bad in ["../x", ".hidden", "a/b", "with space", "-lead", "bad!"] {
            assert!(
                parse_args(&v(&["--session", bad, "hi"])).is_err(),
                "accepted {bad:?}"
            );
        }
        // Missing / empty values.
        assert!(parse_args(&v(&["--session"])).is_err());
        assert!(parse_args(&v(&["--session=", "hi"])).is_err());
        assert!(parse_args(&v(&["--session", "--help"])).is_err());
        // Applicability: run actions + traces only.
        for args in [
            vec!["--session", "work", "doctor"],
            vec!["doctor", "--session", "work"],
            vec!["init", "--session", "work"],
            vec!["mcp-serve", "--session", "work"],
        ] {
            let err = parse_args(&v(&args)).unwrap_err();
            assert!(err.contains("--session only applies"), "{args:?}: {err}");
        }
        // After -- it is literal prompt text.
        let a = parse_args(&v(&["--", "--session", "work"])).unwrap();
        assert_eq!(a.session, None);
        assert_eq!(a.action, Action::Once("--session work".into()));
    }

    #[test]
    fn yes_flag_requires_run_actions() {
        // --yes approves writes/edits for interactive and
        // one-shot runs only. With doctor/init/mcp-serve (and
        // sole-word help/version) it was silently dropped:
        // mcp-serve gates on config auto_approve, not --yes.
        assert!(parse_args(&v(&["doctor", "--yes"])).is_err());
        assert!(parse_args(&v(&["--yes", "doctor"])).is_err());
        assert!(parse_args(&v(&["init", "-y"])).is_err());
        assert!(parse_args(&v(&["mcp-serve", "--yes"])).is_err());
        assert!(parse_args(&v(&["--yes", "help"])).is_err());
        assert!(parse_args(&v(&["--yes", "version"])).is_err());
        // Run actions unaffected.
        let a = parse_args(&v(&["--yes"])).unwrap();
        assert_eq!(a.action, Action::Interactive);
        assert!(a.approved);
        let a = parse_args(&v(&["--yes", "fix", "bug"])).unwrap();
        assert_eq!(a.action, Action::Once("fix bug".into()));
        assert!(a.approved);
        // Config flags with doctor remain allowed (they change
        // the cfg doctor displays).
        assert_eq!(
            parse_args(&v(&["doctor", "--model", "x"])).unwrap().action,
            Action::Doctor
        );
    }

    #[test]
    fn verify_lessons_require_run_or_doctor_actions() {
        // --verify/--lessons drive the agent loop (and doctor
        // displays them), but mcp-serve/init/help/version
        // never read them: silently ignored there. Reject.
        assert!(parse_args(&v(&["mcp-serve", "--verify", "cargo test"])).is_err());
        assert!(parse_args(&v(&["mcp-serve", "--lessons", "x.md"])).is_err());
        assert!(parse_args(&v(&["init", "--verify", "cargo test"])).is_err());
        assert!(parse_args(&v(&["--lessons", "x.md", "help"])).is_err());
        assert!(parse_args(&v(&["--verify", "cargo test", "version"])).is_err());
        // Run actions and doctor (which displays them) fine.
        assert_eq!(
            parse_args(&v(&["doctor", "--verify", "cargo test"])).unwrap().action,
            Action::Doctor
        );
        assert_eq!(
            parse_args(&v(&["doctor", "--lessons", "x.md"])).unwrap().action,
            Action::Doctor
        );
        let a = parse_args(&v(&["--verify", "cargo test"])).unwrap();
        assert_eq!(a.action, Action::Interactive);
        assert_eq!(a.verify_command.as_deref(), Some("cargo test"));
        assert_eq!(
            parse_args(&v(&["--verify", "cargo test", "fix", "bug"])).unwrap().action,
            Action::Once("fix bug".into())
        );
    }

    #[test]
    fn config_flags_require_run_or_doctor_actions() {
        // --model/--provider/--endpoint/--max-turns change cfg
        // for the agent loop and doctor's display. Init writes
        // a hardcoded template and mcp-serve never builds an
        // agent: both silently ignored the flags. Reject.
        assert!(parse_args(&v(&["init", "--model", "x"])).is_err());
        assert!(parse_args(&v(&["mcp-serve", "--provider", "mock"])).is_err());
        assert!(parse_args(&v(&["--endpoint", "http://x", "serve"])).is_err());
        assert!(parse_args(&v(&["--max-turns", "5", "help"])).is_err());
        assert!(parse_args(&v(&["--provider", "mock", "version"])).is_err());
        // Doctor displays them: still allowed there and on runs.
        assert_eq!(
            parse_args(&v(&["doctor", "--model", "x"])).unwrap().action,
            Action::Doctor
        );
        assert_eq!(
            parse_args(&v(&["--model", "x", "fix", "bug"])).unwrap().action,
            Action::Once("fix bug".into())
        );
        assert_eq!(
            parse_args(&v(&["--max-turns", "5"])).unwrap().action,
            Action::Interactive
        );
    }

    #[test]
    fn gate_flags_require_consumer_actions() {
        // --allow-shell/--unattended/--sandbox-shell gate consumers are the
        // agent loop (interactive/once), doctor (displays the
        // resulting cfg), and mcp-serve (gates mutations).
        // Init writes a hardcoded template and sole-word
        // help/version only print text: both ignored them.
        assert!(parse_args(&v(&["init", "--allow-shell"])).is_err());
        assert!(parse_args(&v(&["--unattended", "init"])).is_err());
        assert!(parse_args(&v(&["--allow-shell", "help"])).is_err());
        assert!(parse_args(&v(&["--unattended", "version"])).is_err());
        assert!(parse_args(&v(&["init", "--sandbox-shell"])).is_err());
        assert!(parse_args(&v(&["--sandbox-shell", "help"])).is_err());
        assert!(parse_args(&v(&["traces", "--sandbox-shell"])).is_err());
        // Consumers unaffected.
        assert_eq!(
            parse_args(&v(&["mcp-serve", "--allow-shell"])).unwrap().action,
            Action::McpServe
        );
        assert_eq!(
            parse_args(&v(&["mcp-serve", "--unattended"])).unwrap().action,
            Action::McpServe
        );
        assert_eq!(
            parse_args(&v(&["doctor", "--allow-shell"])).unwrap().action,
            Action::Doctor
        );
        assert_eq!(
            parse_args(&v(&["mcp-serve", "--sandbox-shell"])).unwrap().action,
            Action::McpServe
        );
        let s = parse_args(&v(&["--sandbox-shell", "doctor"])).unwrap();
        assert_eq!(s.action, Action::Doctor);
        assert!(s.sandbox_shell);
        let a = parse_args(&v(&["--unattended", "fix", "bug"])).unwrap();
        assert_eq!(a.action, Action::Once("fix bug".into()));
        assert!(a.unattended);
    }

    #[test]
    fn empty_space_form_values_rejected() {
        // --flag= empty forms error (cycle 81); the space form
        // --model "" slipped through with an empty model that
        // only failed later at the provider.
        assert!(parse_args(&v(&["--model", ""])).is_err());
        assert!(parse_args(&v(&["--provider", ""])).is_err());
        assert!(parse_args(&v(&["--endpoint", "  "])).is_err());
        assert!(parse_args(&v(&["--verify", ""])).is_err());
        assert!(parse_args(&v(&["--lessons", ""])).is_err());
    }

    #[test]
    fn rejects_unknown_short_flags_empty_values_and_flag_values() {
        // Unknown long flags already error; short typos fell
        // through to prompt text, empty --flag= values were
        // accepted as Some(""), and --model consumed the next
        // flag as its value. All must error loudly instead.
        assert!(parse_args(&v(&["-x"])).is_err());
        assert!(parse_args(&v(&["-q"])).is_err());
        assert!(parse_args(&v(&["--model="])).is_err());
        assert!(parse_args(&v(&["--verify="])).is_err());
        assert!(parse_args(&v(&["--endpoint="])).is_err());
        assert!(parse_args(&v(&["--model", "--yes"])).is_err());
        assert!(parse_args(&v(&["--endpoint", "--tui"])).is_err());
        assert!(parse_args(&v(&["--lessons", "--unattended"])).is_err());
        // Equals forms must enforce the same value rules as the
        // space forms (trim-empty and leading "--" rejected):
        // --model= / --verify=--flag slipped through with values
        // the space forms refuse.
        assert!(parse_args(&v(&["--model= "])).is_err());
        assert!(parse_args(&v(&["--provider=--x"])).is_err());
        assert!(parse_args(&v(&["--endpoint=  "])).is_err());
        assert!(parse_args(&v(&["--verify=--unattended"])).is_err());
        assert!(parse_args(&v(&["--lessons= "])).is_err());
        // Known short flags and lone "-" still work.
        assert!(parse_args(&v(&["-y", "hi"])).unwrap().approved);
        assert_eq!(
            parse_args(&v(&["-"])).unwrap().action,
            Action::Once("-".into())
        );
        // "--" separator: everything after is prompt, verbatim.
        assert_eq!(
            parse_args(&v(&["--", "-5 degrees", "--help"])).unwrap().action,
            Action::Once("-5 degrees --help".into())
        );
    }

    #[test]
    fn parses_max_turns_forms_and_rejects_non_numbers() {
        assert_eq!(parse_args(&v(&["--max-turns", "25"])).unwrap().max_turns, Some(25));
        assert_eq!(parse_args(&v(&["--max-turns=7"])).unwrap().max_turns, Some(7));
        assert!(parse_args(&v(&["--max-turns"])).is_err());
        assert!(parse_args(&v(&["--max-turns=abc"])).is_err());
        assert!(parse_args(&v(&["--max-turns", "abc"])).is_err());
        assert_eq!(
            parse_args(&v(&["--verify", "cargo test"])).unwrap().verify_command.as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            parse_args(&v(&["--verify=cargo test"])).unwrap().verify_command.as_deref(),
            Some("cargo test")
        );
        assert!(parse_args(&v(&["--verify"])).is_err());
        assert_eq!(
            parse_args(&v(&["--lessons", ".autobuild/lessons.md"])).unwrap().lessons_file.as_deref(),
            Some(".autobuild/lessons.md")
        );
        assert_eq!(
            parse_args(&v(&["--lessons=notes.md"])).unwrap().lessons_file.as_deref(),
            Some("notes.md")
        );
        assert!(parse_args(&v(&["--lessons"])).is_err());
    }
}
