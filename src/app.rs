//! `wold masaustu`: the OpenCode app with Wold in its list.
//!
//! The app reads the settings that `keep` writes for the command of the same
//! name. We only open what is there. Who has no app gets the installer from
//! its maker through the browser, we never run one ourselves.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Result, bail};

use crate::agent::OPENCODE;
use crate::keep;

const PAGE: &str = "https://opencode.ai/download";
/// The app registers itself for addresses that start like this.
const LINK: &str = "opencode://";

pub fn open() -> Result<ExitCode> {
    keep::change(Some(OPENCODE), None)?;
    if let Some(app) = installed() {
        if !start(app) {
            bail!("OpenCode uygulaması açılamadı. Kendin aç, Wold listede olacak.");
        }
        println!("OpenCode uygulaması açılıyor. Zaten açıksa kapatıp yeniden aç.");
        println!("Listede Wold yoksa uygulama eskidir, yenisi: {PAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    let address = installer(std::env::consts::OS, std::env::consts::ARCH);
    println!("OpenCode uygulaması bu bilgisayarda yok. Kurulum dosyası tarayıcında iniyor:");
    println!("  {address}");
    println!("Kurup aç, Wold modelleri listede hazır olacak.");
    // Without a browser the address above is enough.
    start(browser(&address));
    Ok(ExitCode::SUCCESS)
}

fn installer(system: &str, processor: &str) -> String {
    let file = match (system, processor) {
        ("windows", "x86_64") => "windows-x64-nsis",
        ("macos", "aarch64") => "darwin-aarch64-dmg",
        ("macos", _) => "darwin-x64-dmg",
        ("linux", "x86_64") => "linux-x64-deb",
        _ => return PAGE.into(),
    };
    format!("{PAGE}/stable/{file}")
}

/// How to start the app, if it is here.
fn installed() -> Option<Command> {
    if cfg!(windows) {
        let key = r"HKCU\Software\Classes\opencode\shell\open\command";
        let output = Command::new("reg").args(["query", key, "/ve"]).output();
        let program = quoted(&String::from_utf8_lossy(&output.ok()?.stdout))?;
        // It may have been removed without tidying up.
        program.is_file().then(|| Command::new(program))
    } else if cfg!(target_os = "macos") {
        let mine = std::env::home_dir().map(|home| home.join("Applications"));
        let places = [Some(PathBuf::from("/Applications")), mine];
        let app = places
            .into_iter()
            .flatten()
            .map(|place| place.join("OpenCode.app"))
            .find(|app| app.is_dir())?;
        let mut command = Command::new("open");
        command.arg(app);
        Some(command)
    } else {
        let output = Command::new("xdg-mime")
            .args(["query", "default", "x-scheme-handler/opencode"])
            .output();
        let known = output.is_ok_and(|o| !o.stdout.trim_ascii().is_empty());
        known.then(|| browser(LINK))
    }
}

/// The program in `"C:\...\OpenCode.exe" "%1"`.
fn quoted(text: &str) -> Option<PathBuf> {
    let program = text.split('"').nth(1)?;
    Path::new(program).is_absolute().then(|| program.into())
}

/// Whatever the computer opens such an address with.
fn browser(address: &str) -> Command {
    let (program, before): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(before).arg(address);
    command
}

/// Lets it go on without us. Whether it could be started.
fn start(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_gets_an_installer_that_fits() {
        let end = |system, processor| installer(system, processor).replace(PAGE, "");
        assert_eq!(end("windows", "x86_64"), "/stable/windows-x64-nsis");
        assert_eq!(end("macos", "aarch64"), "/stable/darwin-aarch64-dmg");
        assert_eq!(end("linux", "x86_64"), "/stable/linux-x64-deb");
        // For these there is no short address, the page lists them.
        assert_eq!(end("windows", "aarch64") + &end("linux", "aarch64"), "");
    }

    #[cfg(windows)]
    #[test]
    fn the_program_is_found_in_what_windows_says() {
        let text = "\r\nHKEY_CURRENT_USER\\X\r\n    (Default)    REG_SZ    \"C:\\A b\\OpenCode.exe\" \"%1\"\r\n";
        assert_eq!(quoted(text), Some("C:\\A b\\OpenCode.exe".into()));
        assert_eq!(quoted("    (Default)    REG_SZ    \"x.exe\""), None);
        assert_eq!(quoted(""), None);
    }
}
