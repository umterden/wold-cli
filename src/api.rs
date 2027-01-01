//! The few questions this program asks Wold.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::receipt::Receipt;

pub const ADDRESS: &str = "https://api.wold.cloud";
/// A sign of life arrives every 15 seconds.
const SILENCE: Duration = Duration::from_secs(60);
/// Money is set aside for the longest possible answer.
const LONGEST_ANSWER: u32 = 8_000;
const MANNER: &str = "Terminalde sorulan bir soruyu yanıtlıyorsun. En iyi tek yolu en çok 8 kısa \
    satırda anlat, ayrıntı istenirse uzat. Sorunun dilini kullan. Yanıt işlenmeden, olduğu gibi \
    görünür: Markdown işareti (**, `, #, tablo) kullanma. Komutu kendi satırına, iki boşluk \
    içeriden yaz. Kullanıcının sistemi: ";

/// Has no `Debug` on purpose: it holds the key.
pub struct Api {
    agent: ureq::Agent,
    pub address: String,
    key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    /// The name it had before, which may still be in the settings.
    former_id: Option<String>,
    pub name: String,
    pub context_tokens: u64,
    pub max_output_tokens: u64,
    #[serde(default)]
    pub zero_retention: bool,
    #[serde(default)]
    pub uncensored: bool,
    #[serde(default)]
    pub flex: bool,
    #[serde(default)]
    pub free: bool,
    /// It can look at pictures.
    #[serde(default)]
    pub images: bool,
    #[serde(rename = "price_usd_per_million_tokens")]
    price: Price,
}

#[derive(Debug, Clone, Deserialize)]
struct Price {
    output: String,
}

impl Model {
    /// What it can read, in the words most programs use.
    pub fn reads(&self) -> &'static [&'static str] {
        if self.images {
            &["text", "image"]
        } else {
            &["text"]
        }
    }

    pub fn output_price(&self) -> f64 {
        self.price.output.parse().unwrap_or(f64::MAX)
    }

    pub fn is(&self, name: &str) -> bool {
        self.id == name || self.former_id.as_deref() == Some(name)
    }

    /// The group it is shown in.
    pub fn kind(&self) -> &'static str {
        if self.flex {
            return "Ekonomik (daha ucuz, kesilebilir, mesajını tanımadığımız satıcılar görür)";
        }
        if self.free {
            return "Ücretsiz (hakkından düşmez, günlük sınırı var, firma yazdıklarını okuyabilir)";
        }
        match (self.uncensored, self.zero_retention) {
            (true, _) => "Sansürsüz",
            (false, true) => "Saklamayan (firma mesajını saklamadığını bildirir)",
            (false, false) => "Standart (firma mesajını bir süre saklayabilir)",
        }
    }

    /// Whether it may do a part of the work somebody gave to `chosen`: it
    /// must not keep more, and nobody gets an uncensored, a flex or a free one
    /// unasked. Who chose a free one pays for nothing else.
    pub fn may_help(&self, chosen: &Self) -> bool {
        self.id == chosen.id
            || !self.uncensored
                && !self.free
                && !chosen.free
                && (!self.flex || chosen.flex)
                && (self.zero_retention || !chosen.zero_retention)
    }
}

#[derive(Deserialize)]
struct Models {
    data: Vec<Model>,
}

#[derive(Deserialize)]
pub struct Latest {
    /// The server's clock, in milliseconds.
    pub now: i64,
    pub receipt: Option<Receipt>,
}

#[derive(Deserialize)]
pub struct Usage {
    pub limit_micro: i64,
    pub used_micro: i64,
    pub used_today_micro: i64,
    /// Bought credit. Zero for most people.
    #[serde(default)]
    pub balance_micro: i64,
    /// What is left of monthly plans, and when the first of them ends.
    #[serde(default)]
    pub plan_micro: i64,
    #[serde(default)]
    pub plan_ends_on: Option<String>,
    /// The plans that run now, in the order they are used.
    #[serde(default)]
    pub plans: Vec<Plan>,
    /// "2027-01-01"
    pub renews_on: String,
}

#[derive(Deserialize)]
pub struct Plan {
    pub used_micro: i64,
    pub credit_micro: i64,
    pub window_used_micro: i64,
    pub window_limit_micro: i64,
    pub week_used_micro: i64,
    pub week_limit_micro: i64,
}

