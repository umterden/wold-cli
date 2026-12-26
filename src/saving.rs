//! The saving mode of `wold claude`. Claude Code describes all of its tools
//! again with every request, and most of the bill is that text. With only the
//! tools for reading, writing and running code, the same jobs cost about 40%
//! less when we tried it.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::process::ExitCode;

use anyhow::{Result, bail};

use crate::config::Config;

/// Names that a version of Claude Code does not know are ignored by it.
const TOOLS: &str = "Bash,PowerShell,Read,Edit,Write,Grep,Glob,Skill,WebFetch,TaskStop,\
AskUserQuestion,EnterPlanMode,ExitPlanMode";

fn is_on(config: &Config) -> bool {
    config.saving != Some(false)
}

pub fn label(config: &Config) -> &'static str {
    if is_on(config) { "açık" } else { "kapalı" }
}

/// Whoever names the tools themselves gets those.
pub fn option(config: &Config, args: &[OsString]) -> Option<OsString> {
    let chosen = args
        .iter()
        .any(|a| a == "--tools" || a.to_string_lossy().starts_with("--tools="));
    // In one piece, or it would take the next word for a tool too.
    (is_on(config) && !chosen).then(|| format!("--tools={TOOLS}").into())
}

/// Said once, so that nobody looks for a tool that is gone.
pub fn tell_once(config: &mut Config) -> Result<()> {
    if config.saving.is_some() || !std::io::stderr().is_terminal() {
        return Ok(());
    }
    eprintln!(
        "Tasarruf modu açık: yardımcı ajanlar gibi az kullanılan araçlar kapalı. Geri açmak için: wold tasarruf kapat\n"
    );
    config.saving = Some(true);
    config.save()
}

pub fn change(wanted: Option<&str>) -> Result<ExitCode> {
    let mut config = Config::needed()?;
    match wanted {
        None => {}
        Some("ac" | "aç") => config.saving = Some(true),
        Some("kapat") => config.saving = Some(false),
        Some(other) => bail!("{other} diye bir seçenek yok. Şunlar var: ac, kapat"),
    }
    if wanted.is_some() {
        config.save()?;
    }
    println!("Tasarruf modu: {}", label(&config));
    if is_on(&config) {
        println!("wold claude yalnız kod yazmak için gereken araçlarla açılır, istekler ucuzlar.");
        println!("Yardımcı ajanlar ve zamanlayıcı da gerekiyorsa: wold tasarruf kapat");
    } else {
        println!("wold claude bütün araçlarıyla açılır. Yeniden açmak için: wold tasarruf ac");
    }
    Ok(ExitCode::SUCCESS)
}
