//! Starts a coding agent that talks to Wold, and shows what it used.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::api::{Api, Model};
use crate::config::{self, Config, Search};
use crate::{keep, receipt, saving, search, tools};

/// Money is set aside for the longest possible answer, so an agent that asks
/// for more than it needs runs out of allowance early.
pub const LONGEST_ANSWER: u64 = 32_000;

/// A program we know how to connect.
pub struct Agent {
    pub command: &'static str,
    pub name: &'static str,
    /// Where to get it.
    home: &'static str,
    /// Whether we can give it a web search.
    searches: bool,
    prepare: fn(&Setup, &mut Start) -> Result<()>,
}

/// What an agent has to know.
pub struct Setup<'a> {
    pub program: &'a Path,
    config: &'a Config,
    pub address: &'a str,
    pub key: &'a str,
    pub model: &'a Model,
    pub models: &'a [Model],
    pub search: Option<&'a Search>,
}

/// The agent, about to be started.
pub struct Start {
    pub command: Command,
    pub args: Vec<OsString>,
}

impl Start {
    /// Puts options before what was typed.
    pub fn options<T: Into<OsString>>(&mut self, options: impl IntoIterator<Item = T>) {
        self.args.splice(0..0, options.into_iter().map(Into::into));
    }
}

const fn agent(
    command: &'static str,
    name: &'static str,
    home: &'static str,
    prepare: fn(&Setup, &mut Start) -> Result<()>,
) -> Agent {
    let searches = false;
    Agent {
        command,
        name,
        home,
        searches,
        prepare,
    }
}

pub const CLAUDE: &str = "claude";
pub const OPENCODE: &str = "opencode";
pub const CODEX: &str = "codex";
/// Where Claude Code finds the key of a session.
pub const CLAUDE_KEY: &str = "ANTHROPIC_AUTH_TOKEN";

/// Each of these was tried with a real model before it came here.
pub static AGENTS: [Agent; 13] = [
    Agent {
        searches: true,
        ..agent(
            CLAUDE,
            "Claude Code",
            "https://claude.com/claude-code",
            start_claude,
        )
    },
    Agent {
        searches: true,
        ..agent(OPENCODE, "OpenCode", "https://opencode.ai", start_opencode)
    },
    agent(
        CODEX,
        "Codex",
        "https://developers.openai.com/codex/cli",
        tools::codex,
    ),
    agent("pi", "Pi", "https://pi.dev", tools::pi),
    Agent {
        searches: true,
        ..agent("kilo", "Kilo Code", "https://kilo.ai/cli", tools::kilo)
    },
    agent(
        "qwen",
        "Qwen Code",
        "https://github.com/QwenLM/qwen-code",
        tools::qwen,
    ),
    agent(
        "kimi",
        "Kimi Code",
        "https://github.com/MoonshotAI/kimi-code",
        tools::kimi,
    ),
    agent(
        "copilot",
        "GitHub Copilot CLI",
        "https://github.com/features/copilot/cli",
        tools::copilot,
    ),
    agent("droid", "Droid", "https://factory.ai", tools::droid),
    agent(
        "crush",
        "Crush",
        "https://github.com/charmbracelet/crush",
        tools::crush,
    ),
    agent(
        "goose",
        "Goose",
        "https://block.github.io/goose",
        tools::goose,
    ),
    agent(
        "vibe",
        "Mistral Vibe",
        "https://github.com/mistralai/mistral-vibe",
        tools::vibe,
    ),
    agent("aider", "Aider", "https://aider.chat", tools::aider),
];

impl Agent {
    pub fn find(command: &str) -> Option<&'static Self> {
        AGENTS.iter().find(|a| a.command == command)
    }

    /// The full path, because Windows starts `claude.cmd` only by its path.
    pub fn program(&self) -> Result<PathBuf> {
        which::which(self.command)
            .ok()
            .with_context(|| format!("{} bulunamadı. Önce onu kur: {}", self.name, self.home))
    }
}

