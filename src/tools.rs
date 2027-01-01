//! How each coding tool is told to use Wold.
//!
//! Always through its environment, its options or a file of ours, so that its
//! own settings stay as they are. The key only ever goes into the environment:
//! other programs can read the options, and files outlive the session.

use std::ffi::OsString;

use anyhow::{Result, bail};
use serde_json::json;

use crate::agent::{LONGEST_ANSWER, Setup, Start, opencode};
use crate::{config, search};

const KEY: &str = "WOLD_API_KEY";

/// Words that start something else than a session. They do not know our
/// options.
fn starts_a_session(args: &[OsString], others: &[&str]) -> bool {
    args.first()
        .is_none_or(|first| !others.contains(&&*first.to_string_lossy()))
}

impl Setup<'_> {
    /// Where the OpenAI format is served.
    fn base(&self) -> String {
        format!("{}/v1", self.address)
    }

    fn answer(&self) -> u64 {
        self.model.max_output_tokens.min(LONGEST_ANSWER)
    }

    /// What is left for the question.
    fn question(&self) -> u64 {
        self.model.context_tokens.saturating_sub(self.answer())
    }
}

pub fn codex(setup: &Setup, start: &mut Start) -> Result<()> {
    let settings = [
        ("model", setup.model.id.clone()),
        ("model_provider", "wold".into()),
        ("model_providers.wold.name", "Wold".into()),
        ("model_providers.wold.base_url", setup.base()),
        ("model_providers.wold.env_key", KEY.into()),
        ("model_providers.wold.wire_api", "responses".into()),
        (
            "model_context_window",
            setup.model.context_tokens.to_string(),
        ),
        // Its own search runs at OpenAI.
        ("web_search", "disabled".into()),
    ];
    let options = settings.map(|(name, value)| ["-c".to_owned(), format!("{name}={value}")]);
    start.options(options.concat());
    start.command.env(KEY, setup.key);
    Ok(())
}

pub fn pi(setup: &Setup, start: &mut Start) -> Result<()> {
    start.command.env(KEY, setup.key);
    let others = ["install", "remove", "uninstall", "update", "list", "config"];
    if !starts_a_session(&start.args, &others) {
        return Ok(());
    }
    let models: Vec<_> = setup
        .models
        .iter()
        .map(|m| {
            json!({ "id": m.id, "name": m.name, "reasoning": false, "input": m.reads(),
                "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0 },
                "contextWindow": m.context_tokens, "maxTokens": m.max_output_tokens.min(LONGEST_ANSWER) })
        })
        .collect();
    let provider = json!({ "name": "Wold", "baseUrl": setup.base(),
        "api": "openai-completions", "models": models });
    let file = config::beside(
        "pi.ts",
        &format!(
            "export default (pi: any) =>\n  pi.registerProvider(\"wold\", {{ ...{provider}, apiKey: process.env.{KEY} }});\n"
        ),
    )?;
    start.args.splice(0..0, ["--extension".into(), file.into()]);
    start.options(["--provider", "wold", "--model", &setup.model.id]);
    Ok(())
}

/// A relative of OpenCode, with the settings of its first version.
pub fn kilo(setup: &Setup, start: &mut Start) -> Result<()> {
    let mut settings = opencode(false, setup.address, setup.model, setup.models);
    search::for_opencode(false, setup.search, &mut settings)?;
    start
        .command
        .env(KEY, setup.key)
        .env("KILO_CONFIG_CONTENT", settings.to_string());
    Ok(())
}

pub fn qwen(setup: &Setup, start: &mut Start) -> Result<()> {
    start
        .command
        .env("OPENAI_API_KEY", setup.key)
        .env("OPENAI_BASE_URL", setup.base())
        .env("OPENAI_MODEL", &setup.model.id);
    let others = [
        "agents",
        "attach",
        "autofix-pr",
        "auth",
        "batch",
        "board",
        "channel",
        "extensions",
        "hooks",
        "mcp",
        "memory",
        "review",
        "sandbox",
        "serve",
        "daemon",
        "sessions",
        "update",
    ];
    if starts_a_session(&start.args, &others) {
        let base = setup.base();
        start.options([
            "--auth-type",
            "openai",
            "--openai-base-url",
            &base,
            "--model",
            &setup.model.id,
        ]);
    }
    Ok(())
}

pub fn goose(setup: &Setup, start: &mut Start) -> Result<()> {
    // Alone it starts its own setup when it was never set up before.
    if start.args.is_empty() {
        start.args.push("session".into());
    }
    start.command.envs([
        ("GOOSE_PROVIDER", "openai"),
        ("GOOSE_MODEL", &setup.model.id),
        (
            "GOOSE_CONTEXT_LIMIT",
            &setup.model.context_tokens.to_string(),
        ),
        ("OPENAI_HOST", setup.address),
        ("OPENAI_BASE_PATH", "v1/chat/completions"),
        ("OPENAI_API_KEY", setup.key),
    ]);
    Ok(())
}

pub fn copilot(setup: &Setup, start: &mut Start) -> Result<()> {
    // A list of providers would win over ours.
    start.command.env_remove("COPILOT_PROVIDERS_CONFIG").envs([
        ("COPILOT_PROVIDER_BASE_URL", setup.base()),
        ("COPILOT_PROVIDER_API_KEY", setup.key.to_owned()),
        ("COPILOT_PROVIDER_TYPE", "openai".into()),
        ("COPILOT_MODEL", setup.model.id.clone()),
        (
            "COPILOT_PROVIDER_MAX_PROMPT_TOKENS",
            setup.question().to_string(),
        ),
        (
            "COPILOT_PROVIDER_MAX_OUTPUT_TOKENS",
            setup.answer().to_string(),
        ),
    ]);
    Ok(())
}

