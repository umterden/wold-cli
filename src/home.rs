//! What `wold` and `wold yardim` show.
//!
//! Colours go through `anstream`: it leaves them out in files, pipes and with
//! `NO_COLOR`, and switches them on in old Windows consoles.

use std::fmt::Write;

use crate::agent::{AGENTS, Agent};

const CORAL: &str = "\x1b[1;38;5;203m";
const BOLD: &str = "\x1b[1m";
const SOFT: &str = "\x1b[2m";
const PLAIN: &str = "\x1b[0m";

/// The ones worth showing to somebody who has none of them yet.
const FIRST: usize = 3;

type Row<'a> = (&'a str, &'a str);

const OFTEN: [Row; 4] = [
    ("sor \"...\"", "Terminalden soru sor"),
    ("durum", "Ne kadar hakkın kaldı"),
    ("fis", "Son işin ne tuttu"),
    ("model", "Modeli değiştir"),
];

const LOOK: [Row; 3] = [
    ("sor <soru>", "Terminalden soru sor"),
    ("durum", "Bu ayki kullanımın ve kalan hakkın"),
    ("fis", "Son işin fişi"),
];

const CHANGE: [Row; 7] = [
    ("kur", "Anahtarını gir, modelini seç"),
    ("model [ad]", "Modeli gör veya değiştir"),
    ("kalici [araç]", "Wold araçta hep dursun: ac veya kapat"),
    ("arama", "Web araması: firmanı ve anahtarını seç"),
    (
        "tasarruf",
        "Claude Code'u daha ucuza çalıştır: ac veya kapat",
    ),
    ("guncelle", "Son sürümü al"),
    ("cikis", "Anahtarı bu bilgisayardan sil"),
];

/// Short: the tools on this computer and what is used every day.
pub fn show(model: &str) {
    let here: Vec<&Agent> = AGENTS.iter().filter(|a| a.program().is_ok()).collect();
    anstream::println!("{}", home(model, &here));
}

pub fn help() {
    anstream::println!("{}", everything());
}

fn home(model: &str, here: &[&Agent]) -> String {
    let mut text = logo(model);
    let shown: Vec<&Agent> = if here.is_empty() {
        AGENTS.iter().take(FIRST).collect()
    } else {
        here.iter().copied().take(FIRST).collect()
    };
    let rows: Vec<Row> = shown.iter().map(|a| (a.command, a.name)).collect();
    group(&mut text, "Kod aracını aç", &rows);
    let rest: Vec<&str> = here.iter().skip(FIRST).map(|a| a.command).collect();
    if !rest.is_empty() {
        let _ = writeln!(text, "    {SOFT}Sende kurulu: {}{PLAIN}", rest.join(", "));
    }
    group(&mut text, "Sık kullanılan", &OFTEN);
    let _ = write!(text, "\n  Bütün komutlar: {CORAL}wold yardim{PLAIN}\n");
    text
}

fn everything() -> String {
    let mut text = logo("Kod aracını Wold'a bağlar");
    let mut tools: Vec<Row> = AGENTS
        .iter()
        .take(FIRST)
        .map(|a| (a.command, a.name))
        .collect();
    let more: Vec<&str> = AGENTS.iter().skip(FIRST).map(|a| a.command).collect();
    let (first, second) = more.split_at(more.len() / 2);
    let (first, second) = (format!("{},", first.join(", ")), second.join(", "));
    tools.push(("<araç>", &first));
    tools.push(("", &second));
    tools.push((
        "masaustu",
        "OpenCode'un masaüstü uygulaması, Wold içinde hazır",
    ));
    tools.push(("calistir <...>", "Başka bir programı Wold ile aç"));
    group(&mut text, "Kod aracını aç", &tools);
    group(&mut text, "Sor ve bak", &LOOK);
    group(&mut text, "Ayarla", &CHANGE);
    let _ = write!(
        text,
        "\n  {SOFT}Aracın adından sonra yazdıkların araca olduğu gibi gider.\n  \
         Yalnız opencode yazınca da Wold listede olur. Geri almak: wold kalici.{PLAIN}\n"
    );
    text
}

/// The three bars. Half blocks only, every console font has those.
fn logo(line: &str) -> String {
    format!(
        "\n  {BOLD}█{PLAIN} {CORAL}▄{PLAIN} {BOLD}█   Wold{PLAIN}\n  \
         {BOLD}█{PLAIN} {CORAL}█{PLAIN} {BOLD}█{PLAIN}   {line}\n"
    )
}

fn group(text: &mut String, title: &str, rows: &[Row]) {
    let _ = writeln!(text, "\n  {CORAL}{title}{PLAIN}");
    for (command, about) in rows {
        // A row without a command carries on with the one above.
        let command = match *command {
            "" => String::new(),
            command => format!("wold {command}"),
        };
        let _ = writeln!(text, "    {BOLD}{command:<21}{PLAIN}{about}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare(text: &str) -> String {
        anstream::adapter::strip_str(text).to_string()
    }

    #[test]
    fn home_shows_what_is_on_this_computer() {
        let here: Vec<&Agent> = AGENTS.iter().skip(1).take(5).collect();
        let text = bare(&home("glm-5.3", &here));
        assert!(text.contains("glm-5.3"), "{text}");
        assert!(!text.contains("wold claude"), "{text}");
        assert!(
            text.contains(&format!("wold {}", here[0].command)),
            "{text}"
        );
        assert!(
            text.contains(&format!("{}, {}", here[3].command, here[4].command)),
            "{text}"
        );
        let nothing = bare(&home("glm-5.3", &[]));
        assert!(nothing.contains("wold claude"), "{nothing}");
        assert!(!nothing.contains("Sende kurulu"), "{nothing}");
    }

    #[test]
    fn help_names_every_tool_and_fits_a_small_window() {
        let text = bare(&everything());
        for agent in &AGENTS {
            assert!(text.contains(agent.command), "{}", agent.command);
        }
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "{line}");
        }
    }
}
