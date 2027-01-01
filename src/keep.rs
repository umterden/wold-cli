//! Keeps Wold in the settings of an agent, so that a plain `opencode` finds it
//! too. What was there before is written down, and `wold kalici <araç> kapat`
//! puts it back. Whatever somebody has changed since then stays theirs.
//!
//! The key itself never goes into those settings. They say where it is.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table};

use crate::agent::{self, AGENTS, Agent, CLAUDE, CODEX, OPENCODE, Setup};
use crate::config::{self, Config};

/// Prints the key. Claude Code and Codex ask for it whenever they need it.
pub const COMMAND: &str = "anahtar-ver";

const KNOWN: [&str; 3] = [OPENCODE, CLAUDE, CODEX];

/// The names that lead to one setting.
type Way = Vec<String>;

fn way(names: &[&str]) -> Way {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// One setting we have written.
#[derive(Serialize, Deserialize)]
struct Mark {
    way: Way,
    ours: Value,
    before: Option<Value>,
}

/// What we did to one file.
#[derive(Serialize, Deserialize)]
struct Record {
    file: PathBuf,
    /// There was no such file.
    created: bool,
    marks: Vec<Mark>,
}

type Records = BTreeMap<String, Record>;

fn records() -> Result<Records> {
    let path = config::directory()?.join("kalici.json");
    match std::fs::read(&path) {
        Ok(text) => serde_json::from_slice(&text)
            .ok()
            .with_context(|| format!("{} bozuk", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Records::new()),
        Err(error) => Err(error).with_context(|| format!("{} okunamadı", path.display())),
    }
}

fn save(records: &Records) -> Result<()> {
    config::private("kalici.json", &serde_json::to_vec_pretty(records)?)?;
    Ok(())
}

// The two kinds of files -------------------------------------------------------

enum Document {
    Json(Map<String, Value>),
    Toml(Box<DocumentMut>),
}

impl Document {
    fn read(path: &Path) -> Result<(Self, bool)> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(error).with_context(|| format!("{} okunamadı", path.display()));
            }
        };
        let is_new = text.is_none();
        let text = text.unwrap_or_default();
        let text = text.trim_start_matches('\u{feff}');
        // A parser quotes what it stumbles on, which may be somebody's key.
        let broken = || {
            format!(
                "{} dosyasını okuyamadım, içinde yorum satırı olabilir. Dosyaya dokunmadım",
                path.display()
            )
        };
        let document = if path.extension().is_some_and(|e| e == "toml") {
            Self::Toml(Box::new(text.parse().ok().with_context(broken)?))
        } else if text.trim().is_empty() {
            Self::Json(Map::new())
        } else {
            Self::Json(serde_json::from_str(text).ok().with_context(broken)?)
        };
        Ok((document, is_new))
    }

    fn text(&self) -> Result<String> {
        Ok(match self {
            Self::Json(object) => serde_json::to_string_pretty(object)? + "\n",
            Self::Toml(document) => document.to_string(),
        })
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Json(object) => object.is_empty(),
            Self::Toml(document) => document.is_empty(),
        }
    }

    fn get(&self, way: &[String]) -> Option<Value> {
        match self {
            Self::Json(object) => {
                let (first, rest) = way.split_first()?;
                let start = object.get(first)?;
                rest.iter().try_fold(start, |v, name| v.get(name)).cloned()
            }
            Self::Toml(document) => {
                let mut item = document.as_item();
                for name in way {
                    item = item.get(name)?;
                }
                plain(item)
            }
        }
    }

    /// Refuses to replace something that is no group of settings.
    fn set(&mut self, way: &[String], value: &Value) -> Result<()> {
        let (last, groups) = way.split_last().context("bir ad gerekir")?;
        let odd = |name: &str| format!("{name} ayarı beklediğim gibi değil. Dosyaya dokunmadım");
        match self {
            Self::Json(object) => {
                let mut place = object;
                for name in groups {
                    let next = place.entry(name.as_str()).or_insert_with(|| json!({}));
                    place = next.as_object_mut().with_context(|| odd(name))?;
                }
                place.insert(last.clone(), value.clone());
            }
            Self::Toml(document) => {
                let mut place: &mut dyn toml_edit::TableLike = document.as_table_mut();
                for name in groups {
                    let mut group = Table::new();
                    group.set_implicit(true);
                    let next = place.entry(name).or_insert(Item::Table(group));
                    place = next.as_table_like_mut().with_context(|| odd(name))?;
                }
                let mut fresh = item(value)?;
                match place.get_mut(last) {
                    // In its place, so that the comments around it stay.
                    Some(old) => {
                        if let (Some(old), Some(new)) = (old.as_value(), fresh.as_value_mut()) {
                            *new.decor_mut() = old.decor().clone();
                        }
                        *old = fresh;
                    }
                    None => {
                        place.insert(last, fresh);
                    }
                }
            }
        }
        Ok(())
    }

    /// Also takes away the groups that are empty then.
    fn remove(&mut self, way: &[String]) {
        for length in (1..=way.len()).rev() {
            let here = &way[..length];
            if length < way.len() && self.get(here).is_some_and(|v| v != json!({})) {
                return;
            }
            let (last, groups) = here.split_last().expect("at least one name");
            match self {
                Self::Json(object) => {
                    let mut place = Some(&mut *object);
                    for name in groups {
                        place = place.and_then(|p| p.get_mut(name)?.as_object_mut());
                    }
                    // The order of the others stays.
                    place.and_then(|p| p.shift_remove(last));
                }
                Self::Toml(document) => {
                    let mut place: Option<&mut dyn toml_edit::TableLike> =
                        Some(document.as_table_mut());
                    for name in groups {
                        place = place.and_then(|p| p.get_mut(name)?.as_table_like_mut());
                    }
                    place.and_then(|p| p.remove(last));
                }
            }
        }
    }
}