pub fn run(agent: &Agent, args: Vec<OsString>) -> Result<ExitCode> {
    // Without a key there is nothing to do, whatever is installed.
    let config = Config::needed()?;
    begin(config, &agent.program()?, Some(agent), args)
}

/// `wold calistir <program>`: for everything that is not in the list.
pub fn run_other(mut args: Vec<OsString>) -> Result<ExitCode> {
    if args.is_empty() {
        bail!("Hangi programı açayım? Örnek: wold calistir python deneme.py");
    }
    let config = Config::needed()?;
    let name = args.remove(0);
    let program = which::which(&name)
        .ok()
        .with_context(|| format!("{} bulunamadı.", name.to_string_lossy()))?;
    begin(config, &program, None, args)
}

fn begin(
    mut config: Config,
    program: &Path,
    agent: Option<&Agent>,
    args: Vec<OsString>,
) -> Result<ExitCode> {
    let api = Api::new(&config.key)?;
    let start = api.latest()?.now;
    let models = api.models()?;
    let model = models
        .iter()
        .find(|m| m.is(&config.model))
        .with_context(|| {
            format!(
                "{} artık açık değil. Yenisini seç: wold model",
                config.model
            )
        })?;

    if let Some(agent) = agent
        && args.is_empty()
    {
        if agent.searches {
            search::ask_once(&mut config)?;
        }
        if agent.command == CLAUDE {
            saving::tell_once(&mut config)?;
        }
    }
    if let Some(agent) = agent {
        // A question would only be in the way of a single command.
        keep::on_start(agent, &mut config, &models, args.is_empty());
    }
    let setup = Setup {
        program,
        config: &config,
        address: &api.address,
        key: &config.key,
        model,
        models: &models,
        search: config.search.as_ref(),
    };
    let command = Command::new(program);
    let mut ready = Start { command, args };
    agent.map_or(tools::other as fn(&Setup, &mut Start) -> _, |a| a.prepare)(&setup, &mut ready)?;
    // Ctrl+C is for the agent. We stay to print the receipt.
    let _ = ctrlc::set_handler(|| {});
    let status = ready
        .command
        .args(ready.args)
        .status()
        .with_context(|| format!("{} açılamadı", program.display()))?;
    show_receipt(&api, start);
    let code = status.code().and_then(|c| u8::try_from(c).ok());
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

/// The same things, for the settings that stay.
pub fn settings_for<'a>(
    agent: &Agent,
    config: &'a Config,
    models: &'a [Model],
) -> Result<Setup<'a>> {
    // OpenCode may be here as an app only. Then we take it for a new one.
    let program = match agent.program() {
        Err(_) if agent.command == OPENCODE => OPENCODE.into(),
        found => found?,
    };
    let model = models.iter().find(|m| m.is(&config.model));
    Ok(Setup {
        // It lives as long as we do, and that is not long.
        program: Box::leak(program.into_boxed_path()),
        config,
        address: Box::leak(
            crate::api::address("WOLD_API_URL", crate::api::ADDRESS)?.into_boxed_str(),
        ),
        key: &config.key,
        model: model.context("Model artık açık değil. Yenisini seç: wold model")?,
        models,
        search: config.search.as_ref(),
    })
}

fn start_claude(setup: &Setup, start: &mut Start) -> Result<()> {
    // Another way to Claude in the environment would win over ours.
    for other in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_CUSTOM_HEADERS",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
    ] {
        start.command.env_remove(other);
    }
    let settings = claude(setup.address, setup.key, setup.model, setup.models);
    start.command.envs(settings);
    let web = search::for_claude(setup.search)?;
    let tools = saving::option(setup.config, &start.args);
    // A project folder can bring its own settings, and they win over
    // the environment. It must not send the key to another address.
    if start
        .args
        .iter()
        .all(|a| !a.to_string_lossy().starts_with("--settings"))
    {
        // Its own search runs at Anthropic and fails here.
        let settings = json!({
            "env": { "ANTHROPIC_BASE_URL": setup.address },
            "permissions": { "allow": search::allowed(setup.search), "deny": ["WebSearch"] },
        });
        let file = config::beside("claude.json", &settings.to_string())?;
        start.options([OsString::from("--settings"), file.into()]);
    }
    if let Some(web) = web {
        let file = config::beside("claude-web.json", &web.to_string())?;
        // In one piece, or it would take the next word for a file too.
        let mut option = OsString::from("--mcp-config=");
        option.push(file);
        start.options([option]);
    }
    start.options(tools);
    Ok(())
}

