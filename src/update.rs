//! Replaces this program with the newest one: `wold güncelle`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sha2::{Digest, Sha256};

use crate::api;

const SITE: &str = "https://wold.cloud";
const LARGEST: u64 = 64 * 1024 * 1024;

/// The name of this computer's program on the site.
fn file() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "wold-windows-x64.exe",
        ("linux", "x86_64") => "wold-linux-x64",
        ("macos", "aarch64") => "wold-mac-arm64",
        ("macos", "x86_64") => "wold-mac-x64",
        (system, processor) => bail!("Bu bilgisayar için hazır program yok: {system} {processor}"),
    })
}

fn download(name: &str, wait: Duration) -> Result<Vec<u8>> {
    let site = api::address("WOLD_SITE_URL", SITE)?;
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(wait))
        .max_redirects(0)
        .build()
        .new_agent();
    agent
        .get(format!("{site}/indir/{name}"))
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(LARGEST).read_to_vec())
        .map_err(|_| anyhow!("İndirilemedi. Biraz sonra yeniden dene."))
}

/// The fingerprint the newest program must have.
fn newest(file: &str, wait: Duration) -> Result<String> {
    let sums = String::from_utf8_lossy(&download("SHA256SUMS", wait)?).into_owned();
    wanted(&sums, file).context("Sitede bu bilgisayar için program bulunamadı.")
}

/// A line is "<fingerprint>  <name>", the name may start with a star.
fn wanted(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == file && sum.len() == 64)
            .then(|| sum.to_ascii_lowercase())
    })
}

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The real place of this program, also when it was started by a link.
fn myself() -> Result<PathBuf> {
    std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .context("Programın yeri bulunamadı")
}

/// Whether a newer one is there. Not knowing is no reason to complain.
pub fn waits() -> bool {
    let check = || -> Result<bool> {
        let newest = newest(file()?, Duration::from_secs(3))?;
        Ok(fingerprint(&std::fs::read(myself()?)?) != newest)
    };
    check().unwrap_or(false)
}

pub fn run() -> Result<ExitCode> {
    let file = file()?;
    let program = myself()?;
    sweep(&program);
    let newest = newest(file, Duration::from_secs(15))?;
    let mine = std::fs::read(&program).context("Program okunamadı")?;
    if fingerprint(&mine) == newest {
        println!("wold zaten güncel.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("Yeni sürüm indiriliyor...");
    let bytes = download(file, Duration::from_secs(300))?;
    if fingerprint(&bytes) != newest {
        bail!("İnen dosya bozuk, hiçbir şey değişmedi. Yeniden dene.");
    }
    let fresh = beside(&program, "new");
    let done = put(&fresh, &bytes).and_then(|()| swap(&program, &fresh));
    if done.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    done?;
    println!("wold güncellendi. Açık pencerelerdeki wold kapanana kadar eski sürümle çalışır.");
    Ok(ExitCode::SUCCESS)
}

/// "wold.new.1234.exe" next to "wold.exe"
fn beside(program: &Path, what: &str) -> PathBuf {
    let name = format!("wold.{what}.{}", std::process::id());
    program.with_file_name(name + std::env::consts::EXE_SUFFIX)
}

fn put(fresh: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(fresh, bytes)
        .with_context(|| format!("Yeni sürüm yazılamadı: {}", fresh.display()))?;
    #[cfg(unix)]
    std::fs::set_permissions(fresh, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .context("Yeni sürüm çalıştırılabilir yapılamadı")?;
    let starts = Command::new(fresh)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !starts.is_ok_and(|s| s.success()) {
        bail!("Yeni sürüm bu bilgisayarda açılmadı, eskisi duruyor.");
    }
    Ok(())
}

/// Windows lets a running program be renamed, but not overwritten.
fn swap(program: &Path, fresh: &Path) -> Result<()> {
    let problem = "Program değiştirilemedi, eskisi duruyor";
    if !cfg!(windows) {
        return std::fs::rename(fresh, program).context(problem);
    }
    let old = beside(program, "old");
    std::fs::rename(program, &old).context(problem)?;
    if let Err(error) = std::fs::rename(fresh, program) {
        std::fs::rename(&old, program).context("Program yerine konamadı, yeniden kur")?;
        return Err(error).context(problem);
    }
    Ok(())
}

/// Old ones that were still running the last time.
fn sweep(program: &Path) {
    let Some(entries) = program.parent().and_then(|p| std::fs::read_dir(p).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        if leftover(&entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Exactly the names given by `beside`, nothing else in that folder is ours.
fn leftover(name: &str) -> bool {
    name.strip_prefix("wold.old.")
        .and_then(|rest| rest.strip_suffix(std::env::consts::EXE_SUFFIX))
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_line_counts() {
        let sum = "AB".repeat(32);
        let sums = format!("{}  wold-linux-x64\n{sum} *wold-mac-x64\n", "0".repeat(64));
        assert_eq!(wanted(&sums, "wold-mac-x64"), Some("ab".repeat(32)));
        assert_eq!(wanted(&sums, "wold-mac"), None);
        assert_eq!(wanted("kisa  wold-mac-x64", "wold-mac-x64"), None);
    }

    #[test]
    fn only_our_own_leftovers_go() {
        let end = std::env::consts::EXE_SUFFIX;
        assert!(leftover(&format!("wold.old.12{end}")));
        for other in ["wold", "wold.old.", "wold.old.txt", "wold.old.1x"] {
            assert!(!leftover(&format!("{other}{end}")), "{other}");
        }
    }
}
