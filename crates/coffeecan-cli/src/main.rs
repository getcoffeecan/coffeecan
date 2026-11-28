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
            path.split_once("zoneinfo/").map(|(_, zone)| zone.to_string())
        })
        .unwrap_or_else(|| "Etc/UTC".into())
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn current_or(arg: Option<&String>) -> Result<String, String> {
    match arg {
        Some(id) => Ok(id.clone()),
        None => auth::load_json(CURRENT)
            .ok()
            .and_then(|v| v["id"].as_str().map(str::to_string))
            .ok_or_else(|| "no current spreadsheet; run `coffeecan create` or `coffeecan use <id>`".to_string()),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let engine = || Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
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
            println!("created \"{}\" ({}, {})\n{}", made.name, options.view_currency, options.time_zone, made.url);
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
                layout.schema_version.map_or("missing".to_string(), |v| v.to_string()),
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
                    println!("  {:<3} {}", coffeecan::layout::column_letters(column.index), column.key);
                }
            }
            Ok(())
        }
        _ => {
            print!("{USAGE}");
            Ok(())
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(message) = run(&args) {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}