/// OpenCode changed the shape of its settings with version 2.
pub fn is_modern(opencode: &Path) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        let version = Command::new(opencode).arg("--version").output();
        let version = version.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        major(&version.unwrap_or_default()).is_none_or(|v| v >= 2)
    })
}

fn start_opencode(setup: &Setup, start: &mut Start) -> Result<()> {
    let modern = is_modern(setup.program);
    if modern {
        stand_alone(&mut start.args);
    }
    let mut settings = opencode(modern, setup.address, setup.model, setup.models);
    search::for_opencode(modern, setup.search, &mut settings)?;
    start
        .command
        .env("WOLD_API_KEY", setup.key)
        .env("OPENCODE_CONFIG_CONTENT", settings.to_string());
    Ok(())
}

/// On stderr: the agent's own output may be read by another program.
fn show_receipt(api: &Api, start: i64) {
    for attempt in 0..4 {
        match api.since(start) {
            // An answer that was cut off is billed a moment later.
            Ok(Some(receipt)) if receipt.running && attempt < 3 => {
                std::thread::sleep(Duration::from_millis(700));
            }
            Ok(Some(receipt)) => {
                eprintln!("\n{}\n", receipt::render("Bu oturumun Wold fişi", &receipt));
                return;
            }
            // Nothing was used, or the receipt can be had later.
            _ => return,
        }
    }
}

pub fn claude(
    address: &str,
    key: &str,
    model: &Model,
    models: &[Model],
) -> Vec<(&'static str, String)> {
    let id = model.id.clone();
    // For titles and other small jobs in the background.
    let small = models
        .iter()
        .filter(|m| m.may_help(model))
        .min_by(|a, b| a.output_price().total_cmp(&b.output_price()))
        .map_or_else(|| id.clone(), |m| m.id.clone());
    let longest = model.max_output_tokens.min(LONGEST_ANSWER);
    vec![
        ("ANTHROPIC_BASE_URL", address.to_owned()),
        (CLAUDE_KEY, key.to_owned()),
        ("ANTHROPIC_MODEL", id.clone()),
        ("ANTHROPIC_DEFAULT_FABLE_MODEL", id.clone()),
        ("ANTHROPIC_DEFAULT_OPUS_MODEL", id.clone()),
        ("ANTHROPIC_DEFAULT_SONNET_MODEL", id),
        ("ANTHROPIC_DEFAULT_HAIKU_MODEL", small),
        // It does not know our models and would guess their size.
        (
            "CLAUDE_CODE_MAX_CONTEXT_TOKENS",
            model.context_tokens.to_string(),
        ),
        ("CLAUDE_CODE_MAX_OUTPUT_TOKENS", longest.to_string()),
        // A changing line at the top of the prompt would defeat the cache.
        ("CLAUDE_CODE_ATTRIBUTION_HEADER", "0".into()),
        // Tools loaded later come back as a content type the gateway refuses.
        ("ENABLE_TOOL_SEARCH", "false".into()),
    ]
}

