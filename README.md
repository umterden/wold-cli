<p align="center"><a href="https://wold.cloud"><img src=".github/assets/kapak.svg" alt="wold: 13 kod aracı, tek anahtar. Claude Code, OpenCode, Codex, Pi, Kilo Code, Qwen Code, Kimi Code, Copilot CLI, Droid, Crush, Goose, Mistral Vibe, Aider." width="100%"></a></p>

<p align="center">
  <a href="#kur">Kur</a> ·
  <a href="#araçlar">Araçlar</a> ·
  <a href="#komutlar">Komutlar</a> ·
  <a href="https://wold.cloud/rehber">Rehber</a> ·
  <a href="https://wold.cloud/modeller">Modeller ve fiyatlar</a>
</p>

<p align="center"><a href="https://github.com/umterden/wold-cli/actions/workflows/test.yml"><img src="https://github.com/umterden/wold-cli/actions/workflows/test.yml/badge.svg?branch=main" alt="Windows, macOS ve Linux testlerinin durumu"></a></p>

`wold`, bilgisayarındaki kod aracını [Wold](https://wold.cloud)'un modelleriyle açar. Anahtarını bir kez sorar, her araca kendi istediği ayarı verir. Aracı kapatınca o oturumun ne tuttuğunu yazar.

<p align="center"><img src=".github/assets/terminal.svg" alt="wold claude Claude Code'u açar, kapanınca oturumun fişini yazar. wold sor terminalden soru sorar." width="560"></p>

<p align="center"><sub>Fişteki sayılar örnektir.</sub></p>

## Kur

Windows'ta PowerShell'e yapıştır:

```powershell
irm https://wold.cloud/kur.ps1 | iex
```

macOS ve Linux'ta:

```sh
curl -fsSL https://wold.cloud/kur.sh | sh
```

Sonra projenin klasöründe `wold claude` yaz.

> Wold ücretsiz bir beta. Anahtar için önce [hesap aç](https://console.wold.cloud/kayit), kart istemiyoruz.

## Araçlar

Her birini listeye koymadan önce gerçek bir modelle denedik: dosya okudu, dosya değiştirdi, komut çalıştırdı. Aider komut çalıştırmaz, onda yalnız dosya değişikliğine baktık.

| Araç | Komut | Ayarı nasıl veriyor |
|---|---|---|
| [Claude Code](https://claude.com/claude-code) | `wold claude` | `ANTHROPIC_*` değişkenleri |
| [OpenCode](https://opencode.ai) | `wold opencode` | `OPENCODE_CONFIG_CONTENT` |
| [Codex](https://developers.openai.com/codex/cli) | `wold codex` | `-c` seçenekleri |
| [Pi](https://pi.dev) | `wold pi` | Küçük bir eklenti dosyası |
| [Kilo Code](https://kilo.ai/cli) | `wold kilo` | `KILO_CONFIG_CONTENT` |
| Qwen Code | `wold qwen` | `OPENAI_*` ve `--auth-type openai` |
| Kimi Code | `wold kimi` | `KIMI_MODEL_*` değişkenleri |
| Copilot CLI | `wold copilot` | `COPILOT_PROVIDER_*` değişkenleri |
| Droid | `wold droid` | `--settings` dosyası |
| Crush | `wold crush` | O oturuma ayrı bir ayar klasörü |
| Goose | `wold goose` | `GOOSE_*` ve `OPENAI_HOST` |
| Mistral Vibe | `wold vibe` | `VIBE_*` değişkenleri |
| Aider | `wold aider` | `--model` ve bir model dosyası |

Listede olmayan bir programı `wold calistir <komut>` ile dene: OpenAI ve Anthropic değişkenlerinin hepsini birden verir. Nerede takıldığımızı ve listeye alamadıklarımızı [ayrıca yazdık](https://wold.cloud/kod-araclari).

Aracın adından sonra yazdıkların araca olduğu gibi gider: `wold claude --continue`

## Komutlar

| Komut | İşi |
|---|---|
| `wold sor <soru>` | Terminalden tek soru sorar. `git diff \| wold sor "..."` da olur |
| `wold fis` | Son işin fişi |
| `wold durum` | Bu ayki kullanımın ve kalan hakkın |
| `wold model [ad]` | Modeli gösterir veya değiştirir |
| `wold kalici [araç]` | Wold'u OpenCode, Claude Code veya Codex'te hep açık tutar. Sonuna `kapat` yazınca geri alır |
| `wold masaustu` | OpenCode'un masaüstü uygulamasını Wold modelleriyle açar. Yoksa kurulum dosyasını kendi sitesinden indirtir |
| `wold arama` | Claude Code, OpenCode ve Kilo Code'a web araması ekler |
| `wold tasarruf` | Claude Code'u daha az araçla, daha ucuza açar. Baştan açık |
| `wold kur` | Anahtarını ve modelini baştan sorar |
| `wold guncelle` | Son sürümü alır |
| `wold cikis` | Anahtarı bilgisayarından siler |

## Bilgisayarında neye dokunur?

- **OpenCode'un ayarına Wold'u ekler.** Sonra yalnız `opencode` yazınca da modeller listede olur, seçtiğin model değişmez.
- **Claude Code ve Codex'te önce sorar.** Hayır dersen yalnız `claude` yazınca eskisi gibi açılır. Diğer araçların ayarına dokunmaz.
- **Eklediğini geri alır.** `wold kalici <araç> kapat` ve `wold cikis` eski ayarını geri koyar. İçinde yorum olan JSON dosyasını değiştirmez.
- **Anahtarın kendi klasöründeki `config.json` dosyasında durur.** macOS ve Linux'ta dosyayı yalnız sen okuyabilirsin. Araca ortam değişkeniyle verilir, komut satırına veya aracın ayarlarına konmaz. Kalıcı ayar açıkken OpenCode onu aynı klasördeki `key` dosyasından, Claude Code ve Codex `wold` komutundan okur.
- **Kurulum dosyası çalıştırmaz.** `wold masaustu`, uygulama yoksa yalnız tarayıcıda OpenCode'un indirme adresini açar.
- **Üç yere bağlanır:** `api.wold.cloud`, yeni sürüm için `wold.cloud` ve web aramasını açarsan seçtiğin arama firması. Kullanım bilgisi toplamaz.
- **Kendi kendine güncellenmez.** `wold guncelle` yazınca inen dosyanın SHA-256 özetini sitedeki listeyle karşılaştırır, tutmazsa eskisi kalır.

## Kaynaktan derle

[Rust](https://rustup.rs) gerekir.

```sh
git clone https://github.com/umterden/wold-cli
cd wold-cli
cargo build --release
cargo test
```

Testler gerçek Wold'a bağlanmaz, `tests/world` içindeki küçük sahte sunucuyu kullanır.

<details>
<summary><b>Hangi dosya ne yapar?</b></summary>

| Dosya | İşi |
|---|---|
| `src/agent.rs`, `src/tools.rs` | Araçların listesi ve her birinin nasıl ayarlandığı |
| `src/api.rs` | Wold'a sorulan sorular |
| `src/config.rs` | Anahtar ve ayarlar |
| `src/app.rs` | OpenCode uygulamasını bulma ve açma |
| `src/keep.rs` | Wold'u aracın kendi ayarına ekleme ve geri alma |
| `src/search.rs`, `src/provider.rs`, `src/bridge.rs` | Web araması |
| `src/saving.rs` | Claude Code'u daha az araçla açma |
| `src/receipt.rs`, `src/status.rs`, `src/home.rs` | Fiş, durum ve yardım ekranı |
| `src/update.rs` | Güncelleme |

</details>

## Katkı

**Yeni araç:** `src/tools.rs` içine bir işlev, `src/agent.rs` içindeki listeye bir satır. Göndermeden önce gerçek bir modelle dene: dosya okusun, dosya yazsın, komut çalıştırsın. Ne denediğini PR'a yaz.

**Hata veya istek:** [issue aç](https://github.com/umterden/wold-cli/issues/new/choose). API anahtarını yazma, herkes görür. Güvenlik açığını [böyle bildir](SECURITY.md).

[MIT lisansı](LICENSE). Wold'un sunucu kodu kapalıdır, API örnekleri [wold deposunda](https://github.com/umterden/wold).

<sub>**In English:** `wold` connects 13 coding agents, such as Claude Code, Codex and OpenCode, to Wold, an AI API with a Turkish interface. It can stay in their settings, undoes that on request, and prints what each session cost.</sub>
