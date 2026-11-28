//! Developer tool: runs the Coffee Can core against a real spreadsheet.

mod auth;

use coffeecan::transport::UreqTransport;
use coffeecan::{CreateOptions, Engine};
use serde_json::json;
use std::sync::Arc;

const USAGE: &str = "\
usage: coffeecan <command>

  auth                         sign in to Google (needs ~/.config/coffee-can/credentials.json)
  create [--title T] [--currency CCC] [--time-zone ZONE]
                               create a new spreadsheet and remember it as current
  find                         list Coffee Can spreadsheets this client can open
  use <spreadsheet-id>         make a spreadsheet current
  layout [spreadsheet-id]      show where tabs and columns are, by metadata
  show [spreadsheet-id] [--refresh]
                               sync and print the portfolio; --refresh forces fresh quotes
";

const CURRENT: &str = "current-sheet.json";

/// The system time zone as an IANA name, read from the /etc/localtime link.
fn system_time_zone() -> String {
    std::env::var("TZ")
        .ok()
        .filter(|tz| tz.contains('/'))
        .or_else(|| {
            let link = std::fs::read_link("/etc/localtime").ok()?;
            let path = link.to_string_lossy().into_owned();
            path.split_once("zoneinfo/")
                .map(|(_, zone)| zone.to_string())
        })
        .unwrap_or_else(|| "Etc/UTC".into())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn current_or(arg: Option<&String>) -> Result<String, String> {
    match arg {
        Some(id) => Ok(id.clone()),
        None => auth::load_json(CURRENT)
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_string))
            .ok_or_else(|| {
                "no current spreadsheet; run `coffeecan create` or `coffeecan use <id>`".to_string()
            }),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let engine = || {
        Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens))
            .with_cache_dir(auth::config_path("cache"))
    };
    let fail = |e: coffeecan::Error| e.to_string();
    match args.first().map(String::as_str) {
        Some("auth") => auth::sign_in(),
        Some("create") => {
            let options = CreateOptions {
                title: flag(args, "--title").unwrap_or_else(|| "Coffee Can (dev)".into()),
                view_currency: flag(args, "--currency").unwrap_or_else(|| "USD".into()),
                time_zone: flag(args, "--time-zone").unwrap_or_else(system_time_zone),
                app_version: format!("cli {}", env!("CARGO_PKG_VERSION")),
            };
            let made = engine().create_spreadsheet(&options).map_err(fail)?;
            auth::save_json(CURRENT, &json!({"id": made.id, "url": made.url}))?;
            println!(
                "created \"{}\" ({}, {})\n{}",
                made.name, options.view_currency, options.time_zone, made.url
            );
            Ok(())
        }
        Some("find") => {
            let found = engine().find_spreadsheets().map_err(fail)?;
            if found.is_empty() {
                println!("no Coffee Can spreadsheets found");
            }
            for sheet in found {
                println!("{}  {}\n    {}", sheet.id, sheet.name, sheet.url);
            }
            Ok(())
        }
        Some("use") => {
            let id = args.get(1).ok_or("usage: coffeecan use <spreadsheet-id>")?;
            engine().read_layout(id).map_err(fail)?;
            auth::save_json(CURRENT, &json!({"id": id}))?;
            println!("current spreadsheet is now {id}");
            Ok(())
        }
        Some("layout") => {
            let id = current_or(args.get(1))?;
            let layout = engine().read_layout(&id).map_err(fail)?;
            println!(
                "\"{}\"  time zone {}  locale {}  schema {}",
                layout.title,
                layout.time_zone,
                layout.locale,
                layout
                    .schema_version
                    .map_or("missing".to_string(), |v| v.to_string()),
            );
            for tab in &layout.tabs {
                println!(
                    "\n[{}] tab \"{}\" (sheet id {}, {} x {})",
                    tab.key.as_deref().unwrap_or("not ours"),
                    tab.title,
                    tab.sheet_id,
                    tab.row_count,
                    tab.column_count,
                );
                for column in &tab.columns {
                    println!(
                        "  {:<3} {}",
                        coffeecan::layout::column_letters(column.index),
                        column.key
                    );
                }
            }
            Ok(())
        }
        Some("show") => {
            let id = current_or(args.iter().skip(1).find(|a| !a.starts_with("--")))?;
            let force = args.iter().any(|a| a == "--refresh");
            let synced = engine().sync(&id, force).map_err(fail)?;
            print_synced(&synced);
            Ok(())
        }
        _ => {
            print!("{USAGE}");
            Ok(())
        }
    }
}

