//! The `wold` command against Wold and a pretended agent.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

mod world;
use world::World;

struct Desk {
    home: PathBuf,
    api: String,
}

impl Desk {
    fn new(world: &World) -> Self {
        static DESKS: AtomicUsize = AtomicUsize::new(0);
        let number = DESKS.fetch_add(1, Ordering::Relaxed);
        let name = format!("wold-cli-{}-{number}", std::process::id());
        let home = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&home).unwrap();
        Self {
            home,
            api: world.url.clone(),
        }
    }

    fn wold(&self, args: &[&str]) -> Command {
        let path = std::env::var_os("PATH").unwrap();
        let mut places = vec![self.home.clone()];
        places.extend(std::env::split_paths(&path));
        let mut command = Command::new(env!("CARGO_BIN_EXE_wold"));
        command
            .args(args)
            .env("WOLD_HOME", self.home.join("settings"))
            .env("WOLD_API_URL", &self.api)
            // Nobody listens there: tests do not ask the real site.
            .env("WOLD_SITE_URL", "http://127.0.0.1:9")
            .env("WOLD_SEARCH_URL", "http://127.0.0.1:9")
            .env("PATH", std::env::join_paths(places).unwrap())
            // Never the settings of whoever runs the tests.
            .env("HOME", self.home.join("me"))
            .env("USERPROFILE", self.home.join("me"))
            .env("XDG_CONFIG_HOME", self.home.join("me/.config"))
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env("ANTHROPIC_API_KEY", "somebody-elses")
            .stdin(Stdio::null());
        command
    }

    /// Runs off the async threads: the gateway lives there.
    async fn run(&self, args: &[&str], typed: &str) -> (Option<i32>, String, String) {
        self.finish(self.wold(args), typed).await
    }

    async fn finish(&self, mut command: Command, typed: &str) -> (Option<i32>, String, String) {
        let typed = typed.to_owned();
        let output = tokio::task::spawn_blocking(move || -> Output {
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            // It may have ended without reading.
            let _ = stdin.write_all(typed.as_bytes());
            drop(stdin);
            child.wait_with_output().unwrap()
        })
        .await
        .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    }

    /// A program that notes its settings, asks one question and ends with 7.
    fn pretend(&self, name: &str) {
        let body = self.home.join("body.json");
        std::fs::write(
            &body,
            r#"{"model":"good","max_tokens":100,"messages":[{"role":"user","content":"Selam"}]}"#,
        )
        .unwrap();
        let (file, script) = if cfg!(windows) {
            (
                format!("{name}.cmd"),
                "@echo off\r\nif \"%~1\"==\"--version\" (echo 1.3.4& exit /b 0)\r\nset > \"%~dp0seen.txt\"\r\necho args=%* >> \"%~dp0seen.txt\"\r\ncurl -s -o \"%~dp0answer.json\" -H \"Authorization: Bearer %ANTHROPIC_AUTH_TOKEN%%WOLD_API_KEY%\" -H \"Content-Type: application/json\" -d @\"%~dp0body.json\" %WOLD_API_URL%/v1/messages\r\necho agent speaking\r\nexit /b 7\r\n",
            )
        } else {
            (
                name.to_owned(),
                "#!/bin/sh\n[ \"$1\" = --version ] && echo 1.3.4 && exit 0\nd=$(dirname \"$0\")\nenv > \"$d/seen.txt\"\necho \"args=$*\" >> \"$d/seen.txt\"\ncurl -s -o \"$d/answer.json\" -H \"Authorization: Bearer $ANTHROPIC_AUTH_TOKEN$WOLD_API_KEY\" -H 'Content-Type: application/json' -d @\"$d/body.json\" \"$WOLD_API_URL/v1/messages\"\necho agent speaking\nexit 7\n",
            )
        };
        let path = self.home.join(file);
        std::fs::write(&path, script).unwrap();
        allow_running(&path);
    }

    fn seen(&self) -> String {
        std::fs::read_to_string(self.home.join("seen.txt")).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

#[cfg(unix)]
fn allow_running(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn allow_running(_: &Path) {}

#[tokio::test]
async fn from_key_to_receipt() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("claude");

    let (code, _, error) = desk.run(&["claude"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("wold kur"), "{error}");

    let (code, out, error) = desk.run(&["kur"], &format!("{}\n", world.me.key)).await;
    assert_eq!(code, Some(0), "{out}{error}");
    assert!(out.contains("wold claude"), "{out}");
    assert!(!out.contains(&world.me.key));

    let (code, out, error) = desk.run(&["claude", "-p", "merhaba"], "").await;
    // The agent's own ending and output come through untouched.
    assert_eq!(code, Some(7), "{out}{error}");
    assert_eq!(out.trim(), "agent speaking");
    assert!(error.contains("good × 1"), "{error}");
    assert!(error.contains("Toplam"), "{error}");

    let seen = desk.seen();
    let has = |line: &str| seen.lines().any(|l| l.trim() == line);
    assert!(has(&format!("ANTHROPIC_BASE_URL={}", world.url)), "{seen}");
    assert!(has("ANTHROPIC_MODEL=good"));
    assert!(has("ANTHROPIC_DEFAULT_HAIKU_MODEL=good"));
    // Settings of a project folder must not send the key somewhere else.
    let args = seen
        .lines()
        .find_map(|l| l.trim().strip_prefix("args="))
        .and_then(|l| Some(l.split_once("--settings ")?.1))
        .unwrap_or_else(|| panic!("{seen}"));
    let file = args.strip_suffix(" -p merhaba").unwrap();
    let settings = std::fs::read_to_string(file.trim_matches('"')).unwrap();
    assert!(settings.contains(&world.url) && !settings.contains(&world.me.key));
    assert!(seen.contains("CLAUDE_CODE_MAX_CONTEXT_TOKENS="));
    assert!(!seen.contains("ANTHROPIC_API_KEY="), "{seen}");

    // Nobody was asked about a search, so there is none.
    assert!(!seen.contains("--mcp-config"), "{seen}");

    let (code, out, _) = desk.run(&["fis"], "").await;
    assert_eq!(code, Some(0));
    assert!(out.contains("good × 1"), "{out}");

    let (code, _, error) = desk.run(&["model", "yok"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("good"), "{error}");

    assert_eq!(desk.run(&["cikis"], "").await.0, Some(0));
    assert!(!desk.home.join("settings/config.json").exists());
}

#[tokio::test]
async fn a_question_from_the_terminal() {
    let world = World::start().await;
    world.model("echo", &["echo"]).await;
    let desk = Desk::new(&world);
    let (code, _, error) = desk.run(&["sor", "ne", "bu"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("wold kur"), "{error}");
    desk.run(&["kur"], &world.me.key).await;

    let (code, out, error) = desk.run(&["sor", "ne", "bu"], "").await;
    assert_eq!((code, out.as_str()), (Some(0), "ne bu\n"), "{error}");
    // Text from another program goes along, and cannot steer the terminal.
    let (code, out, _) = desk.run(&["sor", "ne bu"], "hata\u{1b}[2J 7\n").await;
    assert_eq!((code, out.as_str()), (Some(0), "ne bu\n\n---\nhata[2J 7\n"));
    let (code, _, error) = desk.run(&["sor"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("wold sor"), "{error}");
}

#[tokio::test]
async fn a_broken_answer_is_not_a_success() {
    let world = World::start().await;
    world.model("broken", &["break"]).await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    let (code, out, error) = desk.run(&["sor", "ne bu"], "").await;
    assert_eq!(code, Some(1), "{out}{error}");
    assert!(!out.is_empty() && !error.is_empty());
}

#[tokio::test]
async fn what_is_left() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    let line = |out: &str, name: &str| {
        let line = out.lines().find(|l| l.trim().starts_with(name)).unwrap();
        line.split_whitespace().next_back().unwrap().to_owned()
    };
    let (code, out, error) = desk.run(&["durum"], "").await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(line(&out, "Model"), "good");
    assert_eq!(line(&out, "Bu ay kullanılan"), "$0,00");
    assert_eq!(line(&out, "Kalan"), line(&out, "Bu ayki hakkın"));

    desk.run(&["sor", "selam"], "").await;
    let (_, out, _) = desk.run(&["durum"], "").await;
    assert_ne!(line(&out, "Bu ay kullanılan"), "$0,00");
    assert_ne!(line(&out, "Kalan"), line(&out, "Bu ayki hakkın"));
    // The site did not answer, which is not worth a word.
    assert!(!out.contains("Yeni sürüm"), "{out}");
}

fn fingerprint(bytes: &[u8]) -> String {
    use sha2::Digest;
    let sum = sha2::Sha256::digest(bytes);
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

#[tokio::test]
async fn it_replaces_itself() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    let name = format!("wold{}", std::env::consts::EXE_SUFFIX);
    let program = desk.home.join(&name);
    std::fs::copy(env!("CARGO_BIN_EXE_wold"), &program).unwrap();
    let old = std::fs::read(&program).unwrap();
    let mut new = old.clone();
    new.extend(b"newer");

    let file = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => "wold-windows-x64.exe",
        ("macos", "aarch64") => "wold-mac-arm64",
        ("macos", _) => "wold-mac-x64",
        _ => "wold-linux-x64",
    };
    let site = async |bytes: Vec<u8>, promised: &[u8]| {
        let sums = format!("{}  {file}\n", fingerprint(promised));
        let router = axum::Router::new()
            .route("/indir/SHA256SUMS", axum::routing::get(async move || sums))
            .route(
                &format!("/indir/{file}"),
                axum::routing::get(async move || bytes),
            );
        world::serve(router).await
    };
    let run = async |site: &str, args: &[&str]| {
        let mut command = Command::new(&program);
        command
            .args(args)
            .env("WOLD_HOME", desk.home.join("settings"))
            .env("WOLD_API_URL", &desk.api)
            .env("WOLD_SITE_URL", site);
        desk.finish(command, "").await
    };

    let same = site(old.clone(), &old).await;
    let (code, out, error) = run(&same, &["guncelle"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert!(out.contains("zaten güncel"), "{out}");

    // What arrived is not what was promised.
    let damaged = site(old.clone(), &new).await;
    let (code, _, error) = run(&damaged, &["guncelle"]).await;
    assert_eq!(code, Some(1));
    assert!(error.contains("bozuk"), "{error}");
    // As promised, but it does not start.
    let useless = site(b"nothing".to_vec(), b"nothing").await;
    let (code, _, error) = run(&useless, &["guncelle"]).await;
    assert_eq!(code, Some(1), "{error}");
    assert!(std::fs::read(&program).unwrap() == old);

    let newer = site(new.clone(), &new).await;
    assert!(run(&newer, &["durum"]).await.1.contains("wold güncelle"));
    let (code, out, error) = run(&newer, &["güncelle"]).await;
    assert_eq!(code, Some(0), "{out}{error}");
    assert!(std::fs::read(&program).unwrap() == new);
    // The new one works and clears away what the old one had to leave.
    let (code, out, error) = run(&newer, &["guncelle"]).await;
    assert_eq!(code, Some(0), "{error}");
    assert!(out.contains("zaten güncel"), "{out}");
    let left: Vec<_> = std::fs::read_dir(&desk.home)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("wold."))
        .collect();
    assert!(left.iter().all(|n| *n == name), "{left:?}");
}

#[tokio::test]
async fn the_search_is_chosen_once() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("claude");
    desk.pretend("opencode");
    desk.run(&["kur"], &world.me.key).await;
    let (_, out, _) = desk.run(&["arama"], "").await;
    assert!(out.contains("seçilmedi"), "{out}");
    let (code, _, error) = desk.run(&["arama", "belki"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("kapat"), "{error}");

    desk.run(&["arama", "ucretsiz"], "").await;
    desk.run(&["claude", "soru"], "").await;
    let seen = desk.seen();
    let args = seen.lines().find(|l| l.starts_with("args=")).unwrap();
    assert!(
        args.contains("--mcp-config=") && args.trim().ends_with(" soru"),
        "{args}"
    );
    let file = desk.home.join("settings/claude-web.json");
    let web = std::fs::read_to_string(&file).unwrap();
    assert!(web.contains("https://mcp.exa.ai/mcp?tools=") && !web.contains("x-api-key"));
    desk.run(&["opencode"], "").await;
    assert!(desk.seen().contains(r#""mcp":{"web":"#), "{}", desk.seen());

    // A key of their own is tried first, and is in no file but one.
    let company = axum::Router::new().route(
        "/res/v1/web/search",
        axum::routing::post(
            async |headers: axum::http::HeaderMap,
                   axum::Json(body): axum::Json<serde_json::Value>| {
                if headers
                    .get("x-subscription-token")
                    .is_none_or(|k| k != "brave-iyi")
                {
                    return (axum::http::StatusCode::UNPROCESSABLE_ENTITY, "{}".into());
                }
                let found = serde_json::json!({ "web": { "results": [
                    { "title": body["q"], "url": "https://a.example", "description": "metin" },
                ] } });
                (axum::http::StatusCode::OK, found.to_string())
            },
        ),
    );
    let company = world::serve(company).await;
    let at_company = async |args: &[&str], input: &str| {
        let mut command = desk.wold(args);
        command.env("WOLD_SEARCH_URL", &company);
        desk.finish(command, input).await
    };
    let own = async |key: &str| at_company(&["arama", "brave"], key).await;
    assert!(own("brave-kotu\n").await.2.contains("kabul etmedi"));
    assert!(own(&world.me.key).await.2.contains("Wold anahtarın"));
    let (_, out, _) = desk.run(&["arama"], "").await;
    assert!(out.contains("ücretsiz"), "a bad key changed it: {out}");
    let (code, out, error) = own("brave-iyi\n").await;
    assert_eq!(code, Some(0), "{error}");
    assert!(out.contains("Brave") && !out.contains("brave-iyi"), "{out}");

    desk.run(&["claude"], "").await;
    let web = std::fs::read_to_string(&file).unwrap();
    assert!(web.contains("arama-koprusu"), "{web}");
    let settings = std::fs::read_to_string(desk.home.join("settings/claude.json")).unwrap();
    assert!(settings.contains("mcp__web__web_search"), "{settings}");
    for seen in [web, settings, desk.seen()] {
        assert!(!seen.contains("brave-iyi"), "{seen}");
    }
    let call = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"web_search","arguments":{"query":"kedi"}}}"#;
    let (_, out, _) = at_company(&["arama-koprusu"], &format!("{call}\n")).await;
    let answer: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(answer["id"], 7);
    let text = &answer["result"]["content"][0]["text"];
    assert_eq!(text, "kedi\nhttps://a.example\nmetin");

    // A new Wold key does not ask again.
    desk.run(&["kur"], &world.me.key).await;
    let (_, out, _) = desk.run(&["durum"], "").await;
    assert!(out.contains("Brave"), "{out}");
    desk.run(&["arama", "kapat"], "").await;
    desk.run(&["claude"], "").await;
    assert!(!desk.seen().contains("--mcp-config"), "{}", desk.seen());
    let (_, out, _) = desk.run(&["arama-koprusu"], &format!("{call}\n")).await;
    assert!(out.contains("kapalı"), "{out}");
}

#[tokio::test]
async fn claude_starts_with_few_tools() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("claude");
    desk.run(&["kur"], &world.me.key).await;
    let tools = async |args: &[&str]| {
        desk.run(args, "").await;
        desk.seen().matches("--tools=").count()
    };
    assert_eq!(tools(&["claude", "soru"]).await, 1);
    assert!(desk.seen().contains("Bash,PowerShell,Read,"));
    // Their own choice wins.
    assert_eq!(tools(&["claude", "--tools=Read"]).await, 1);
    assert!(desk.seen().contains("--tools=Read"), "{}", desk.seen());

    let (code, _, error) = desk.run(&["tasarruf", "belki"], "").await;
    assert_eq!(code, Some(1));
    assert!(error.contains("kapat"), "{error}");
    let (_, out, _) = desk.run(&["tasarruf", "kapat"], "").await;
    assert!(out.contains("kapalı"), "{out}");
    assert_eq!(tools(&["claude", "soru"]).await, 0);
    // A new key does not turn it on again.
    desk.run(&["kur"], &world.me.key).await;
    let (_, out, _) = desk.run(&["durum"], "").await;
    assert!(
        out.contains("Tasarruf modu") && out.contains("kapalı"),
        "{out}"
    );
    desk.run(&["tasarruf", "ac"], "").await;
    assert_eq!(tools(&["claude", "soru"]).await, 1);
}

#[tokio::test]
async fn opencode_gets_its_settings_too() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("opencode");
    desk.run(&["kur"], &world.me.key).await;
    let (code, _, error) = desk.run(&["opencode"], "").await;
    assert_eq!(code, Some(7), "{error}");
    let seen = desk.seen();
    assert!(seen.contains(r#""model":"wold/good""#), "{seen}");
    // Version 1 does not know the option.
    assert!(!seen.contains("--standalone"));
    // The key is not written into the settings text.
    let settings = seen
        .lines()
        .find(|l| l.starts_with("OPENCODE_CONFIG_CONTENT="));
    assert!(!settings.unwrap().contains(&world.me.key));
}

/// Each tool learns the address and the model its own way.
#[tokio::test]
async fn every_tool_gets_its_settings() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    let base = format!("{}/v1", world.url);
    let folder = desk.home.join("settings");
    for (tool, told) in [
        ("codex", format!("model_providers.wold.base_url={base}")),
        ("pi", "--provider wold --model good".into()),
        ("kilo", r#"KILO_CONFIG_CONTENT={"model":"wold/good""#.into()),
        ("qwen", format!("--openai-base-url {base} --model good")),
        ("kimi", format!("KIMI_MODEL_BASE_URL={base}")),
        ("copilot", format!("COPILOT_PROVIDER_BASE_URL={base}")),
        ("droid", "--settings".into()),
        ("crush", "CRUSH_GLOBAL_DATA=".into()),
        ("goose", format!("OPENAI_HOST={}", world.url)),
        (
            "vibe",
            format!(r#"VIBE_PROVIDERS=[{{"name":"wold","api_base":"{base}""#),
        ),
        ("aider", format!("LITELLM_PROXY_API_BASE={base}")),
    ] {
        desk.pretend(tool);
        let (code, out, error) = desk.run(&[tool, "soru"], "").await;
        assert_eq!(code, Some(7), "{tool}: {error}");
        assert_eq!(out.trim(), "agent speaking");
        let seen = desk.seen();
        // `serde_json` may sort the fields.
        assert!(seen.contains(&told), "{tool} wants {told}: {seen}");
        let args = seen.lines().find(|l| l.starts_with("args=")).unwrap();
        assert!(args.trim().ends_with("soru"), "{tool}: {args}");
        // Other programs can read the options of a program.
        assert!(!args.contains(&world.me.key), "{tool}: {args}");
        assert!(seen.contains(&world.me.key), "{tool} has no key");
    }
    for file in ["pi.ts", "droid.json", "crush/crush.json", "aider.json"] {
        let text = std::fs::read_to_string(folder.join(file)).unwrap();
        assert!(text.contains("good"), "{file}: {text}");
        assert!(!text.contains(&world.me.key), "{file} holds the key");
        assert!(file == "aider.json" || text.contains(&base), "{file}");
    }
    // Not a session, so it does not know our options.
    desk.run(&["pi", "install", "x"], "").await;
    assert!(desk.seen().contains("args=install x"), "{}", desk.seen());
    // Alone it would start its own setup.
    desk.run(&["goose"], "").await;
    assert!(desk.seen().contains("args=session"), "{}", desk.seen());
}

#[tokio::test]
async fn any_other_program_can_be_started() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("betik");
    desk.run(&["kur"], &world.me.key).await;
    let (code, _, error) = desk.run(&["calistir", "betik", "bir", "iki"], "").await;
    assert_eq!(code, Some(7), "{error}");
    let seen = desk.seen();
    for line in [
        format!("OPENAI_BASE_URL={}/v1", world.url),
        format!("OPENAI_API_KEY={}", world.me.key),
        format!("ANTHROPIC_BASE_URL={}", world.url),
        "OPENAI_MODEL=good".into(),
        "args=bir iki".into(),
    ] {
        assert!(seen.lines().any(|l| l.trim() == line), "{line}: {seen}");
    }
    assert!(!seen.contains("somebody-elses"), "{seen}");
    assert!(desk.run(&["calistir"], "").await.2.contains("Örnek"));
    let (_, _, error) = desk.run(&["calistir", "olmayan-program"], "").await;
    assert!(error.contains("bulunamadı"), "{error}");
}

#[tokio::test]
async fn a_bad_key_is_not_kept() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    for (typed, reason) in [
        ("sk-baska\n", "wold_ ile başlar"),
        ("wold_yanlis\n", "anahtar"),
    ] {
        let (code, _, error) = desk.run(&["kur"], typed).await;
        assert_eq!(code, Some(1));
        assert!(error.to_lowercase().contains(reason), "{error}");
    }
    assert!(!desk.home.join("settings/config.json").exists());

    let mut open = desk.wold(&["kur"]);
    open.env("WOLD_API_URL", "http://example.test");
    let mut child = open
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"wold_x\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(String::from_utf8(output.stderr).unwrap().contains("https"));
}

#[cfg(unix)]
#[tokio::test]
async fn only_the_owner_reads_the_key() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    let file = std::fs::metadata(desk.home.join("settings/config.json")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o600);
}

/// It takes changes out of plain words, where nobody checks them.
#[tokio::test]
async fn aider_does_not_start_with_a_flex_model() {
    let world = World::start().await;
    world.flex("good-flex", "ok").await;
    let desk = Desk::new(&world);
    desk.run(&["kur"], &world.me.key).await;
    desk.pretend("aider");
    desk.pretend("codex");
    let (code, _, error) = desk.run(&["aider", "soru"], "").await;
    assert_eq!(code, Some(1));
    assert!(
        error.contains("Ekonomik (Flex) modellerle açılmaz"),
        "{error}"
    );
    let (code, _, error) = desk.run(&["codex", "soru"], "").await;
    assert_eq!(code, Some(7), "{error}");
}

#[tokio::test]
async fn it_stays_in_the_settings_until_it_is_taken_out() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    for name in ["opencode", "claude", "codex"] {
        desk.pretend(name);
    }
    desk.run(&["kur"], &format!("{}\n", world.me.key)).await;
    let me = desk.home.join("me");
    let files = [
        (
            "opencode",
            me.join(".config/opencode/opencode.json"),
            "{\n  \"model\": \"other/mine\",\n  \"theme\": \"dark\"\n}\n",
        ),
        (
            "claude",
            me.join(".claude/settings.json"),
            "{\n  \"env\": {\n    \"ANTHROPIC_MODEL\": \"opus\",\n    \"MINE\": \"1\"\n  }\n}\n",
        ),
        (
            "codex",
            me.join(".codex/config.toml"),
            "# mine\nmodel = \"gpt\"\n\n[tui]\nnotifications = true\n",
        ),
    ];
    for (_, file, text) in &files {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let read = |file: &PathBuf| std::fs::read_to_string(file).unwrap();

    // OpenCode only gets a longer list, so a plain start is enough.
    let (_, _, error) = desk.run(&["opencode", "--continue"], "").await;
    assert!(error.contains("kalici opencode kapat"), "{error}");
    let text = read(&files[0].1);
    assert!(
        text.contains("\"wold\"") && text.contains("other/mine"),
        "{text}"
    );
    assert!(!text.contains(&world.me.key), "{text}");
    // Said once.
    let (_, _, error) = desk.run(&["opencode"], "").await;
    assert!(!error.contains("kalici"), "{error}");
    assert_eq!(read(&files[0].1), text);

    // The others have an account of their own. Nobody was there to say yes.
    for (name, file, before) in &files[1..] {
        desk.run(&[name, "-p", "x"], "").await;
        assert_eq!(&read(file), before);
        let (code, _, error) = desk.run(&["kalici", name], "").await;
        assert_eq!(code, Some(0), "{error}");
        let text = read(file);
        assert!(
            text.contains("anahtar-ver") && text.contains("good"),
            "{text}"
        );
        assert!(!text.contains(&world.me.key), "{text}");
    }
    let (_, key, _) = desk.run(&["anahtar-ver"], "").await;
    assert_eq!(key.trim(), world.me.key);

    // One is taken out by hand, the rest goes with the key.
    let (code, _, error) = desk.run(&["kalici", "opencode", "kapat"], "").await;
    assert_eq!(code, Some(0), "{error}");
    assert_eq!(read(&files[0].1), files[0].2);
    desk.run(&["opencode"], "").await;
    assert_eq!(read(&files[0].1), files[0].2, "a no is a no");
    desk.run(&["cikis"], "").await;
    for (_, file, before) in &files {
        assert_eq!(&read(file), before);
    }
    assert!(!desk.home.join("settings/key").exists());
}

#[tokio::test]
async fn settings_we_cannot_read_are_left_alone() {
    let world = World::start().await;
    world.model("good", &["ok"]).await;
    let desk = Desk::new(&world);
    desk.pretend("opencode");
    desk.run(&["kur"], &format!("{}\n", world.me.key)).await;
    let file = desk.home.join("me/.config/opencode/opencode.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mine = "{ // mine\n \"theme\": \"dark\" }";
    std::fs::write(&file, mine).unwrap();
    // The session still opens.
    let (code, out, error) = desk.run(&["opencode"], "").await;
    assert_eq!(code, Some(7), "{error}");
    assert!(out.contains("agent speaking"), "{out}");
    assert!(error.contains("eklenemedi"), "{error}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
}
