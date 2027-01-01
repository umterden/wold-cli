//! `wold`: one command that connects coding agents to Wold.
//!
//! An agent is started with its address and key in the environment. `keep`
//! also writes Wold into the settings of some, so that they find it without
//! us, and takes it out again. The key stays with us in both cases.

mod agent;
mod api;
mod app;
mod ask;
mod bridge;
mod config;
mod home;
mod keep;
mod provider;
mod receipt;
mod saving;
mod search;
mod status;
mod tools;
mod update;

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};

use agent::{AGENTS, Agent};
use api::{Api, Model};
use config::Config;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next().map(|a| a.to_string_lossy().into_owned());
    let result = match command.as_deref() {
        None => welcome(),
        Some("kur" | "setup") => setup(),
        Some("sor" | "ask") => ask::run(args.collect()),
        Some("durum" | "status") => status::run(),
        Some("arama" | "search") => {
            search::change(args.next().map(|a| a.to_string_lossy().into_owned()))
        }
        Some("tasarruf") => saving::change(
            args.next()
                .map(|a| a.to_string_lossy().into_owned())
                .as_deref(),
        ),
        Some("kalici" | "kalıcı") => {
            let mut word = || args.next().map(|a| a.to_string_lossy().into_owned());
            let (agent, how) = (word(), word());
            keep::change(agent.as_deref(), how.as_deref())
        }
        Some("masaustu" | "masaüstü" | "desktop") => app::open(),
        Some(keep::COMMAND) => keep::give_key(),
        Some(bridge::COMMAND) => bridge::run(),
        Some("guncelle" | "güncelle" | "update") => update::run(),
        Some("model") => model(args.next().map(|a| a.to_string_lossy().into_owned())),
        Some("fis" | "fiş" | "receipt") => last_receipt(),
        Some("cikis" | "çıkış" | "logout") => leave(),
        Some("--version" | "-V" | "surum" | "sürüm") => {
            println!("wold {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        Some("--help" | "-h" | "help" | "yardim" | "yardım") => {
            home::help();
            Ok(ExitCode::SUCCESS)
        }
        Some(name) if let Some(agent) = Agent::find(name) => agent::run(agent, args.collect()),
        Some("calistir" | "çalıştır" | "run") => agent::run_other(args.collect()),
        Some(other) => {
            eprintln!("{other} diye bir komut yok. Bütün komutlar: wold yardim");
            return ExitCode::from(2);
        }
    };
    result.unwrap_or_else(|error| {
        eprintln!("{error:#}");
        ExitCode::FAILURE
    })
}

fn welcome() -> Result<ExitCode> {
    match Config::load()? {
        None => setup(),
        Some(config) => {
            home::show(&config.model);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn setup() -> Result<ExitCode> {
    println!("Console'daki Anahtarlar sayfasından bir anahtar oluştur, buraya yapıştır.");
    println!("https://console.wold.cloud/anahtarlar\n");
    let key = secret("Anahtarın (yazarken görünmez): ")?;
    let key = key.trim().to_owned();
    if !key.starts_with("wold_") {
        bail!("Bu bir Wold anahtarı değil. Anahtarlar wold_ ile başlar.");
    }
    let api = Api::new(&key)?;
    api.latest()?;
    let mut models = api.models()?;
    let model = choose(&mut models)?.id.clone();
    let before = Config::load().ok().flatten();
    let (search, saving, asked) =
        before.map_or_else(Default::default, |c| (c.search, c.saving, c.asked));
    let mut config = Config {
        key,
        model,
        search,
        saving,
        asked,
    };
    config.save()?;
    keep::refresh(&config, &models);
    search::ask_once(&mut config)?;
    println!("\nHazır. Model: {}\n", config.model);

    let found: Vec<&Agent> = AGENTS.iter().filter(|a| a.program().is_ok()).collect();
    if found.is_empty() {
        println!("Bu bilgisayarda bildiğim bir kod aracı bulunamadı. Birini kur, sonra şunu yaz:");
        println!("  wold claude");
        println!("  wold opencode");
    } else {
        println!("Projenin klasöründe şunu yaz:");
        for agent in found {
            println!(
                "  wold {:<10} {} Wold ile açılır",
                agent.command, agent.name
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn choose(models: &mut [Model]) -> Result<&Model> {
    // Stable, so the order inside a group stays the one of the panel.
    models.sort_by_key(|m| (m.uncensored, m.free, m.flex, !m.zero_retention));
    let first = models
        .first()
        .context("Şu an açık model yok. Biraz sonra yeniden dene.")?;
    if models.len() == 1 || !std::io::stdin().is_terminal() {
        return Ok(first);
    }
    println!("\nHangi modeli kullanacaksın?");
    let mut kind = "";
    for (index, model) in models.iter().enumerate() {
        if model.kind() != kind {
            kind = model.kind();
            println!("\n {kind}");
        }
        println!("  {}. {}", index + 1, model.id);
    }
    loop {
        print!("Numarası [1]: ");
        std::io::stdout().flush()?;
        let answer = line()?;
        let number = match answer.trim() {
            "" => Some(1),
            text => text.parse::<usize>().ok(),
        };
        if let Some(model) = number.and_then(|n| models.get(n.checked_sub(1)?)) {
            return Ok(model);
        }
        println!("1 ile {} arasında bir sayı yaz.", models.len());
    }
}

/// A key, not shown while it is typed. The question is printed here because
/// `rpassword` breaks Turkish letters on the Windows console.
fn secret(question: &str) -> Result<String> {
    if !std::io::stdin().is_terminal() {
        return line();
    }
    eprint!("{question}");
    std::io::stderr().flush()?;
    Ok(rpassword::read_password()?)
}

/// One line from the keyboard.
fn line() -> Result<String> {
    let mut text = String::new();
    if std::io::stdin().read_line(&mut text)? == 0 {
        bail!("Bir şey yazılmadı.");
    }
    Ok(text)
}

fn model(wanted: Option<String>) -> Result<ExitCode> {
    let mut config = Config::needed()?;
    let mut models = Api::new(&config.key)?.models()?;
    config.model = match wanted {
        Some(id) => match models.iter().find(|m| m.is(&id)) {
            Some(model) => model.id.clone(),
            None => {
                let names: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
                bail!(
                    "{id} diye açık bir model yok. Açık modeller: {}",
                    names.join(", ")
                );
            }
        },
        None => {
            println!("Şu anki model: {}", config.model);
            if !std::io::stdin().is_terminal() {
                return Ok(ExitCode::SUCCESS);
            }
            choose(&mut models)?.id.clone()
        }
    };
    config.save()?;
    keep::refresh(&config, &models);
    println!("Model: {}", config.model);
    Ok(ExitCode::SUCCESS)
}

fn last_receipt() -> Result<ExitCode> {
    let config = Config::needed()?;
    match Api::new(&config.key)?.latest()?.receipt {
        Some(receipt) => println!("{}", receipt::render("Son işin fişi", &receipt)),
        None => println!("Bu anahtarla son 30 günde istek gönderilmemiş."),
    }
    Ok(ExitCode::SUCCESS)
}

fn leave() -> Result<ExitCode> {
    keep::forget()?;
    if Config::remove()? {
        println!("Anahtar bu bilgisayardan silindi. Tamamen durdurmak için Console'dan iptal et.");
    } else {
        println!("Bu bilgisayarda kayıtlı anahtar yok.");
    }
    Ok(ExitCode::SUCCESS)
}
