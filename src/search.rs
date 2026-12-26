//! Web search for the agents. The search runs from the person's computer, at
//! a company and with a key of their choice: Wold neither sees nor bills it.

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::config::{self, Config, Search};
use crate::provider::Provider;
use crate::{bridge, line, secret};

/// Exa without an account. Only these two tools, its others need one.
const FREE: &str = "https://mcp.exa.ai/mcp?tools=web_search_exa,web_fetch_exa";

const NOTICE: &str = "\
Aramayı seçtiğin firma yapar. Ajanın aradığı kelimeler ona gider, Wold Koruma
bunları gizlemez ve firma saklayabilir. Aramalar Wold hakkından düşmez, kendi
anahtarınla yaptıkların o firmadaki hesabından düşer.";

/// Asked once, when an agent is opened by hand or at the first setup.
pub fn ask_once(config: &mut Config) -> Result<()> {
    let watched = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    if config.search.is_some() || !watched {
        return Ok(());
    }
    eprintln!("\nAjanın internette arama yapabilsin mi?\n");
    config.search = Some(choose()?);
    config.save()?;
    eprintln!("\nSonra değiştirmek için: wold arama\n");
    Ok(())
}

pub fn change(wanted: Option<String>) -> Result<ExitCode> {
    let mut config = Config::needed()?;
    let chosen = match wanted.as_deref() {
        None => {
            println!("Web araması: {}", label(config.search.as_ref()));
            if !std::io::stdin().is_terminal() {
                return Ok(ExitCode::SUCCESS);
            }
            eprintln!();
            choose()?
        }
        Some("ucretsiz" | "ücretsiz") => Search::Free,
        Some("kapat") => Search::Off,
        Some(name) => own(Provider::named(name).with_context(|| {
            let names = Provider::ALL.map(|p| p.name().to_lowercase()).join(", ");
            format!("{name} diye bir seçenek yok. Şunlar var: ucretsiz, {names}, kapat")
        })?)?,
    };
    config.search = Some(chosen);
    config.save()?;
    println!("Web araması: {}", label(config.search.as_ref()));
    Ok(ExitCode::SUCCESS)
}

pub fn label(search: Option<&Search>) -> String {
    match search {
        None => "seçilmedi".into(),
        Some(Search::Off) => "kapalı".into(),
        Some(Search::Free) => "ücretsiz (Exa)".into(),
        Some(Search::Own { provider, .. }) => format!("{}, kendi anahtarın", provider.name()),
    }
}

/// On stderr like every question here, the agent's output comes later.
fn choose() -> Result<Search> {
    eprintln!("{NOTICE}\n");
    eprintln!("  1. Ücretsiz arama (Exa, hesap gerekmez, sınırı vardır)");
    for (provider, number) in Provider::ALL.iter().zip(2..) {
        eprintln!("  {number}. {}, kendi anahtarımla", provider.name());
    }
    let last = Provider::ALL.len() + 2;
    eprintln!("  {last}. Arama istemiyorum");
    // No answer is ready for just pressing Enter: words leave the computer.
    loop {
        eprint!("Seçimin: ");
        std::io::stderr().flush()?;
        match line()?.trim().parse::<usize>() {
            Ok(1) => return Ok(Search::Free),
            Ok(number) if number == last => return Ok(Search::Off),
            Ok(number) if (2..last).contains(&number) => match own(Provider::ALL[number - 2]) {
                Ok(search) => return Ok(search),
                Err(error) => eprintln!("{error:#}"),
            },
            _ => eprintln!("1 ile {last} arasında bir sayı yaz."),
        }
    }
}

fn own(provider: Provider) -> Result<Search> {
    let name = provider.name();
    eprintln!("{name} anahtarını buradan al: {}", provider.keys());
    let key = secret(&format!("{name} anahtarın (yazarken görünmez): "))?;
    let key = key.trim().to_owned();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        bail!("Bu bir {name} anahtarına benzemiyor.");
    }
    if key.starts_with("wold_") {
        bail!("Bu Wold anahtarın. Buraya {name} sitesinden aldığın anahtar gerekiyor.");
    }
    eprintln!("Anahtar bir aramayla deneniyor...");
    provider.search(&key, "Wold")?;
    eprintln!("Çalıştı. Anahtarın yalnız bu bilgisayarda durur, Wold'a gönderilmez.");
    Ok(Search::Own { provider, key })
}

/// What Claude Code calls the search. Reading a page still asks every time,
/// because an address can carry something out.
pub fn allowed(search: Option<&Search>) -> Vec<String> {
    match search {
        None | Some(Search::Off) => vec![],
        Some(Search::Free) => vec!["mcp__web__web_search_exa".into()],
        Some(Search::Own { .. }) => vec![format!("mcp__web__{}", bridge::TOOL)],
    }
}

/// For `claude --mcp-config`. Nothing when the search is off.
pub fn for_claude(search: Option<&Search>) -> Result<Option<Value>> {
    let server = match search {
        None | Some(Search::Off) => return Ok(None),
        Some(Search::Free) => json!({ "type": "http", "url": FREE }),
        Some(Search::Own { .. }) => json!({
            "type": "stdio",
            "command": std::env::current_exe()?,
            "args": [bridge::COMMAND],
            "env": { "WOLD_HOME": config::directory()? },
        }),
    };
    Ok(Some(json!({ "mcpServers": { "web": server } })))
}

/// Version 2 of OpenCode brings its own search, which knows Exa.
pub fn for_opencode(modern: bool, search: Option<&Search>, settings: &mut Value) -> Result<()> {
    match search {
        None => {}
        Some(Search::Free) if modern => settings["websearch"] = json!({ "provider": "exa" }),
        Some(Search::Free) => {
            settings["mcp"] = json!({ "web": { "type": "remote", "url": FREE } });
        }
        Some(chosen) => {
            if modern {
                settings["websearch"] = false.into();
            }
            if matches!(chosen, Search::Own { .. }) {
                settings["mcp"] = json!({ "web": {
                    "type": "local",
                    "command": [std::env::current_exe()?, bridge::COMMAND],
                    "environment": { "WOLD_HOME": config::directory()? },
                } });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_stays_out_of_the_settings() {
        let own = Search::Own {
            provider: Provider::Tavily,
            key: "gizli".into(),
        };
        let claude = for_claude(Some(&own)).unwrap().unwrap();
        assert_eq!(claude["mcpServers"]["web"]["args"][0], bridge::COMMAND);
        assert!(!claude.to_string().contains("gizli"), "{claude}");
        for modern in [true, false] {
            let mut settings = json!({});
            for_opencode(modern, Some(&own), &mut settings).unwrap();
            assert_eq!(settings["mcp"]["web"]["command"][1], bridge::COMMAND);
            assert!(!settings.to_string().contains("gizli"), "{settings}");
        }
        for none in [None, Some(&Search::Off)] {
            assert!(for_claude(none).unwrap().is_none() && allowed(none).is_empty());
        }
    }

    #[test]
    fn a_no_also_counts_for_the_search_opencode_brings_along() {
        let mut settings = json!({});
        for_opencode(true, None, &mut settings).unwrap();
        assert_eq!(settings, json!({}));
        for_opencode(true, Some(&Search::Off), &mut settings).unwrap();
        assert_eq!(settings, json!({ "websearch": false }));
    }
}