fn money(amount: Option<f64>) -> String {
    let Some(amount) = amount else {
        return "-".to_string();
    };
    let whole = format!("{:.0}", amount.abs());
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{}{grouped}", if amount < 0.0 { "-" } else { "" })
}

fn percent(value: Option<f64>) -> String {
    value.map_or("-".to_string(), |v| format!("{v:+.2}%"))
}

fn print_lines(title: &str, lines: &[coffeecan::Line]) {
    println!(
        "\n{:<28} {:>12} {:>12} {:>9} {:>10} {:>8}",
        title, "value", "gain", "gain %", "day", "day %"
    );
    for line in lines {
        let label = if line.label.is_empty() {
            "(none)"
        } else {
            &line.label
        };
        println!(
            "{:<28} {:>12} {:>12} {:>9} {:>10} {:>8}{}",
            label,
            money(Some(line.value)),
            money(line.gain),
            percent(line.gain_pct),
            money(line.day_change),
            percent(line.day_change_pct),
            if line.day_change_partial {
                "  (partial)"
            } else {
                ""
            },
        );
    }
}

fn print_synced(synced: &coffeecan::Synced) {
    let view = &synced.view;
    println!(
        "net worth {} {}   assets {}   debts {}   gain {} ({})   day {} ({}){}",
        money(Some(view.total.value)),
        view.view_currency,
        money(Some(view.assets)),
        money(Some(view.debts)),
        money(view.total.gain),
        percent(view.total.gain_pct),
        money(view.total.day_change),
        percent(view.total.day_change_pct),
        if view.total.day_change_partial {
            " partial"
        } else {
            ""
        },
    );
    print_lines("by asset type", &view.by_type);
    print_lines("by subtype", &view.by_subtype);
    print_lines("by theme", &view.by_theme);

    println!(
        "\n{:<8} {:<12} {:<26} {:<8} {:>10} {:>12} {:<4} {:>12} {:>12} {:>10}  as of",
        "id", "key", "name", "source", "quantity", "price", "ccy", "value", "gain", "day"
    );
    for h in &view.holdings {
        println!(
            "{:<8} {:<12} {:<26} {:<8} {:>10} {:>12} {:<4} {:>12} {:>12} {:>10}  {}{}",
            h.id,
            h.key,
            h.name.chars().take(26).collect::<String>(),
            h.price_source.as_deref().unwrap_or("none"),
            h.quantity,
            h.price.map_or("-".to_string(), |p| format!("{p:.2}")),
            h.price_currency,
            money(h.value.map(|v| if h.debt { -v } else { v })),
            money(h.gain),
            money(h.day_change),
            h.as_of.as_deref().unwrap_or(""),
            h.problem
                .as_ref()
                .map_or(String::new(), |p| format!("  ! {p}")),
        );
    }
    println!(
        "\n{} unvalued; quotes {}; {} repairs; {} notices",
        view.unvalued,
        if synced.nudged {
            "refreshed by a write"
        } else {
            "as read"
        },
        synced.repairs.len(),
        synced.notices.len()
    );
    for repair in &synced.repairs {
        println!("  repair: {repair:?}");
    }
    for notice in &synced.notices {
        println!("  notice: {notice:?}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(message) = run(&args) {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
