//! One search tool for the agents, over MCP on stdin and stdout. The agent
//! starts it as `wold arama-koprusu`. It takes the key from the settings
//! itself, so the agent never holds it.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use anyhow::{Result, bail};
use serde_json::{Value, json};

use crate::config::{Config, Search};

pub const COMMAND: &str = "arama-koprusu";
pub const TOOL: &str = "web_search";

pub fn run() -> Result<ExitCode> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        if let Some(answer) = answer(&message, search) {
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Read each time, so that a new key counts for open agents too.
fn search(words: &str) -> Result<String> {
    match Config::needed()?.search {
        Some(Search::Own { provider, key }) => provider.search(&key, words),
        _ => bail!("Web araması kapalı. Açmak için: wold arama"),
    }
}

fn answer(message: &Value, search: impl Fn(&str) -> Result<String>) -> Option<Value> {
    // Without a number it is only news.
    let id = message.get("id")?;
    let result = match message["method"].as_str()? {
        "initialize" => json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "wold", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": [{
            "name": TOOL,
            "description": "Search the web for current information. Returns titles, addresses, dates and excerpts. Name the sources you used.",
            "inputSchema": {
                "type": "object",
                "properties": { "query": { "type": "string", "description": "What to search for" } },
                "required": ["query"],
            },
            "annotations": { "readOnlyHint": true, "openWorldHint": true },
        }] }),
        "tools/call" if message["params"]["name"] == TOOL => {
            let words = message["params"]["arguments"]["query"].as_str();
            let found = match words.map(str::trim).filter(|w| !w.is_empty()) {
                Some(words) => search(words),
                None => Err(anyhow::anyhow!("query boş olamaz.")),
            };
            let failed = found.is_err();
            let text = found.unwrap_or_else(|error| format!("{error:#}"));
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => {
            let error = json!({ "code": -32601, "message": "Method not found" });
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_speaks_the_protocol() {
        let ask = |message: Value| answer(&message, |words| Ok(format!("bulundu: {words}")));
        assert!(ask(json!({ "method": "notifications/initialized" })).is_none());
        let unknown = ask(json!({ "id": 1, "method": "server/discover" })).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let call = |arguments: Value| {
            let params = json!({ "name": TOOL, "arguments": arguments });
            ask(json!({ "id": "a", "method": "tools/call", "params": params })).unwrap()
        };
        let good = call(json!({ "query": "bun" }));
        assert_eq!(good["id"], "a");
        assert_eq!(good["result"]["content"][0]["text"], "bulundu: bun");
        assert_eq!(good["result"]["isError"], false);
        assert_eq!(call(json!({}))["result"]["isError"], true);
    }
}
