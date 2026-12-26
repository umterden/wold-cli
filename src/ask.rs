//! One question from the terminal: `wold sor "..."`.

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};

use crate::api::{Api, Piece};
use crate::config::Config;
use crate::receipt;

/// A long log fits, a video sent by mistake does not.
const LONGEST_INPUT: u64 = 1024 * 1024;

pub fn run(args: Vec<OsString>) -> Result<ExitCode> {
    let config = Config::needed()?;
    let words: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    let question = question(words.join(" ").trim(), piped()?.trim())?;
    let api = Api::new(&config.key)?;
    let start = api.latest()?.now;

    let watched = std::io::stderr().is_terminal();
    let mut out = std::io::stdout().lock();
    let mut waiting = false;
    let mut written = Ok(());
    let mut last = '\n';
    let answered = api.ask(&config.model, &question, |piece| match piece {
        Piece::Thinking if watched && !waiting && last == '\n' => {
            waiting = true;
            eprint!("Düşünüyor...");
        }
        Piece::Thinking => {}
        Piece::Text(text) => {
            if std::mem::take(&mut waiting) {
                eprint!("\r            \r");
            }
            let text = harmless(text);
            last = text.chars().next_back().unwrap_or(last);
            if written.is_ok() {
                written = out.write_all(text.as_bytes()).and_then(|()| out.flush());
            }
        }
    });
    if waiting {
        eprint!("\r            \r");
    }
    if last != '\n' {
        let _ = writeln!(out);
    }
    if watched && let Ok(Some(used)) = api.since(start) {
        eprintln!("\n{} · {}", config.model, receipt::usd(used.charge_micro));
    }
    answered?;
    // Whoever reads the answer may have had enough, as in `wold sor | head`.
    Ok(if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Text another program sends along: `git diff | wold sor "ne değişti"`.
fn piped() -> Result<String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Ok(String::new());
    }
    let mut bytes = Vec::new();
    stdin
        .lock()
        .take(LONGEST_INPUT + 1)
        .read_to_end(&mut bytes)
        .context("Gönderilen metin okunamadı")?;
    if bytes.len() as u64 > LONGEST_INPUT {
        bail!("Gönderdiğin metin 1 MB'tan büyük. Yalnız gereken kısmını gönder.");
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn question(words: &str, piped: &str) -> Result<String> {
    Ok(match (words, piped) {
        ("", "") => {
            bail!("Sorunu yanına yaz: wold sor \"tar dosyası nasıl açılır\"");
        }
        (words, "") => words.to_owned(),
        ("", piped) => piped.to_owned(),
        (words, piped) => format!("{words}\n\n---\n{piped}"),
    })
}

/// An answer must not be able to steer the terminal.
fn harmless(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_comes_before_the_text() {
        assert!(question("", "").is_err());
        assert_eq!(question("ne bu", "").unwrap(), "ne bu");
        assert_eq!(question("ne bu", "hata").unwrap(), "ne bu\n\n---\nhata");
    }

    #[test]
    fn an_answer_cannot_steer_the_terminal() {
        assert_eq!(harmless("a\x1b]0;x\x07\r\nç\tb\u{9b}2J"), "a]0;x\nç\tb2J");
    }
}
