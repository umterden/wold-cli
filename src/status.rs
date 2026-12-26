//! What is left this month: `wold durum`.

use std::process::ExitCode;

use anyhow::Result;

use crate::api::{Api, Usage};
use crate::config::Config;
use crate::receipt::{table, usd};
use crate::{saving, search, update};

pub fn run() -> Result<ExitCode> {
    let config = Config::needed()?;
    let usage = Api::new(&config.key)?.usage()?;
    let search = search::label(config.search.as_ref());
    println!(
        "{}",
        render(&config.model, &search, saving::label(&config), &usage)
    );
    if update::waits() {
        println!("\n  Yeni sürüm var. Almak için: wold güncelle");
    }
    Ok(ExitCode::SUCCESS)
}

fn render(model: &str, search: &str, saving: &str, usage: &Usage) -> String {
    let left = usage.limit_micro - usage.used_micro;
    let mut rows = vec![
        ("Model", model.to_owned()),
        ("Web araması", search.to_owned()),
        ("Tasarruf modu", saving.to_owned()),
        ("Bugün kullanılan", usd(usage.used_today_micro)),
        ("Bu ay kullanılan", usd(usage.used_micro)),
        ("Bu ayki hakkın", usd(usage.limit_micro)),
        ("Kalan", usd(left)),
        ("Yenileneceği gün", day(&usage.renews_on)),
    ];
    if let Some(ends) = usage.plan_ends_on.as_ref().filter(|_| usage.plan_micro > 0) {
        if let Some(plan) = usage.plans.first() {
            let used = |used, limit| format!("%{} dolu", percent(used, limit));
            rows.push((
                "5 saatlik sınırın",
                used(plan.window_used_micro, plan.window_limit_micro),
            ));
            rows.push((
                "Haftalık sınırın",
                used(plan.week_used_micro, plan.week_limit_micro),
            ));
            rows.push(("Paketinin tamamı", used(plan.used_micro, plan.credit_micro)));
        }
        rows.push(("Paketin bittiği gün", day(ends)));
    }
    if usage.balance_micro > 0 {
        rows.push(("Ayrıca bakiyen", usd(usage.balance_micro)));
    }
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    table("Wold durumun", &rows)
}

/// Never 100 before the limit is reached.
fn percent(used: i64, limit: i64) -> i64 {
    if used >= limit {
        100
    } else {
        (used.max(0) * 100 / limit.max(1)).min(99)
    }
}

/// "2027-01-01" as "1 Ocak"
fn day(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
        "Kasım", "Aralık",
    ];
    let mut parts = date.split('-').skip(1).map(str::parse::<usize>);
    match (parts.next(), parts.next()) {
        (Some(Ok(month @ 1..=12)), Some(Ok(day))) => format!("{day} {}", MONTHS[month - 1]),
        _ => date.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Plan;

    #[test]
    fn nothing_left_is_zero() {
        let mut usage = Usage {
            limit_micro: 5_000_000,
            used_micro: 5_000_100,
            used_today_micro: 0,
            balance_micro: 0,
            plan_micro: 0,
            plan_ends_on: None,
            plans: Vec::new(),
            renews_on: "2027-01-01".into(),
        };
        let text = render("glm-5.3", "kapalı", "açık", &usage);
        assert!(
            text.contains("Kalan ...") && text.contains(" $0,00\n"),
            "{text}"
        );
        assert!(text.ends_with(" 1 Ocak"), "{text}");
        usage.balance_micro = 2_500_000;
        let text = render("glm-5.3", "kapalı", "açık", &usage);
        assert!(text.ends_with(" $2,5000"), "{text}");
        usage.balance_micro = 0;
        usage.plan_micro = 6_000_000;
        usage.plan_ends_on = Some("2027-01-24".into());
        usage.plans = vec![Plan {
            used_micro: 1_500_000,
            credit_micro: 6_000_000,
            window_used_micro: 420_000,
            window_limit_micro: 1_200_000,
            week_used_micro: 3_000_100,
            week_limit_micro: 3_000_000,
        }];
        let text = render("glm-5.3", "kapalı", "açık", &usage);
        assert!(text.contains(" %25 dolu\n"), "{text}");
        assert!(!text.contains("$6,"), "{text}");
        assert!(text.contains(" %35 dolu\n"), "{text}");
        assert!(text.contains(" %100 dolu\n"), "{text}");
        assert!(text.ends_with(" 24 Ocak"), "{text}");
        assert_eq!(day("yarın"), "yarın");
    }
}