/// What arrives while a question is answered.
pub enum Piece<'a> {
    Thinking,
    Text(&'a str),
}

/// The usual address, or another one from the environment for trying out.
pub fn address(variable: &str, usual: &str) -> Result<String> {
    let Some(own) = std::env::var(variable).ok().filter(|v| !v.is_empty()) else {
        return Ok(usual.into());
    };
    let own = own.trim_end_matches('/').to_owned();
    let local = ["http://localhost:", "http://127.0.0.1:"];
    if !own.starts_with("https://") && !local.iter().any(|l| own.starts_with(l)) {
        bail!("{variable} https ile başlamalı, yoksa bağlantı korunmaz.");
    }
    Ok(own)
}

impl Api {
    pub fn new(key: &str) -> Result<Self> {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            // An answer that is not 200 still says what is wrong.
            .http_status_as_error(false)
            // Tells this program from the ones before v0.7.0.
            .user_agent("wold")
            // The key must not follow anybody elsewhere.
            .max_redirects(0)
            .build()
            .new_agent();
        Ok(Self {
            agent,
            address: address("WOLD_API_URL", ADDRESS)?,
            key: key.to_owned(),
        })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let mut response = self
            .agent
            .get(format!("{}{path}", self.address))
            .header("authorization", format!("Bearer {}", self.key))
            .call()
            .map_err(|_| unreachable())?;
        if !response.status().is_success() {
            return Err(refusal(response));
        }
        response
            .body_mut()
            .read_json()
            .context("Wold'dan beklenmeyen bir yanıt geldi.")
    }

    /// One question, answered piece by piece.
    pub fn ask(&self, model: &str, question: &str, mut show: impl FnMut(Piece)) -> Result<()> {
        let response = self
            .agent
            .post(format!("{}/v1/chat/completions", self.address))
            .config()
            .timeout_global(None)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(SILENCE))
            .build()
            .header("authorization", format!("Bearer {}", self.key))
            .send_json(json!({
                "model": model, "stream": true, "max_tokens": LONGEST_ANSWER,
                "messages": [
                    { "role": "system", "content": format!("{MANNER}{}.", std::env::consts::OS) },
                    { "role": "user", "content": question },
                ],
            }))
            .map_err(|_| unreachable())?;
        if !response.status().is_success() {
            return Err(refusal(response));
        }
        let cut = "Yanıt yarıda kesildi. Yeniden dene.";
        let mut short = false;
        for line in BufReader::new(response.into_body().into_reader()).lines() {
            let line = line.context(cut)?;
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                if short {
                    bail!("Yanıt çok uzadı, burada kesildi. Soruyu daralt.");
                }
                return Ok(());
            }
            let event: Value = serde_json::from_str(data).context(cut)?;
            if let Some(message) = event["error"]["message"].as_str() {
                bail!("{message}");
            }
            let choice = &event["choices"][0];
            short |= choice["finish_reason"] == "length";
            match choice["delta"]["content"].as_str() {
                Some(text) if !text.is_empty() => show(Piece::Text(text)),
                _ => show(Piece::Thinking),
            }
        }
        bail!("{cut}")
    }

    pub fn usage(&self) -> Result<Usage> {
        self.get("/v1/usage")
    }

    pub fn models(&self) -> Result<Vec<Model>> {
        Ok(self.get::<Models>("/v1/models")?.data)
    }

    /// The last piece of work. Also tells whether the key is good.
    pub fn latest(&self) -> Result<Latest> {
        self.get("/v1/receipt")
    }

    /// Everything since a moment of the server's clock.
    pub fn since(&self, moment: i64) -> Result<Option<Receipt>> {
        let latest: Latest = self.get(&format!("/v1/receipt?since={moment}"))?;
        Ok(latest.receipt)
    }
}

fn unreachable() -> anyhow::Error {
    anyhow!("Wold'a ulaşılamadı. İnternet bağlantını kontrol et.")
}

/// What Wold says is wrong, in its own words.
fn refusal(mut response: ureq::http::Response<ureq::Body>) -> anyhow::Error {
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or_default();
    match body["error"]["message"].as_str() {
        Some(message) => anyhow!("{message}"),
        None => anyhow!("Wold şu an yanıt veremiyor ({status}). Biraz sonra yeniden dene."),
    }
}