/// A TOML setting as JSON, as far as we need to compare it and put it back.
fn plain(item: &Item) -> Option<Value> {
    if let Some(table) = item.as_table_like() {
        let inner = table
            .iter()
            .filter_map(|(name, item)| Some((name.to_owned(), plain(item)?)));
        return Some(Value::Object(inner.collect()));
    }
    if let Some(list) = item.as_array() {
        let inner = list.iter().map(|v| plain(&Item::Value(v.clone())));
        return inner.collect();
    }
    let text = item.as_str().map(Value::from);
    text.or_else(|| item.as_integer().map(Value::from))
        .or_else(|| item.as_bool().map(Value::from))
        .or_else(|| item.as_float().map(Value::from))
}

fn item(value: &Value) -> Result<Item> {
    Ok(match value {
        Value::String(text) => toml_edit::value(text.as_str()),
        Value::Bool(yes) => toml_edit::value(*yes),
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(whole), _) => toml_edit::value(whole),
            (None, Some(part)) => toml_edit::value(part),
            _ => bail!("{number} yazılamıyor"),
        },
        Value::Array(list) => {
            let mut array = toml_edit::Array::new();
            for value in list {
                array.push(item(value)?.into_value().ok().context("liste yazılamadı")?);
            }
            toml_edit::value(array)
        }
        Value::Object(object) => {
            let mut table = Table::new();
            for (name, value) in object {
                table.insert(name, item(value)?);
            }
            Item::Table(table)
        }
        Value::Null => bail!("boş bir ayar yazılamaz"),
    })
}

// Putting Wold in and taking it out --------------------------------------------

/// Puts back what was there, where nobody has changed it since.
fn undo(document: &mut Document, record: &Record) -> Result<()> {
    for mark in record.marks.iter().rev() {
        if document.get(&mark.way).as_ref() != Some(&mark.ours) {
            continue;
        }
        match &mark.before {
            Some(before) => document.set(&mark.way, before)?,
            None => document.remove(&mark.way),
        }
    }
    Ok(())
}

