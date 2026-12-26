//! The companies that can search the web with the person's own key.

use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api;

/// Enough to choose from. Every result costs the model tokens.
const RESULTS: usize = 6;
const EXCERPT: usize = 1_500;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Exa,
    Tavily,
    Brave,
    Perplexity,
    Firecrawl,
    Linkup,
    Parallel,
}

impl Provider {
    pub const ALL: [Self; 7] = [
        Self::Exa,
        Self::Tavily,
        Self::Brave,
        Self::Perplexity,
        Self::Firecrawl,
        Self::Linkup,
        Self::Parallel,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Exa => "Exa",
            Self::Tavily => "Tavily",
            Self::Brave => "Brave",
            Self::Perplexity => "Perplexity",
            Self::Firecrawl => "Firecrawl",
            Self::Linkup => "Linkup",
            Self::Parallel => "Parallel",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(name))
    }

    /// Where the person finds their key.
    pub fn keys(self) -> &'static str {
        match self {
            Self::Exa => "https://dashboard.exa.ai/api-keys",
            Self::Tavily => "https://app.tavily.com/home",
            Self::Brave => "https://api-dashboard.search.brave.com/app/keys",
            Self::Perplexity => "https://console.perplexity.ai",
            Self::Firecrawl => "https://www.firecrawl.dev/app/api-keys",
            Self::Linkup => "https://app.linkup.so/api-keys",
            Self::Parallel => "https://platform.parallel.ai",
        }
    }

    fn request(self, words: &str) -> (&'static str, &'static str, Value) {
        match self {
            Self::Exa => (
                "https://api.exa.ai",
                "/search",
                json!({ "query": words, "numResults": RESULTS, "contents": { "highlights": true } }),
            ),
            Self::Tavily => (
                "https://api.tavily.com",
                "/search",
                json!({ "query": words, "max_results": RESULTS }),
            ),
            Self::Brave => (
                "https://api.search.brave.com",
                "/res/v1/web/search",
                json!({ "q": words, "count": RESULTS, "text_decorations": false }),
            ),
            Self::Perplexity => (
                "https://api.perplexity.ai",
                "/search",
                json!({ "query": words, "max_results": RESULTS, "max_tokens_per_page": 400 }),
            ),
            Self::Firecrawl => (
                "https://api.firecrawl.dev",
                "/v2/search",
                json!({ "query": words, "limit": RESULTS }),
            ),
            Self::Linkup => (
                "https://api.linkup.so",
                "/v1/search",
                json!({ "q": words, "depth": "fast", "outputType": "searchResults", "maxResults": RESULTS }),
            ),
            Self::Parallel => (
                "https://api.parallel.ai",
                "/v1/search",
                json!({ "search_queries": [words], "mode": "fast", "max_chars_total": RESULTS * EXCERPT }),
            ),
        }
    }

    /// What was found, as text for the model.
    pub fn search(self, key: &str, words: &str) -> Result<String> {
        let (host, path, body) = self.request(words);
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            // The key must not follow anybody elsewhere.
            .max_redirects(0)
            .build()
            .new_agent();
        let request = agent.post(format!("{}{path}", api::address("WOLD_SEARCH_URL", host)?));
        let request = match self {
            Self::Exa | Self::Parallel => request.header("x-api-key", key),
            Self::Brave => request.header("X-Subscription-Token", key),
            _ => request.header("Authorization", format!("Bearer {key}")),
        };
        let name = self.name();
        let mut answer = request
            .send_json(body)
            .map_err(|_| anyhow!("{name} ile bağlantı kurulamadı."))?;
        match (answer.status().as_u16(), self) {
            (200, _) => {}
            // Brave calls a bad key a malformed request.
            (401 | 403, _) | (422, Self::Brave) => bail!("{name} bu anahtarı kabul etmedi."),
            (402 | 429 | 432 | 433, _) => {
                bail!("{name} şu an aramıyor: hakkın bitmiş ya da çok sık aranmış olabilir.")
            }
            (status, _) => bail!("{name} aramayı yapamadı (hata {status})."),
        }
        let found: Value = answer
            .body_mut()
            .read_json()
            .map_err(|_| anyhow!("{name} anlaşılmayan bir cevap verdi."))?;
        read(&found).ok_or_else(|| anyhow!("{name} anlaşılmayan bir cevap verdi."))
    }
}

/// The companies differ in little more than the names of the fields.
fn read(found: &Value) -> Option<String> {
    let list = ["/results", "/web/results", "/data/web"]
        .iter()
        .find_map(|place| found.pointer(place)?.as_array());
    let Some(list) = list else {
        // Brave and Firecrawl leave the list out when there is nothing.
        return found.is_object().then(|| "Sonuç bulunamadı.".into());
    };
    let results: Vec<String> = list.iter().take(RESULTS).filter_map(result).collect();
    Some(if results.is_empty() {
        "Sonuç bulunamadı.".into()
    } else {
        results.join("\n\n")
    })
}

fn result(result: &Value) -> Option<String> {
    let first = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| result[n].as_str().filter(|t| !t.is_empty()))
    };
    let mut text = first(&["title", "name"]).unwrap_or("Başlıksız").to_owned();
    text.push('\n');
    text.push_str(first(&["url"])?);
    let dates = [
        "publishedDate",
        "published_date",
        "publish_date",
        "page_age",
        "date",
    ];
    if let Some(date) = first(&dates) {
        text.push('\n');
        text.push_str(date);
    }
    let excerpts: Vec<&str> = [
        "highlights",
        "content",
        "description",
        "extra_snippets",
        "snippet",
        "excerpts",
    ]
    .iter()
    .flat_map(|name| match &result[name] {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    })
    .collect();
    text.push('\n');
    text.extend(excerpts.join("\n").chars().take(EXCERPT));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_company_is_understood() {
        // As their own documents show it, December 2026.
        let answers = [
            json!({ "results": [{ "title": "Başlık", "url": "https://a.example", "publishedDate": "2026-12-18", "highlights": ["metin"] }] }),
            json!({ "results": [{ "title": "Başlık", "url": "https://a.example", "content": "metin", "score": 0.8 }] }),
            json!({ "web": { "results": [{ "title": "Başlık", "url": "https://a.example", "description": "metin", "extra_snippets": ["dahası"] }] } }),
            json!({ "results": [{ "title": "Başlık", "url": "https://a.example", "snippet": "metin", "date": "2026-11-16" }] }),
            json!({ "success": true, "data": { "web": [{ "title": "Başlık", "url": "https://a.example", "description": "metin" }] } }),
            json!({ "results": [{ "type": "text", "name": "Başlık", "url": "https://a.example", "content": "metin" }] }),
            json!({ "results": [{ "title": "Başlık", "url": "https://a.example", "publish_date": null, "excerpts": ["metin"] }] }),
        ];
        for answer in answers {
            let text = read(&answer).unwrap();
            assert!(text.starts_with("Başlık\nhttps://a.example\n"), "{text}");
            assert!(text.contains("metin"), "{text}");
        }
        let nothing = json!({ "results": [] });
        assert_eq!(read(&nothing).unwrap(), "Sonuç bulunamadı.");
        assert!(read(&json!("bozuk")).is_none());
    }

    #[test]
    fn a_long_page_is_cut() {
        let long =
            json!({ "results": [{ "url": "https://a.example", "content": "ş".repeat(9_000) }] });
        assert!(read(&long).unwrap().chars().count() < EXCERPT + 60);
    }
}
