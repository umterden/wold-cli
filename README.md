# wold

Bilgisayarındaki kod aracını [Wold](https://wold.cloud)'a bağlayan komut. Claude Code, Codex, OpenCode ve on aracı daha tek anahtarla açar, kapanınca oturumun ne tuttuğunu yazar.

> Wold ücretsiz ve davetli bir beta. Davet için [siteden](https://wold.cloud) sıraya girebilirsin.

## Kur

Windows'ta PowerShell'e yapıştır:

```powershell
irm https://wold.cloud/kur.ps1 | iex
```

macOS ve Linux'ta:

```sh
curl -fsSL https://wold.cloud/kur.sh | sh
```

Sonra projenin klasöründe `wold claude` yaz. Bütün komutlar: `wold yardim`

## Ne yapar, ne yapmaz

- Aracı, Wold'un adresi ve senin anahtarınla açar. Aracın kendi ayar dosyalarına dokunmaz: yalnız `claude` yazınca eskisi gibi açılır.
- Anahtarını kendi klasöründeki `config.json` dosyasında tutar. macOS ve Linux'ta dosyayı yalnız sen okuyabilirsin. Araca ortam değişkeniyle verir, komut satırına veya araç için yazdığı dosyalara koymaz.
- `api.wold.cloud` adresine, yeni sürüm için `wold.cloud` adresine ve web aramasını açarsan seçtiğin arama firmasına bağlanır. Kullanım bilgisi toplamaz.
- Güncellemeyi yalnız `wold guncelle` yazınca kurar. İnen dosyanın SHA-256 özetini sitedeki listeyle karşılaştırır, tutmazsa eskisi kalır.

## Kaynaktan derle

[Rust](https://rustup.rs) gerekir.

```sh
cargo build --release
cargo test
```

Testler gerçek Wold'a bağlanmaz, `tests/world` içindeki küçük sahte sunucuyu kullanır.

| Dosya | İşi |
|---|---|
| `src/agent.rs`, `src/tools.rs` | Araçların listesi ve her birinin nasıl ayarlandığı |
| `src/api.rs` | Wold'a sorulan sorular |
| `src/config.rs` | Anahtar ve ayarlar |
| `src/search.rs`, `src/provider.rs`, `src/bridge.rs` | Web araması |
| `src/saving.rs` | Claude Code'u daha az araçla, daha ucuza açma |
| `src/update.rs` | Güncelleme |

## Katkı

Yeni bir araç için `src/tools.rs` içine bir işlev, `src/agent.rs` içindeki listeye bir satır yeter. Göndermeden önce aracı gerçek bir modelle dene: dosya okusun, dosya yazsın, komut çalıştırsın. Ne denediğini yaz.

Hata ve öneri için issue aç. API anahtarını veya özel bir bilgini yazma, herkes görür. Güvenlik açığını [böyle bildir](SECURITY.md).

[MIT lisansı](LICENSE). Wold'un sunucu kodu bu depoda değildir ve kapalıdır.

<sub>**In English:** `wold` connects coding agents such as Claude Code, Codex and OpenCode to Wold, an AI API with a Turkish interface, without touching their own settings.</sub>