fn write(path: &Path, text: &str) -> Result<()> {
    // Some people keep their settings elsewhere and have a link here.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let failed = || format!("{} yazılamadı", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).with_context(failed)?;
    }
    let fresh = path.with_extension(format!("wold-{}.tmp", std::process::id()));
    let written = std::fs::write(&fresh, text).and_then(|()| {
        if let Ok(before) = std::fs::metadata(&path) {
            std::fs::set_permissions(&fresh, before.permissions())?;
        }
        std::fs::rename(&fresh, &path)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    written.with_context(failed)
}

/// Also brings an older entry of ours up to date. Whether anything changed.
fn attach(agent: &Agent, setup: &Setup) -> Result<bool> {
    let (file, wanted) = match agent.command {
        OPENCODE => opencode(setup)?,
        CLAUDE => claude(setup)?,
        CODEX => codex(setup)?,
        _ => bail!("{} için kalıcı ayar henüz yok.", agent.name),
    };
    let mut all = records()?;
    let (mut document, is_new) = Document::read(&file)?;
    let before = document.text()?;
    let mut created = is_new;
    match all.get(agent.command) {
        Some(old) if old.file == file => {
            undo(&mut document, old)?;
            created |= old.created;
        }
        Some(_) => {
            detach(agent)?;
            all.remove(agent.command);
        }
        None => {}
    }
    let mut marks = Vec::new();
    for (way, ours, only_if_free) in wanted {
        let before = document.get(&way);
        if only_if_free && before.is_some() {
            continue;
        }
        document.set(&way, &ours)?;
        marks.push(Mark { way, ours, before });
    }
    let text = document.text()?;
    // First the record: without it nobody could ever undo the rest.
    let record = Record {
        file,
        created,
        marks,
    };
    let file = record.file.clone();
    all.insert(agent.command.to_owned(), record);
    save(&all)?;
    if is_new || text != before {
        write(&file, &text)?;
        return Ok(true);
    }
    Ok(false)
}

/// Whether there was something to undo.
fn detach(agent: &Agent) -> Result<bool> {
    let mut all = records()?;
    let Some(record) = all.get(agent.command) else {
        return Ok(false);
    };
    let (mut document, is_gone) = Document::read(&record.file)?;
    if !is_gone {
        undo(&mut document, record)?;
        if record.created && document.is_empty() {
            std::fs::remove_file(&record.file)
                .with_context(|| format!("{} silinemedi", record.file.display()))?;
        } else {
            write(&record.file, &document.text()?)?;
        }
    }
    all.remove(agent.command);
    save(&all)?;
    Ok(true)
}

// What each agent needs --------------------------------------------------------

/// A setting, its value, and whether somebody's own one goes first.
type Wanted = Vec<(Way, Value, bool)>;

fn home(variable: &str, folder: &str) -> Result<PathBuf> {
    match std::env::var_os(variable).filter(|v| !v.is_empty()) {
        Some(own) => Ok(own.into()),
        None => Ok(std::env::home_dir()
            .context("Kullanıcı klasörün bulunamadı.")?
            .join(folder)),
    }
}

fn wold() -> Result<String> {
    Ok(std::env::current_exe()?.to_string_lossy().into_owned())
}

/// Its list of models gets longer, its own choice stays.
fn opencode(setup: &Setup) -> Result<(PathBuf, Wanted)> {
    let folder = home("XDG_CONFIG_HOME", ".config")?.join("opencode");
    // It reads both, and this one last.
    let second = folder.join("opencode.jsonc");
    let file = if second.exists() {
        second
    } else {
        folder.join("opencode.json")
    };
    let key = config::private("key", setup.key.as_bytes())?;
    let key = format!("{{file:{}}}", key.to_string_lossy().replace('\\', "/"));
    let modern = agent::is_modern(setup.program);
    let mut settings = agent::opencode(modern, setup.address, setup.model, setup.models);
    let (group, options) = if modern {
        ("providers", "settings")
    } else {
        ("provider", "options")
    };
    let mut entry = settings[group]["wold"].take();
    entry[options]["apiKey"] = key.into();
    if let Some(entry) = entry.as_object_mut() {
        entry.remove("env");
    }
    let wanted = vec![
        (way(&[group, "wold"]), entry, false),
        (way(&["model"]), settings["model"].take(), true),
    ];
    Ok((file, wanted))
}

fn claude(setup: &Setup) -> Result<(PathBuf, Wanted)> {
    let file = home("CLAUDE_CONFIG_DIR", ".claude")?.join("settings.json");
    let helper = format!("\"{}\" {COMMAND}", wold()?.replace('\\', "/"));
    let mut wanted = vec![(way(&["apiKeyHelper"]), helper.into(), false)];
    let variables = agent::claude(setup.address, setup.key, setup.model, setup.models);
    for (name, value) in variables {
        if name != agent::CLAUDE_KEY {
            wanted.push((way(&["env", name]), value.into(), false));
        }
    }
    Ok((file, wanted))
}

fn codex(setup: &Setup) -> Result<(PathBuf, Wanted)> {
    let file = home("CODEX_HOME", ".codex")?.join("config.toml");
    let provider = json!({
        "name": "Wold",
        "base_url": format!("{}/v1", setup.address),
        "wire_api": "responses",
        "auth": { "command": wold()?, "args": [COMMAND] },
    });
    let wanted = vec![
        (way(&["model"]), setup.model.id.clone().into(), false),
        (way(&["model_provider"]), "wold".into(), false),
        (
            way(&["model_context_window"]),
            setup.model.context_tokens.into(),
            false,
        ),
        // Its own search runs at OpenAI.
        (way(&["web_search"]), "disabled".into(), false),
        (way(&["model_providers", "wold"]), provider, false),
    ];
    Ok((file, wanted))
}

// What the person sees ---------------------------------------------------------

/// A plain start of these would otherwise use the person's own account.
fn replaces_an_account(agent: &Agent) -> bool {
    agent.command != OPENCODE
}

fn told(agent: &Agent) {
    let name = agent.command;
    if replaces_an_account(agent) {
        eprintln!("Tamam, artık yalnız {name} yazınca da Wold ile açılır.");
    } else {
        eprintln!("Wold kalıcı oldu: yalnız {name} yazınca da Wold modelleri listede.");
    }
    eprintln!("Geri almak için: wold kalici {name} kapat\n");
}

/// When an agent is opened. Trouble here must not keep it closed.
pub fn on_start(agent: &Agent, config: &mut Config, models: &[crate::api::Model], ask: bool) {
    if !KNOWN.contains(&agent.command) {
        return;
    }
    if let Err(error) = offer(agent, config, models, ask) {
        eprintln!(
            "Wold kalıcı olarak eklenemedi: {error:#}\nBu oturum yine de Wold ile açılıyor.\n"
        );
    }
}

fn offer(
    agent: &Agent,
    config: &mut Config,
    models: &[crate::api::Model],
    ask: bool,
) -> Result<()> {
    let known = records()?.contains_key(agent.command);
    if !known {
        if config.asked.iter().any(|name| name == agent.command) {
            return Ok(());
        }
        if replaces_an_account(agent) {
            if !ask || !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
                return Ok(());
            }
            eprint!(
                "Yalnız {} yazınca da hep Wold ile açılsın mı?\n\
                 Kendi {} hesabını kullanıyorsan hayır de, yoksa devreden çıkar. [e/H]: ",
                agent.command, agent.name
            );
            std::io::stderr().flush()?;
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer)?;
            eprintln!();
            config.asked.push(agent.command.to_owned());
            config.save()?;
            if !matches!(answer.trim().to_lowercase().as_str(), "e" | "evet") {
                return Ok(());
            }
        }
    }
    attach(agent, &agent::settings_for(agent, config, models)?)?;
    if !known {
        told(agent);
    }
    Ok(())
}