/// Crush keeps the model picked last in a file that wins over the settings.
/// It gets one of ours, new every time.
pub fn crush(setup: &Setup, start: &mut Start) -> Result<()> {
    let models: Vec<_> = setup
        .models
        .iter()
        .map(|m| {
            json!({ "id": m.id, "name": m.name, "context_window": m.context_tokens,
                "supports_attachments": m.images,
                "default_max_tokens": m.max_output_tokens.min(LONGEST_ANSWER) })
        })
        .collect();
    let chosen = json!({ "provider": "wold", "model": setup.model.id });
    let settings = json!({
        "providers": { "wold": { "name": "Wold", "type": "openai-compat",
            "base_url": setup.base(), "api_key": format!("${KEY}"), "models": models } },
        "models": { "large": chosen, "small": chosen },
    });
    let file = config::beside("crush/crush.json", &settings.to_string())?;
    start
        .command
        .env(KEY, setup.key)
        .env("CRUSH_GLOBAL_DATA", file.with_file_name(""));
    Ok(())
}

pub fn droid(setup: &Setup, start: &mut Start) -> Result<()> {
    let settings = json!({
        "customModels": [{ "id": "custom:wold", "model": setup.model.id,
            "displayName": format!("{} (Wold)", setup.model.name),
            "provider": "generic-chat-completion-api", "baseUrl": setup.base(),
            "apiKey": format!("${{{KEY}}}"),
            "maxOutputTokens": setup.answer(), "maxContextLimit": setup.question() }],
        "sessionDefaultSettings": { "model": "custom:wold" },
    });
    let file = config::beside("droid.json", &settings.to_string())?;
    start.command.env(KEY, setup.key);
    start.args.splice(0..0, ["--settings".into(), file.into()]);
    Ok(())
}

pub fn vibe(setup: &Setup, start: &mut Start) -> Result<()> {
    let providers = json!([{ "name": "wold", "api_base": setup.base(), "api_key_env_var": KEY,
        "api_style": "openai", "backend": "generic" }]);
    // It shortens the conversation when this is reached.
    let models = json!([{ "name": setup.model.id, "provider": "wold", "alias": "wold",
        "display_name": setup.model.name, "auto_compact_threshold": setup.question() * 9 / 10 }]);
    start
        .command
        .env(KEY, setup.key)
        .env("VIBE_ACTIVE_MODEL", "wold")
        .env("VIBE_PROVIDERS", providers.to_string())
        .env("VIBE_MODELS", models.to_string());
    Ok(())
}

pub fn kimi(setup: &Setup, start: &mut Start) -> Result<()> {
    start.command.envs([
        ("KIMI_MODEL_NAME", setup.model.id.clone()),
        ("KIMI_MODEL_PROVIDER_TYPE", "openai".into()),
        ("KIMI_MODEL_BASE_URL", setup.base()),
        ("KIMI_MODEL_API_KEY", setup.key.to_owned()),
        (
            "KIMI_MODEL_MAX_CONTEXT_SIZE",
            setup.model.context_tokens.to_string(),
        ),
    ]);
    Ok(())
}

pub fn aider(setup: &Setup, start: &mut Start) -> Result<()> {
    if setup.model.flex {
        bail!(
            "Aider dosya değişikliklerini düz metin olarak alır, Wold Koruma onları denetleyemez. Bu yüzden Ekonomik (Flex) modellerle açılmaz. `wold model` ile başka bir model seç."
        );
    }
    // Projects often keep an OpenAI key in their `.env`, which aider reads.
    // The names of another kind of provider stay clear of it.
    let name = format!("litellm_proxy/{}", setup.model.id);
    let model = json!({ &name: { "litellm_provider": "litellm_proxy", "mode": "chat",
        "max_input_tokens": setup.question(), "max_output_tokens": setup.answer() } });
    let file = config::beside("aider.json", &model.to_string())?;
    start.command.env("LITELLM_PROXY_API_KEY", setup.key);
    start
        .args
        .splice(0..0, ["--model-metadata-file".into(), file.into()]);
    let address = format!("LITELLM_PROXY_API_BASE={}", setup.base());
    start.options([
        "--model",
        &name,
        "--weak-model",
        &name,
        // Read after the files of the project, so those cannot change it.
        "--set-env",
        &address,
    ]);
    Ok(())
}

/// Any other program: most of them look at these names.
pub fn other(setup: &Setup, start: &mut Start) -> Result<()> {
    let base = setup.base();
    start.command.env_remove("ANTHROPIC_API_KEY").envs([
        ("OPENAI_BASE_URL", base.as_str()),
        ("OPENAI_API_BASE", &base),
        ("OPENAI_API_KEY", setup.key),
        ("OPENAI_MODEL", &setup.model.id),
        ("ANTHROPIC_BASE_URL", setup.address),
        ("ANTHROPIC_AUTH_TOKEN", setup.key),
        ("ANTHROPIC_MODEL", &setup.model.id),
        (KEY, setup.key),
    ]);
    Ok(())
}
