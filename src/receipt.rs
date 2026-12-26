//! A receipt on the terminal.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Receipt {
    pub running: bool,
    pub charge_micro: i64,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub failed: i64,
    pub hidden: i64,
    pub models: Vec<Used>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Used {
    pub id: String,
    pub requests: i64,
    pub charge_micro: i64,
}

pub fn render(title: &str, receipt: &Receipt) -> String {
    let mut rows: Vec<(String, String)> = receipt
        .models
        .iter()
        .map(|m| {
            (
                format!("{} × {}", m.id, whole(m.requests)),
                usd(m.charge_micro),
            )
        })
        .collect();
    let mut row = |name: &str, value: String| rows.push((name.into(), value));
    row("Okunan token", whole(receipt.input_tokens));
    if receipt.cached_input_tokens > 0 {
        row(
            "Bunun önbellekten geleni",
            whole(receipt.cached_input_tokens),
        );
    }
    row("Yazılan token", whole(receipt.output_tokens));
    if receipt.failed > 0 {
        row("Tamamlanamayan istek", whole(receipt.failed));
    }
    row("Saklanan gizli bilgi", whole(receipt.hidden));
    let total = if receipt.running {
        "Toplam (sürüyor)"
    } else {
        "Toplam"
    };
    row(total, usd(receipt.charge_micro));
    table(title, &rows)
}

/// Names on the left, values on the right.
pub fn table(title: &str, rows: &[(String, String)]) -> String {
    let width = |text: &str| text.chars().count();
    let left = rows.iter().map(|(name, _)| width(name)).max().unwrap_or(0);
    let right = rows
        .iter()
        .map(|(_, value)| width(value))
        .max()
        .unwrap_or(0);
    let mut text = format!("  {title}\n  {}", "─".repeat(left + right + 5));
    for (name, value) in rows {
        let dots = ".".repeat(left - width(name) + 3);
        text.push_str(&format!("\n  {name} {dots} {value:>right$}"));
    }
    text
}

/// "1.840.000"
fn whole(value: i64) -> String {
    let digits = value.max(0).to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

/// Four decimals, like the Console shows a request.
pub fn usd(micro: i64) -> String {
    match micro {
        ..=0 => "$0,00".into(),
        1..100 => "<$0,0001".into(),
        _ => {
            let rounded = (micro + 50) / 100;
            format!("${},{:04}", whole(rounded / 10_000), rounded % 10_000)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receipt_lines_up() {
        let receipt = Receipt {
            running: false,
            charge_micro: 1_052_349,
            input_tokens: 1_840_000,
            cached_input_tokens: 0,
            output_tokens: 920,
            failed: 0,
            hidden: 2,
            models: vec![Used {
                id: "deepseek-v4.1-flash".into(),
                requests: 41,
                charge_micro: 1_052_349,
            }],
        };
        let text = render("Bu oturumun fişi", &receipt);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert!(lines[2].ends_with("1.840.000"), "{text}");
        assert!(text.ends_with("$1,0523"), "{text}");
        assert!(!text.contains("önbellek"));
        let widths: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{text}");
    }

    #[test]
    fn small_amounts_are_not_hidden() {
        assert_eq!(usd(0), "$0,00");
        assert_eq!(usd(99), "<$0,0001");
        assert_eq!(usd(3_800), "$0,0038");
        assert_eq!(usd(12_345_000_000), "$12.345,0000");
    }
}