/// After another key or another model was chosen.
pub fn refresh(config: &Config, models: &[crate::api::Model]) {
    let Ok(all) = records() else { return };
    for agent in AGENTS.iter().filter(|a| all.contains_key(a.command)) {
        let done = agent::settings_for(agent, config, models).and_then(|s| attach(agent, &s));
        if let Err(error) = done {
            eprintln!("{} ayarı yenilenemedi: {error:#}", agent.name);
        }
    }
}

/// Before the key goes: an agent that looks for it would not even start.
pub fn forget() -> Result<()> {
    let all = records()?;
    for agent in AGENTS.iter().filter(|a| all.contains_key(a.command)) {
        detach(agent)?;
    }
    config::forget("key")
}

/// `wold kalici [araç] [kapat]`
pub fn change(wanted: Option<&str>, how: Option<&str>) -> Result<ExitCode> {
    let Some(name) = wanted else {
        let all = records()?;
        for agent in AGENTS.iter().filter(|a| KNOWN.contains(&a.command)) {
            let state = if all.contains_key(agent.command) {
                "açık"
            } else {
                "kapalı"
            };
            println!("{:<10} {state}", agent.command);
        }
        println!("\nDeğiştirmek için: wold kalici opencode veya wold kalici opencode kapat");
        return Ok(ExitCode::SUCCESS);
    };
    let agent = Agent::find(name)
        .filter(|a| KNOWN.contains(&a.command))
        .with_context(|| format!("Kalıcı ayar şunlarda var: {}", KNOWN.join(", ")))?;
    let mut config = Config::needed()?;
    let remember = |config: &mut Config| {
        if !config.asked.iter().any(|name| name == agent.command) {
            config.asked.push(agent.command.to_owned());
        }
        config.save()
    };
    match how {
        None | Some("ac" | "aç") => {
            let models = crate::api::Api::new(&config.key)?.models()?;
            remember(&mut config)?;
            attach(agent, &agent::settings_for(agent, &config, &models)?)?;
            told(agent);
        }
        Some("kapat") => {
            detach(agent)?;
            remember(&mut config)?;
            println!("{} ayarı eski haline döndü.", agent.name);
        }
        Some(other) => bail!("{other} diye bir seçenek yok. Şunlar var: ac, kapat"),
    }
    Ok(ExitCode::SUCCESS)
}

