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
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedArgs {
    pub action: Action,
    pub approved: bool,
    pub allow_shell: bool,
    pub unattended: bool,
    pub tui: bool,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub endpoint: Option<String>,
}

impl Default for ParsedArgs {
    fn default() -> Self {
        Self {
            action: Action::Interactive,
            approved: false,
            allow_shell: false,
            unattended: false,
            tui: false,
            model: None,
            provider: None,
            endpoint: None,
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut out = ParsedArgs::default();
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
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
            "--unattended" => out.unattended = true,
            "--tui" => out.tui = true,
            "--model" => {
                i += 1;
                out.model = Some(args.get(i).cloned().ok_or("--model needs a value")?);
            }
            "--provider" => {
                i += 1;
                out.provider = Some(args.get(i).cloned().ok_or("--provider needs a value")?);
            }
            "--endpoint" => {
                i += 1;
                out.endpoint = Some(args.get(i).cloned().ok_or("--endpoint needs a value")?);
            }
            x if x.starts_with("--model=") => out.model = Some(x["--model=".len()..].into()),
            x if x.starts_with("--provider=") => {
                out.provider = Some(x["--provider=".len()..].into())
            }
            x if x.starts_with("--endpoint=") => {
                out.endpoint = Some(x["--endpoint=".len()..].into())
            }
            x if x.starts_with("--") => return Err(format!("unknown flag: {x}")),
            "help" if prompt_parts.is_empty() => {
                out.action = Action::Help;
                return Ok(out);
            }
            "version" if prompt_parts.is_empty() => {
                out.action = Action::Version;
                return Ok(out);
            }
            "doctor" if prompt_parts.is_empty() => out.action = Action::Doctor,
            "init" if prompt_parts.is_empty() => out.action = Action::Init,
            "serve" | "mcp-serve" if prompt_parts.is_empty() => out.action = Action::McpServe,
            other => prompt_parts.push(other.to_string()),
        }
        i += 1;
    }
    if !prompt_parts.is_empty() && out.action == Action::Interactive {
        out.action = Action::Once(prompt_parts.join(" "));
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
    fn parses_prompt_flags_and_subcommands() {
        let a = parse_args(&v(&["--yes", "list", "files"])).unwrap();
        assert_eq!(a.action, Action::Once("list files".into()));
        assert!(a.approved);
        assert_eq!(parse_args(&v(&["doctor"])).unwrap().action, Action::Doctor);
        assert_eq!(parse_args(&v(&["--model=x"])).unwrap().model.as_deref(), Some("x"));
        assert!(parse_args(&v(&["--wat"])).is_err());
    }
}
