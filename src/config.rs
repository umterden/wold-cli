//! The key and the chosen model, in one file only its owner can read.

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::provider::Provider;

/// Has no `Debug` on purpose: it holds the key.
#[derive(Serialize, Deserialize)]
pub struct Config {
    pub key: String,
    pub model: String,
    /// Nothing until the person was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<Search>,
    /// On until the person says otherwise. Nothing until they were told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saving: Option<bool>,
    /// The agents whose person was asked about keeping Wold in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<String>,
}

/// Where the agents look things up.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Search {
    Off,
    /// At Exa without an account, as much as it gives away.
    Free,
    /// With the person's own key at a company they chose.
    Own {
        provider: Provider,
        key: String,
    },
}

pub fn directory() -> Result<PathBuf> {
    let from = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(own) = from("WOLD_HOME") {
        return Ok(own);
    }
    let base = if cfg!(windows) {
        from("APPDATA")
    } else {
        from("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))
    };
    Ok(base.context("Ayar klasörü bulunamadı.")?.join("wold"))
}

fn file() -> Result<PathBuf> {
    Ok(directory()?.join("config.json"))
}

/// Writes a file next to the key. Never the key itself.
pub fn beside(name: &str, text: &str) -> Result<PathBuf> {
    let path = directory()?.join(name);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("{} açılamadı", folder.display()))?;
    }
    std::fs::write(&path, text).with_context(|| format!("{} yazılamadı", path.display()))?;
    Ok(path)
}

/// Writes a file that only its owner can read, all of it or nothing.
pub fn private(name: &str, text: &[u8]) -> Result<PathBuf> {
    let directory = directory()?;
    let path = directory.join(name);
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("{} açılamadı", directory.display()))?;
    // Written aside first, so that a full disk does not lose the old one.
    let fresh = directory.join(format!("{name}.{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&fresh)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text))
        .and_then(|()| std::fs::rename(&fresh, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    written.with_context(|| format!("{} yazılamadı", path.display()))?;
    Ok(path)
}

/// Removes one of our files, if there is one.
pub fn forget(name: &str) -> Result<()> {
    match std::fs::remove_file(directory()?.join(name)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("{name} silinemedi"))
        }
        _ => Ok(()),
    }
}

impl Config {
    pub fn load() -> Result<Option<Self>> {
        let path = file()?;
        let text = match std::fs::read(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context(format!("{} okunamadı", path.display())),
        };
        // The parser quotes what it stumbles on, which may be the key.
        let config = serde_json::from_slice(&text)
            .ok()
            .with_context(|| format!("{} bozuk. Yeniden kur: wold kur", path.display()))?;
        Ok(Some(config))
    }

    pub fn needed() -> Result<Self> {
        Self::load()?.context("Önce kurulum yap: wold kur")
    }

    pub fn save(&self) -> Result<()> {
        private("config.json", &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    /// Whether there was one.
    pub fn remove() -> Result<bool> {
        match std::fs::remove_file(file()?) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error).context("Anahtar silinemedi"),
        }
    }
}