/// For Claude Code and Codex.
pub fn give_key() -> Result<ExitCode> {
    println!("{}", Config::needed()?.key);
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{
  "theme": "dark",
  "model": "mine",
  "env": {
    "A": "1"
  }
}
"#;
    const TOML: &str = "# mine\nmodel = \"gpt\" # best\n\n[model_providers.other]\nname = \"O\"\n\n[tui]\nx = [1, 2]\n";

    fn parse(text: &str, kind: &str) -> Document {
        if kind == "toml" {
            Document::Toml(Box::new(text.parse().unwrap()))
        } else {
            Document::Json(serde_json::from_str(text).unwrap())
        }
    }

    fn put(document: &mut Document, wanted: &[(&[&str], Value)]) -> Record {
        let marks = wanted.iter().map(|(names, ours)| {
            let way = way(names);
            let before = document.get(&way);
            document.set(&way, ours).unwrap();
            Mark {
                way,
                ours: ours.clone(),
                before,
            }
        });
        Record {
            marks: marks.collect(),
            file: PathBuf::new(),
            created: false,
        }
    }

    #[test]
    fn everything_is_as_before_afterwards() {
        for (text, kind) in [(JSON, "json"), (TOML, "toml")] {
            let mut document = parse(text, kind);
            let record = put(
                &mut document,
                &[
                    (&["model"], json!("glm")),
                    (&["env", "B"], json!("2")),
                    (
                        &["model_providers", "wold"],
                        json!({ "name": "W", "auth": { "args": ["a"] } }),
                    ),
                ],
            );
            let changed = document.text().unwrap();
            assert!(
                changed.contains("glm") && changed.contains('W'),
                "{changed}"
            );
            // What we wrote can be read again.
            assert_eq!(parse(&changed, kind).text().unwrap(), changed);
            undo(&mut document, &record).unwrap();
            assert_eq!(document.text().unwrap(), text);
        }
    }

    #[test]
    fn what_somebody_changed_since_stays() {
        let mut document = parse(JSON, "json");
        let record = put(
            &mut document,
            &[(&["model"], json!("glm")), (&["env", "A"], json!("2"))],
        );
        document.set(&way(&["model"]), &json!("newer")).unwrap();
        undo(&mut document, &record).unwrap();
        assert_eq!(document.get(&way(&["model"])), Some(json!("newer")));
        assert_eq!(document.get(&way(&["env", "A"])), Some(json!("1")));
    }

    #[test]
    fn a_setting_of_another_shape_is_left_alone() {
        let mut document = parse(r#"{ "env": "x" }"#, "json");
        assert!(document.set(&way(&["env", "A"]), &json!("1")).is_err());
    }
}