/// What OpenCode has to know, in the shape of its version.
pub fn opencode(modern: bool, address: &str, model: &Model, models: &[Model]) -> Value {
    let base = format!("{address}/v1");
    let list: serde_json::Map<String, Value> = models
        .iter()
        .map(|m| {
            let output = m.max_output_tokens.min(LONGEST_ANSWER);
            let limit = json!({ "context": m.context_tokens, "output": output });
            let mut entry = json!({ "name": m.name, "limit": limit });
            // Otherwise it sends pictures to models that cannot see them.
            if modern {
                entry["capabilities"] =
                    json!({ "tools": true, "input": m.reads(), "output": ["text"] });
            } else {
                entry["attachment"] = m.images.into();
                entry["modalities"] = json!({ "input": m.reads(), "output": ["text"] });
            }
            (m.id.clone(), entry)
        })
        .collect();
    let chosen = format!("wold/{}", model.id);
    if modern {
        json!({ "model": chosen, "providers": { "wold": {
            "name": "Wold", "env": ["WOLD_API_KEY"],
            "package": "@opencode/ai/providers/openai-compatible",
            "settings": { "baseURL": base }, "models": list,
        } } })
    } else {
        // Left alone, it may pick another one for titles.
        json!({ "model": chosen, "small_model": chosen, "provider": { "wold": {
            "name": "Wold", "npm": "@ai-sdk/openai-compatible",
            "options": { "baseURL": base, "apiKey": "{env:WOLD_API_KEY}" }, "models": list,
        } } })
    }
}

/// The shared background server would not see our settings. The option goes
/// after the word that starts a session, other commands do not know it.
fn stand_alone(args: &mut Vec<OsString>) {
    let first = args.first().map(|a| a.to_string_lossy());
    let place = match first.as_deref() {
        Some("run" | "mini") => 1,
        Some(word) if !word.starts_with('-') && !Path::new(word).is_dir() => return,
        _ => 0,
    };
    args.insert(place, "--standalone".into());
}

/// "opencode v2.0.21" and "1.3.4" alike.
fn major(version: &str) -> Option<u32> {
    let start = version.find(|c: char| c.is_ascii_digit())?;
    version[start..].split('.').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(major("opencode v2.0.21\n"), Some(2));
        assert_eq!(major("1.3.4"), Some(1));
        assert_eq!(major(""), None);
    }

    #[test]
    fn small_jobs_stay_as_private_as_the_chosen_model() {
        let model = |id: &str, price: &str, zero_retention: bool, uncensored: bool| -> Model {
            serde_json::from_value(json!({
                "id": id, "name": id, "context_tokens": 1000, "max_output_tokens": 100,
                "zero_retention": zero_retention, "uncensored": uncensored, "flex": id.ends_with("-flex"),
                "free": id.starts_with("gift"),
                "price_usd_per_million_tokens": { "output": price },
            }))
            .unwrap()
        };
        let models = [
            model("kept", "3", true, false),
            model("kept-cheap", "2", true, false),
            model("plain", "3", false, false),
            model("plain-cheap", "1", false, false),
            model("wild", "0.5", false, true),
            model("dear-flex", "0.7", false, false),
            model("cheap-flex", "0.6", false, false),
            model("gift", "0", false, false),
        ];
        for (chosen, small) in [
            ("kept", "kept-cheap"),
            ("kept-cheap", "kept-cheap"),
            ("plain", "plain-cheap"),
            ("wild", "wild"),
            ("dear-flex", "cheap-flex"),
            ("gift", "gift"),
        ] {
            let chosen = models.iter().find(|m| m.id == chosen).unwrap();
            let settings = claude("http://localhost", "key", chosen, &models);
            assert!(settings.contains(&("ANTHROPIC_DEFAULT_HAIKU_MODEL", small.to_owned())));
        }
        // Before the server knew the difference.
        let old: Model = serde_json::from_value(json!({
            "id": "a", "name": "a", "context_tokens": 1, "max_output_tokens": 1,
            "price_usd_per_million_tokens": { "output": "1" },
        }))
        .unwrap();
        assert!(!old.zero_retention && !old.uncensored && !old.flex && !old.free);
    }

    #[test]
    fn opencode_gets_its_own_server() {
        for (typed, sent) in [
            ("", "--standalone"),
            ("--continue", "--standalone --continue"),
            (".", "--standalone ."),
            ("run merhaba", "run --standalone merhaba"),
            ("models", "models"),
        ] {
            let mut args: Vec<OsString> = typed.split_whitespace().map(Into::into).collect();
            stand_alone(&mut args);
            let args: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
            assert_eq!(args.join(" "), sent);
        }
    }
}
