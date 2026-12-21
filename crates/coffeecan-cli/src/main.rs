//! Developer tool: runs the Coffee Can core against a real spreadsheet.

mod auth;

use coffeecan::transport::UreqTransport;
use coffeecan::{
    BondTerms, CreateOptions, Engine, HoldingPatch, LotPatch, NewHolding, NewLot, PriceInput,
};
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
  check SYMBOL                 ask Google about a symbol without adding it
  add KEY [type=T] [subtype=S] [theme=X] [name=N] [currency=CCC] [debt=true]
          [manual=PRICE | formula==FORMULA] [yield=PCT] [income=AMOUNT] [dividend=PER_SHARE] [months=3,6,9,12]
          [lot=QTY[,YYYY-MM-DD[,COST[,ACCOUNT[,OWNER]]]]]...
                               add a holding (a ticker unless manual= or formula= is given)
  set HOLDING-ID field=value...
                               change a holding: key, name, type, subtype, theme, currency,
                               debt, manual, formula, ticker=true, yield, income, dividend, months, taxed, investable (false leaves it out of targets), commitment (a private fund), contract (the price of a property under construction),
                               counts (what a fund is made of: US stocks 55%; Bonds 20%),
                               secured (the key of what secures a debt; empty clears),
                               notes (kept with the holding; empty clears)
  rm HOLDING-ID [--history]    delete a holding and its lots; --history also takes its rows out of the log
  add-lot HOLDING-ID QTY [YYYY-MM-DD] [COST] [ACCOUNT] [OWNER] [fee]
  set-lot LOT-ID [quantity=Q] [date=YYYY-MM-DD] [cost=C] [account=A] [owner=O] [planned=true|false]
                               [pieces=COUNT,WEIGHT,UNIT,KARAT] [note=TEXT]
                               (an empty value clears date, cost, account or owner)
  rm-lot LOT-ID
  accounts                     list accounts with their owner, tax treatment and value
  add-account NAME [owner=O] [tax=T]
                               add an account (tax defaults to Taxable)
  set-account ACCOUNT-ID [name=N] [owner=O] [tax=T]
  rm-account ACCOUNT-ID        delete an account that holds nothing
  currency CCC                 change the view currency
  review [tick HOLDING-ID...]  print what is due for review; tick marks holdings as still right
  sell HOLDING-ID YYYY-MM-DD LOT-ID QUANTITY PROCEEDS
                               record the sale of a lot, or part of one
  closed [SEARCH]              print what has been sold, with returns
  pay HOLDING-ID YYYY-MM-DD AMOUNT [KIND]
                               record a payment received from a holding
  unpay HOLDING-ID YYYY-MM-DD AMOUNT
                               take a recorded payment out again
  plans [starter NAME]         print the target allocations; starter adds one from asset types
  plans add NAME GROUP=TARGET,BAND,INCLUDES...   (INCLUDES as in the sheet: type: A; subtype: B)
                               add a plan with the groups given
  tax [status=single|joint|head] [earned=N] [spouse=N] [foreign=true|false]
      [spouse-foreign=true|false] [short=N] [long=N] [deduction=N]
                               save the figures given, then print the tax estimate
  history                      log today's snapshot if needed and print the history
  mcp [percentages]            serve the current sheet to an AI assistant over stdin and stdout (development)
  export FILE.csv|FILE.xlsx [positions|lots|transactions|income] [owner=NAME]... [account=NAME]...
                               write the current sheet's tables to a file (a kind as CSV, or all four as XLSX)
  import FILE [account=NAME] [sheet=ID] [kind=holdings|balance] [header=N|none] [dayfirst=true|false] [holding=SYMBOL]
         [FIELD=COLUMN]...     read a bank's or broker's CSV and say what taking it would change. Changes nothing.
                               Without account= only the file is read. COLUMN is a heading or a number from 1;
                               FIELD is symbol, name, quantity, cost, unitcost, bought, price, value, currency,
                               type, note, date or balance. With account=, sheet= names the spreadsheet (the
                               current one otherwise), which is read and not written to.
  explain-day SPREADSHEET-ID [YYYY-MM-DD]
                               why a day of the history reads as it does: without a date, the days
                               net worth moved most; with one, what each holding added that day,
                               the day before and the day after. Reads only; keeps nothing.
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
        // One holding of a profile, by the profile's name and the holding's key: what its income is estimated from
        // and the payments recorded for it. Reads only (Engine::look): nothing is repaired, logged or written.
        Some("peek") => {
            let (Some(profile), Some(key)) = (args.get(1), args.get(2)) else {
                return Err("usage: coffeecan peek PROFILE-NAME HOLDING-KEY".into());
            };
            let found = engine().find_spreadsheets().map_err(fail)?;
            let sheet = found
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(profile))
                .ok_or("no profile of that name")?;
            let view = engine().look(&sheet.id).map_err(fail)?;
            for h in view
                .holdings
                .iter()
                .filter(|h| h.key.to_lowercase().contains(&key.to_lowercase()))
            {
                println!(
                    "{}  {} / {}  source {:?}  quantity {}  price {:?}",
                    h.key, h.asset_type, h.subtype, h.price_source, h.quantity, h.price
                );
                println!(
                    "  dividend {:?}  yield {:?}  monthly {:?}  months {:?}  bond {}",
                    h.dividend,
                    h.yield_pct,
                    h.income_monthly,
                    h.pay_months,
                    h.bond.is_some()
                );
                for d in &h.distributions {
                    println!("  {}  {:>10.2}  {}  [{}]", d.date, d.amount, d.kind, d.note);
                }
            }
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
        Some("check") => {
            let input = args.get(1).ok_or("usage: coffeecan check SYMBOL")?;
            let check = engine()
                .check_symbol(&current_or(None)?, input)
                .map_err(fail)?;
            println!(
                "{}: {:?}\n  name: {}\n  price: {} {}{}",
                check.symbol,
                check.status,
                check.name.as_deref().unwrap_or("-"),
                check.price.map_or("-".to_string(), |p| format!("{p:.4}")),
                check.currency.as_deref().unwrap_or(""),
                check
                    .message
                    .map_or(String::new(), |m| format!("\n  Google says: {m}")),
            );
            Ok(())
        }
        Some("add") => {
            let key = args
                .get(1)
                .ok_or("usage: coffeecan add KEY [field=value]...")?;
            let fields = fields(&args[2..])?;
            let get = |name: &str| {
                fields
                    .iter()
                    .rev()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            };
            let bond = bond_terms(&get)?;
            let holding = NewHolding {
                notes: get("notes").unwrap_or_default(),
                secured_by: get("secured"),
                key: key.clone(),
                name: get("name"),
                asset_type: get("type").unwrap_or_default(),
                subtype: get("subtype").unwrap_or_default(),
                theme: get("theme").unwrap_or_default(),
                debt: get("debt").is_some_and(|v| v == "true"),
                not_investable: get("investable").is_some_and(|v| v == "false"),
                commitment: get("commitment").map(|v| number(&v)).transpose()?,
                contract_price: get("contract").map(|v| number(&v)).transpose()?,
                counts_as: get("counts")
                    .map(|v| coffeecan::allocation::parse_counts(&v))
                    .unwrap_or_default(),
                currency: get("currency"),
                price: price_input(get("manual"), get("formula"))?.unwrap_or(if bond.is_some() {
                    PriceInput::Estimated
                } else {
                    PriceInput::Ticker
                }),
                yield_pct: get("yield").map(|v| number(&v)).transpose()?,
                income_monthly: get("income").map(|v| number(&v)).transpose()?,
                dividend: get("dividend").map(|v| number(&v)).transpose()?,
                pay_months: get("months")
                    .map(|v| coffeecan::model::parse_months(&v))
                    .unwrap_or_default(),
                tax_kind: get("taxed"),
                bond,
            };
            let lots = fields
                .iter()
                .filter(|(k, _)| k == "lot")
                .map(|(_, v)| {
                    let parts: Vec<&str> = v.split(',').collect();
                    Ok(NewLot {
                        pieces: None,
                        note: None,
                        // A lot dated ahead is a payment still to be made.
                        planned: ahead(parts.get(1).copied()),
                        fee: false,
                        quantity: number(parts[0])?,
                        purchase_date: parts
                            .get(1)
                            .filter(|d| !d.is_empty())
                            .map(|d| d.to_string()),
                        cost_basis: parts
                            .get(2)
                            .filter(|c| !c.is_empty())
                            .map(|c| number(c))
                            .transpose()?,
                        account: parts
                            .get(3)
                            .filter(|a| !a.is_empty())
                            .map(|a| a.to_string()),
                        owner: parts
                            .get(4)
                            .filter(|o| !o.is_empty())
                            .map(|o| o.to_string()),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            let (id, synced) = engine()
                .add_holding(&current_or(None)?, &holding, &lots)
                .map_err(fail)?;
            println!("added {id}");
            print_brief(&synced);
            Ok(())
        }
        Some("set") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan set HOLDING-ID field=value...")?;
            let fields = fields(&args[2..])?;
            let get = |name: &str| {
                fields
                    .iter()
                    .rev()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            };
            let optional = |name: &str| -> Result<Option<Option<f64>>, String> {
                get(name)
                    .map(|v| {
                        if v.is_empty() {
                            Ok(None)
                        } else {
                            number(&v).map(Some)
                        }
                    })
                    .transpose()
            };
            let ticker = get("ticker")
                .filter(|v| v == "true")
                .map(|_| PriceInput::Ticker);
            let patch = HoldingPatch {
                notes: get("notes"),
                key: get("key"),
                name: get("name"),
                asset_type: get("type"),
                subtype: get("subtype"),
                theme: get("theme"),
                debt: get("debt").map(|v| v == "true"),
                not_investable: get("investable").map(|v| v == "false"),
                commitment: optional("commitment")?,
                contract_price: optional("contract")?,
                counts_as: get("counts").map(|v| coffeecan::allocation::parse_counts(&v)),
                currency: get("currency"),
                price: price_input(get("manual"), get("formula"))?.or(ticker),
                yield_pct: optional("yield")?,
                income_monthly: optional("income")?,
                dividend: optional("dividend")?,
                pay_months: get("months").map(|v| coffeecan::model::parse_months(&v)),
                tax_kind: get("taxed"),
                bond: bond_terms(&get)?.map(Some),
                secured_by: get("secured"),
            };
            print_brief(
                &engine()
                    .update_holding(&current_or(None)?, id, &patch)
                    .map_err(fail)?,
            );
            Ok(())
        }
        // Who the current sheet is shared with: `sharing`, `share EMAIL viewer|editor [NOTE]`, `unshare EMAIL`.
        Some(word @ ("sharing" | "share" | "unshare")) => {
            use coffeecan::sharing::ShareRole;
            let sheet = current_or(None)?;
            let now = match word {
                "share" => {
                    let email = args
                        .get(1)
                        .ok_or("usage: coffeecan share EMAIL viewer|editor [NOTE]")?;
                    let role = match args.get(2).map(String::as_str) {
                        Some("editor") => ShareRole::Editor,
                        _ => ShareRole::Viewer,
                    };
                    let note = args.get(3).cloned().unwrap_or_default();
                    engine().share(&sheet, email, role, &note)
                }
                "unshare" => {
                    let email = args.get(1).ok_or("usage: coffeecan unshare EMAIL")?;
                    let listed = engine().sharing(&sheet).map_err(fail)?;
                    let entry = listed
                        .people
                        .iter()
                        .find(|p| p.email.eq_ignore_ascii_case(email))
                        .ok_or("it is not shared with that address")?;
                    engine().unshare(&sheet, &entry.id)
                }
                _ => engine().sharing(&sheet),
            }
            .map_err(fail)?;
            println!("may share: {}", now.can_share);
            for p in &now.people {
                println!(
                    "  {:?}  {}  {}{}",
                    p.role,
                    if p.email.is_empty() { "-" } else { &p.email },
                    p.name,
                    if p.me { "  (you)" } else { "" }
                );
            }
            Ok(())
        }
        Some("rm") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan rm HOLDING-ID [--history]")?;
            let sheet = current_or(None)?;
            let done = if args.iter().any(|a| a == "--history") {
                engine().delete_holding_and_history(&sheet, id)
            } else {
                engine().delete_holding(&sheet, id)
            };
            print_brief(&done.map_err(fail)?);
            Ok(())
        }
        Some("add-lot") => {
            let usage =
                "usage: coffeecan add-lot HOLDING-ID QTY [YYYY-MM-DD] [COST] [ACCOUNT] [OWNER] [fee]";
            let lot = NewLot {
                pieces: None,
                note: None,
                planned: ahead(args.get(3).map(String::as_str)),
                // A cost on top of the price of a property under construction.
                fee: args.get(7).is_some_and(|word| word == "fee"),
                quantity: number(args.get(2).ok_or(usage)?)?,
                purchase_date: args.get(3).filter(|d| !d.is_empty()).cloned(),
                cost_basis: args
                    .get(4)
                    .filter(|c| !c.is_empty())
                    .map(|c| number(c))
                    .transpose()?,
                account: args.get(5).filter(|a| !a.is_empty()).cloned(),
                owner: args.get(6).filter(|o| !o.is_empty()).cloned(),
            };
            let (id, synced) = engine()
                .add_lot(&current_or(None)?, args.get(1).ok_or(usage)?, &lot)
                .map_err(fail)?;
            println!("added {id}");
            print_brief(&synced);
            Ok(())
        }
        Some("set-lot") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan set-lot LOT-ID field=value...")?;
            let fields = fields(&args[2..])?;
            let get = |name: &str| {
                fields
                    .iter()
                    .rev()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            };
            let patch = LotPatch {
                planned: get("planned").map(|v| v == "true"),
                quantity: get("quantity").map(|v| number(&v)).transpose()?,
                purchase_date: get("date").map(|v| Some(v).filter(|v| !v.is_empty())),
                cost_basis: get("cost")
                    .map(|v| {
                        if v.is_empty() {
                            Ok(None)
                        } else {
                            number(&v).map(Some)
                        }
                    })
                    .transpose()?,
                account: get("account"),
                owner: get("owner"),
                // pieces=COUNT,WEIGHT,UNIT,KARAT; an empty value clears it.
                pieces: get("pieces")
                    .map(|v| {
                        if v.is_empty() {
                            return Ok(None);
                        }
                        let parts: Vec<&str> = v.split(',').collect();
                        if parts.len() != 4 {
                            return Err("pieces=COUNT,WEIGHT,UNIT,KARAT".to_string());
                        }
                        Ok(Some(coffeecan::Pieces {
                            count: number(parts[0])?,
                            weight: number(parts[1])?,
                            unit: parts[2].to_string(),
                            karat: number(parts[3])?,
                        }))
                    })
                    .transpose()?,
                note: get("note"),
            };
            print_brief(
                &engine()
                    .update_lot(&current_or(None)?, id, &patch)
                    .map_err(fail)?,
            );
            Ok(())
        }
        Some("rm-lot") => {
            let id = args.get(1).ok_or("usage: coffeecan rm-lot LOT-ID")?;
            print_brief(&engine().delete_lot(&current_or(None)?, id).map_err(fail)?);
            Ok(())
        }
        Some("accounts") => {
            let synced = engine().sync(&current_or(None)?, false).map_err(fail)?;
            print_accounts(&synced.view);
            Ok(())
        }
        Some("add-account") => {
            let name = args
                .get(1)
                .ok_or("usage: coffeecan add-account NAME [owner=O] [tax=T]")?;
            let fields = fields(&args[2..])?;
            let get = |key: &str| {
                fields
                    .iter()
                    .rev()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let account = coffeecan::NewAccount {
                name: name.clone(),
                owner: get("owner").unwrap_or_default(),
                tax_treatment: get("tax").unwrap_or_default(),
            };
            let (id, synced) = engine()
                .add_account(&current_or(None)?, &account)
                .map_err(fail)?;
            println!("added {id}");
            print_accounts(&synced.view);
            Ok(())
        }
        Some("set-account") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan set-account ACCOUNT-ID [name=N] [owner=O] [tax=T]")?;
            let fields = fields(&args[2..])?;
            let get = |key: &str| {
                fields
                    .iter()
                    .rev()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let patch = coffeecan::AccountPatch {
                name: get("name"),
                owner: get("owner"),
                tax_treatment: get("tax"),
            };
            let synced = engine()
                .update_account(&current_or(None)?, id, &patch)
                .map_err(fail)?;
            print_accounts(&synced.view);
            Ok(())
        }
        Some("rm-account") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan rm-account ACCOUNT-ID")?;
            let synced = engine()
                .delete_account(&current_or(None)?, id)
                .map_err(fail)?;
            print_accounts(&synced.view);
            Ok(())
        }
        Some("currency") => {
            let code = args.get(1).ok_or("usage: coffeecan currency CCC")?;
            print_brief(
                &engine()
                    .set_view_currency(&current_or(None)?, code)
                    .map_err(fail)?,
            );
            Ok(())
        }
        Some("review") => {
            // `review tick HOLDING-ID...` marks holdings as still right first.
            let sheet = current_or(None)?;
            let mut synced = engine().sync(&sheet, false).map_err(fail)?;
            if args.get(1).map(String::as_str) == Some("tick") {
                synced = engine().mark_reviewed(&sheet, &args[2..]).map_err(fail)?;
            }
            let found = coffeecan::review::review(&synced.view, coffeecan::dates::today_utc());
            for item in found.maturing.iter().chain(&found.stale) {
                println!(
                    "  {:<10} {:<8} {:<28} {}",
                    item.holding_id,
                    item.kind,
                    item.name,
                    item.days
                        .map_or("never".to_string(), |d| format!("{d} days"))
                );
            }
            for payment in &found.unconfirmed {
                println!(
                    "  {:<10} {:<10} {:<28} to confirm, planned for {}: {} {}",
                    payment.holding_id,
                    payment.kind,
                    payment.name,
                    payment.date,
                    payment
                        .amount
                        .map_or("no amount".to_string(), |a| format!("{a:.0}")),
                    payment.currency
                );
            }
            for payment in &found.upcoming {
                println!(
                    "  {:<10} {:<10} {:<28} in {} days, on {}: {} {}",
                    payment.holding_id,
                    payment.kind,
                    payment.name,
                    payment.days,
                    payment.date,
                    payment
                        .amount
                        .map_or("no amount".to_string(), |a| format!("{a:.0}")),
                    payment.currency
                );
            }
            println!("{} due", found.due);
            let since = args
                .iter()
                .find_map(|a| a.strip_prefix("since="))
                .unwrap_or("2026-10");
            for paid in coffeecan::income::expected_payments(
                &synced.view,
                since,
                coffeecan::dates::today_utc(),
            ) {
                println!(
                    "  expected {} {:<28} {:>10} {} on {}",
                    paid.month, paid.name, paid.amount, paid.kind, paid.date
                );
            }
            for holding in synced.view.holdings.iter().filter(|h| h.reviewed.is_some()) {
                println!(
                    "  reviewed {} {}",
                    holding.reviewed.as_deref().unwrap_or(""),
                    holding.key
                );
            }
            Ok(())
        }
        Some("sell") => {
            let usage = "usage: coffeecan sell HOLDING-ID YYYY-MM-DD LOT-ID QUANTITY PROCEEDS";
            let id = args.get(1).ok_or(usage)?;
            let date = args.get(2).ok_or(usage)?;
            let sale = coffeecan::closed::Sale {
                lot_id: args.get(3).ok_or(usage)?.clone(),
                quantity: number(args.get(4).ok_or(usage)?)?,
                proceeds: number(args.get(5).ok_or(usage)?)?,
            };
            print_brief(
                &engine()
                    .close_lots(&current_or(None)?, id, date, &[sale], "")
                    .map_err(fail)?,
            );
            Ok(())
        }
        // closed-add NAME SOLD PROCEEDS [BOUGHT] [COST]: something bought and
        // sold before the app knew of it, straight into the Closed tab.
        Some("closed-add") => {
            let lot = coffeecan::closed::ClosedLot {
                name: args.get(1).cloned().ok_or("what was sold?")?,
                sale_date: args.get(2).cloned().ok_or("sold when?")?,
                proceeds: args
                    .get(3)
                    .and_then(|p| p.parse().ok())
                    .ok_or("for how much?")?,
                purchase_date: args.get(4).cloned(),
                cost: args.get(5).and_then(|c| c.parse().ok()),
                quantity: 1.0,
                currency: "USD".into(),
                ..Default::default()
            };
            engine()
                .add_closed(&current_or(None)?, &lot)
                .map_err(fail)?;
            println!("recorded the sale of {}", lot.name);
            Ok(())
        }
        // closed-set ROW [proceeds=N] [cost=N] [note=TEXT] | closed-rm ROW: put
        // right, or take out, the sold lot on that row of the Closed tab.
        Some(word @ ("closed-set" | "closed-rm")) => {
            let sheet = current_or(None)?;
            let synced = engine().sync(&sheet, false).map_err(fail)?;
            let row: u32 = args
                .get(1)
                .and_then(|r| r.parse().ok())
                .ok_or("which row?")?;
            let was = synced
                .view
                .closed
                .iter()
                .find(|lot| lot.row == row)
                .ok_or("no sold lot on that row")?
                .clone();
            if word == "closed-rm" {
                engine().delete_closed(&sheet, &was).map_err(fail)?;
                println!("removed the sale of {} on row {row}", was.holding);
                return Ok(());
            }
            let mut now = coffeecan::closed::ClosedEdit {
                asset_type: was.asset_type.clone(),
                subtype: was.subtype.clone(),
                theme: was.theme.clone(),
                account: was.account.clone(),
                owner: was.owner.clone(),
                quantity: was.quantity,
                purchase_date: was.purchase_date.clone(),
                cost: was.cost,
                sale_date: was.sale_date.clone(),
                proceeds: was.proceeds,
                income: was.income,
                note: was.note.clone(),
            };
            for arg in &args[2..] {
                match arg.split_once('=') {
                    Some(("proceeds", v)) => now.proceeds = v.parse().map_err(|_| "proceeds?")?,
                    Some(("cost", v)) => now.cost = v.parse().ok(),
                    Some(("bought", v)) => now.purchase_date = Some(v.to_string()),
                    Some(("income", v)) => now.income = v.parse().map_err(|_| "income?")?,
                    Some(("note", v)) => now.note = v.to_string(),
                    Some(("type", v)) => now.asset_type = v.to_string(),
                    Some(("subtype", v)) => now.subtype = v.to_string(),
                    Some(("theme", v)) => now.theme = v.to_string(),
                    Some(("account", v)) => now.account = v.to_string(),
                    Some(("owner", v)) => now.owner = v.to_string(),
                    _ => return Err(format!("not understood: {arg}")),
                }
            }
            engine().update_closed(&sheet, &was, &now).map_err(fail)?;
            println!("changed the sale of {} on row {row}", was.holding);
            Ok(())
        }
        Some("closed") => {
            let synced = engine().sync(&current_or(None)?, false).map_err(fail)?;
            let search = args.get(1).cloned().unwrap_or_default();
            let report = coffeecan::closed::report(
                &synced.view,
                coffeecan::closed::ClosedCut::Holding,
                &search,
                None,
                &Default::default(),
            );
            for group in &report.groups {
                for row in &group.rows {
                    println!(
                        "  {:<18} {} -> {}  qty {:<8} cost {:>10} proceeds {:>10} income {:>8} gain {:>10} {:>7} a year",
                        group.label,
                        row.lot.purchase_date.as_deref().unwrap_or("-"),
                        row.lot.sale_date,
                        row.lot.quantity,
                        money(Some(row.measure.cost)),
                        money(Some(row.measure.proceeds)),
                        money(Some(row.measure.income)),
                        money(Some(row.measure.gain)),
                        row.measure
                            .annual_pct
                            .map_or("-".to_string(), |p| format!("{p:+.1}%")),
                    );
                }
            }
            println!(
                "{} sold lots, gain {}",
                report.total.lots,
                money(Some(report.total.gain))
            );
            Ok(())
        }
        Some("pay") => {
            let usage = "usage: coffeecan pay HOLDING-ID YYYY-MM-DD AMOUNT [KIND]";
            let id = args.get(1).ok_or(usage)?;
            let date = args.get(2).ok_or(usage)?;
            let amount = number(args.get(3).ok_or(usage)?)?;
            let sheet = current_or(None)?;
            let synced = engine().sync(&sheet, false).map_err(fail)?;
            let holding = synced
                .view
                .holdings
                .iter()
                .find(|h| &h.id == id)
                .ok_or("no such holding")?;
            let mut payments = holding.distributions.clone();
            payments.push(coffeecan::valuation::Distribution {
                date: date.clone(),
                amount,
                kind: args.get(4).cloned().unwrap_or_default(),
                note: String::new(),
            });
            let synced = engine()
                .save_distributions(&sheet, id, &payments)
                .map_err(fail)?;
            for holding in synced.view.holdings.iter().filter(|h| &h.id == id) {
                for paid in &holding.distributions {
                    println!(
                        "  {}  {:>12}  {}",
                        paid.date,
                        money(Some(paid.amount)),
                        paid.kind
                    );
                }
            }
            Ok(())
        }
        Some("unpay") => {
            let usage = "usage: coffeecan unpay HOLDING-ID YYYY-MM-DD AMOUNT";
            let id = args.get(1).ok_or(usage)?;
            let date = args.get(2).ok_or(usage)?;
            let amount = number(args.get(3).ok_or(usage)?)?;
            let sheet = current_or(None)?;
            let synced = engine().sync(&sheet, false).map_err(fail)?;
            let holding = synced
                .view
                .holdings
                .iter()
                .find(|h| &h.id == id)
                .ok_or("no such holding")?;
            let kept: Vec<_> = holding
                .distributions
                .iter()
                .filter(|paid| !(&paid.date == date && (paid.amount - amount).abs() < 0.005))
                .cloned()
                .collect();
            if kept.len() == holding.distributions.len() {
                return Err("no payment of that amount on that day".into());
            }
            engine()
                .save_distributions(&sheet, id, &kept)
                .map_err(fail)?;
            println!("{} payment(s) left", kept.len());
            Ok(())
        }
        Some("plans") => {
            let sheet = current_or(None)?;
            let mut synced = engine().sync(&sheet, false).map_err(fail)?;
            // `plans starter NAME` adds a plan with a group per asset type.
            if args.get(1).map(String::as_str) == Some("starter") {
                let name = args.get(2).ok_or("usage: coffeecan plans starter NAME")?;
                let mut plans = synced.view.plans.clone();
                plans.push(coffeecan::allocation::starter_plan(&synced.view, name));
                synced = engine().save_plans(&sheet, &plans).map_err(fail)?;
            }
            // `plans add NAME GROUP=TARGET,BAND,INCLUDES...` adds a plan, with
            // each group's members written as in the sheet.
            if args.get(1).map(String::as_str) == Some("add") {
                let usage =
                    "usage: coffeecan plans add NAME \"GROUP=TARGET,BAND,type: A; subtype: B\"...";
                let name = args.get(2).ok_or(usage)?;
                let mut groups = Vec::new();
                for spec in &args[3..] {
                    let (group, rest) = spec.split_once('=').ok_or(usage)?;
                    let mut parts = rest.splitn(3, ',');
                    groups.push(coffeecan::allocation::TargetGroup {
                        name: group.trim().to_string(),
                        target_pct: number(parts.next().ok_or(usage)?.trim())?,
                        band_pct: number(parts.next().ok_or(usage)?.trim())?,
                        includes: coffeecan::allocation::parse_includes(parts.next().unwrap_or("")),
                    });
                }
                let mut plans = synced.view.plans.clone();
                plans.push(coffeecan::allocation::TargetPlan {
                    name: name.clone(),
                    groups,
                });
                synced = engine().save_plans(&sheet, &plans).map_err(fail)?;
            }
            for plan in &synced.view.plans {
                let a = coffeecan::allocation::allocation(&synced.view, plan);
                println!(
                    "{}  (total {}, targets add up to {:.0}%)",
                    a.plan,
                    money(Some(a.total)),
                    a.target_total_pct
                );
                for row in a.rows.iter().chain(std::iter::once(&a.unassigned)) {
                    if row.group.is_empty() && row.value == 0.0 {
                        continue;
                    }
                    println!(
                        "  {:<22}{:>6.1}% target {:>6.1}% actual {:>8} drift {:>12} to rebalance{}",
                        if row.group.is_empty() {
                            "(unassigned)"
                        } else {
                            &row.group
                        },
                        row.target_pct,
                        row.actual_pct,
                        row.drift_pct
                            .map_or("-".to_string(), |d| format!("{d:+.1}%")),
                        money(Some(row.rebalance)),
                        if row.outside { "  OUTSIDE" } else { "" }
                    );
                }
                println!(
                    "  left out {}   debts not counted {}",
                    money(Some(a.left_out)),
                    money(Some(a.debts_not_counted))
                );
            }
            Ok(())
        }
        Some("tax") => {
            let fields = fields(&args[1..])?;
            let sheet = current_or(None)?;
            let mut synced = engine().sync(&sheet, false).map_err(fail)?;
            if !fields.is_empty() {
                let mut inputs = synced.view.tax_inputs.clone();
                for (name, value) in &fields {
                    match name.as_str() {
                        "status" => inputs.filing_status = value.clone(),
                        "earned" => inputs.earned = number(value)?,
                        "spouse" => inputs.spouse_earned = number(value)?,
                        "foreign" => inputs.earned_foreign = value == "true",
                        "spouse-foreign" => inputs.spouse_earned_foreign = value == "true",
                        "short" => inputs.short_term_gains = number(value)?,
                        "long" => inputs.long_term_gains = number(value)?,
                        "deduction" => inputs.deduction = Some(number(value)?).filter(|d| *d > 0.0),
                        other => return Err(format!("unknown field {other}")),
                    }
                }
                synced = engine().set_tax_inputs(&sheet, &inputs).map_err(fail)?;
            }
            let view = &synced.view;
            let income =
                coffeecan::tax::portfolio_income(view, true, coffeecan::dates::today_utc());
            let t = coffeecan::tax::estimate(&view.tax_inputs, income);
            println!("{} federal estimate, filing {}", t.year, t.filing_status);
            for (label, value) in [
                ("interest", t.income.interest),
                ("rent", t.income.rent),
                ("ordinary dividends", t.income.ordinary_dividends),
                ("qualified dividends", t.income.qualified_dividends),
                ("tax-exempt (left out)", t.income.exempt),
                ("in sheltered accounts (left out)", t.income.sheltered),
                ("earned", t.earned),
                ("short-term gains or losses", t.short_term_gains),
                ("long-term gains or losses", t.long_term_gains),
                ("net loss deducted", -t.loss_deducted),
                ("net loss carried forward", t.loss_carried),
                ("gross income", t.gross_income),
                ("excluded foreign income", t.excluded),
                ("adjusted gross income", t.adjusted_gross_income),
                ("deduction", t.deduction),
                ("taxable income", t.taxable_income),
                ("ordinary income tax", t.ordinary_tax),
                ("gains and qualified dividend tax", t.preferential_tax),
                ("net investment income tax", t.investment_tax),
                ("total tax", t.total_tax),
                ("net income", t.net_income),
            ] {
                println!("  {label:<34}{:>14}", money(Some(value)));
            }
            println!(
                "  effective {:.1}%   marginal {:.0}%",
                t.effective_pct.unwrap_or(0.0),
                t.marginal_pct
            );
            Ok(())
        }
        // A copy of a file with every name, symbol, account and figure replaced, for sending when the import does
        // not read it. Writes FILE-scrubbed.csv beside it (or OUT). Reads only the file; sends nothing.
        Some("scrub") => {
            let path = args.get(1).ok_or("usage: coffeecan scrub FILE [OUT]")?;
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let mut seed = [0u8; 8];
            getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
            let copy = coffeecan::scrub::scrub(&bytes, u64::from_le_bytes(seed), &[]);
            let out = match args.get(2) {
                Some(out) => std::path::PathBuf::from(out),
                None => {
                    let path = std::path::Path::new(path);
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
                    path.with_file_name(format!("{stem}-scrubbed.csv"))
                }
            };
            std::fs::write(&out, &copy).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("{}", out.display());
            println!("  the file was: {}", coffeecan::scrub::about(&bytes));
            println!("  Names, symbols, accounts and figures are replaced; headings, dates and the words for what a");
            println!("  row did are kept. Read it through before you send it.");
            Ok(())
        }
        Some("import") => {
            use coffeecan::import::{self, ColumnUse, ImportField, ImportKind};
            let path = args
                .get(1)
                .ok_or("usage: coffeecan import FILE [account=NAME] ...")?;
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            // Transactions, in this file or in another given as activity=FILE: the lots are worked out from them.
            let file = import::read_file(&bytes);
            let other = args[2..].iter().find_map(|a| a.strip_prefix("activity="));
            if other.is_some() || !file.activity.is_empty() {
                let mut activity = file.activity.clone();
                let mut instruments = file.instruments.clone();
                if let Some(other) = other {
                    let more = import::read_file(
                        &std::fs::read(other).map_err(|e| format!("{other}: {e}"))?,
                    );
                    activity.extend(more.activity);
                    instruments.extend(more.instruments);
                }
                let held = file
                    .positions
                    .as_ref()
                    .map(|t| import::extract(t, &import::suggest(t)));
                println!(
                    "positions: {}; tables of transactions: {}; securities described: {}",
                    held.as_ref()
                        .map_or("none in the file".to_string(), |h| format!(
                            "{} rows",
                            h.positions.len()
                        )),
                    activity.len(),
                    instruments.len()
                );
                let mapped: Vec<_> = activity
                    .iter()
                    .map(|t| import::ImportActivity {
                        table: t.clone(),
                        mapping: import::suggest(t),
                    })
                    .collect();
                for import::ImportActivity { table, mapping } in &mapped {
                    let (found, left) = import::trades(table, mapping);
                    println!(
                        "  transactions table: {} rows, {} purchases and sales, {} left out",
                        table.rows.len() - 1,
                        found.len(),
                        left.len()
                    );
                }
                let got = import::assemble(held.as_ref(), &mapped, &instruments);
                for problem in &got.problems {
                    println!("PROBLEM: {problem}");
                }
                println!(
                    "\n{:<14} {:<14} {:>12} {:>14} {:<10} name",
                    "symbol", "google", "quantity", "cost", "bought"
                );
                for p in &got.positions {
                    println!(
                        "{:<14.14} {:<14.14} {:>12} {:>14} {:<10} {}",
                        p.symbol,
                        p.google.as_deref().unwrap_or("-"),
                        p.quantity.map_or("-".to_string(), |q| q.to_string()),
                        p.cost.map_or("-".to_string(), |c| format!("{c:.2}")),
                        p.bought.as_deref().unwrap_or("-"),
                        p.name
                    );
                }
                for note in &got.notes {
                    println!("note: {note}");
                }
                let account = args[2..].iter().find_map(|a| a.strip_prefix("account="));
                if let Some(account) = account {
                    let sheet = args[2..]
                        .iter()
                        .find_map(|a| a.strip_prefix("sheet="))
                        .map(str::to_string);
                    let reader =
                        Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
                    let view = reader.look(&current_or(sheet.as_ref())?).map_err(fail)?;
                    let day = file
                        .positions
                        .as_ref()
                        .and_then(|t| t.statement_date.clone());
                    println!("\nIn the account \"{account}\", taking it would:");
                    for p in import::reconcile(&view, account, &got, day.as_deref()) {
                        println!(
                            "  {:<8} {:<40.40} {:?} -> {:?}{}",
                            format!("{:?}", p.change),
                            p.title,
                            p.from,
                            p.to,
                            if p.confirm { "   [to confirm]" } else { "" }
                        );
                    }
                }
                return Ok(());
            }
            let table = import::read(&bytes);
            let mut mapping = import::suggest(&table);
            let mut account = None;
            let mut sheet = None;
            for arg in &args[2..] {
                let (key, value) = arg
                    .split_once('=')
                    .ok_or_else(|| format!("\"{arg}\" is not KEY=VALUE"))?;
                let field = match key {
                    "account" => {
                        account = Some(value.to_string());
                        continue;
                    }
                    "sheet" => {
                        sheet = Some(value.to_string());
                        continue;
                    }
                    "kind" => {
                        mapping.kind = if value == "balance" {
                            ImportKind::Balance
                        } else {
                            ImportKind::Holdings
                        };
                        mapping.columns.clear();
                        continue;
                    }
                    "header" => {
                        mapping.header = value.parse::<u32>().ok().map(|n| n.saturating_sub(1));
                        mapping.headings = import::headings(&table, mapping.header);
                        continue;
                    }
                    // A file that is all one holding's lots, with no column for what it is.
                    "holding" => {
                        mapping.subject = Some(value.to_string());
                        continue;
                    }
                    "dayfirst" => {
                        mapping.day_first = Some(value == "true");
                        continue;
                    }
                    "symbol" => ImportField::Symbol,
                    "name" => ImportField::Name,
                    "quantity" => ImportField::Quantity,
                    "cost" => ImportField::Cost,
                    "unitcost" => ImportField::UnitCost,
                    "bought" => ImportField::PurchaseDate,
                    "price" => ImportField::Price,
                    "value" => ImportField::Value,
                    "currency" => ImportField::Currency,
                    "type" => ImportField::AssetType,
                    "note" => ImportField::Note,
                    "date" => ImportField::Date,
                    "balance" => ImportField::Balance,
                    other => return Err(format!("\"{other}\" is not a field")),
                };
                let column = match value.parse::<u32>() {
                    Ok(n) if n >= 1 => n - 1,
                    _ => mapping
                        .headings
                        .iter()
                        .position(|h| h.eq_ignore_ascii_case(value.trim()))
                        .ok_or_else(|| format!("the file has no column headed \"{value}\""))?
                        as u32,
                };
                mapping
                    .columns
                    .retain(|c| c.field != field && c.column != column);
                mapping.columns.push(ColumnUse { column, field });
            }

            println!(
                "{} rows, {} columns. Headings on row {}. The file is of {}.",
                table.rows.len(),
                table.columns,
                mapping
                    .header
                    .map_or("none".to_string(), |h| (h + 1).to_string()),
                table.statement_date.as_deref().unwrap_or("no day it names")
            );
            println!(
                "Read as {}:",
                if mapping.kind == ImportKind::Balance {
                    "a bank's list with a balance"
                } else {
                    "holdings"
                }
            );
            let mut uses = mapping.columns.clone();
            uses.sort_by_key(|c| c.column);
            for used in &uses {
                println!(
                    "  column {:<3} {:<34} -> {:?}",
                    used.column + 1,
                    mapping
                        .headings
                        .get(used.column as usize)
                        .map_or("", String::as_str),
                    used.field
                );
            }
            let unused: Vec<String> = mapping
                .headings
                .iter()
                .enumerate()
                .filter(|(i, h)| !h.is_empty() && !uses.iter().any(|u| u.column as usize == *i))
                .map(|(_, h)| h.clone())
                .collect();
            if !unused.is_empty() {
                println!("  not used: {}", unused.join(", "));
            }
            if let Some(subject) = &mapping.subject {
                println!("  every row is a lot of: {subject}   (holding=SYMBOL says another)");
            }
            let read = import::extract(&table, &mapping);
            for problem in &read.problems {
                println!("PROBLEM: {problem}");
            }
            if let Some(balance) = read.balance {
                println!(
                    "\nLatest balance {balance:.2} on {}",
                    read.balance_date
                        .as_deref()
                        .unwrap_or("a day the file does not give")
                );
            }
            if !read.positions.is_empty() {
                println!(
                    "\n{:<5} {:<12} {:<30} {:>12} {:>12} {:>12} {:<10} type",
                    "line", "symbol", "name", "quantity", "cost", "value", "bought"
                );
            }
            let show = |n: Option<f64>| n.map_or("-".to_string(), |n| format!("{n:.2}"));
            for p in &read.positions {
                println!(
                    "{:<5} {:<12.12} {:<30.30} {:>12} {:>12} {:>12} {:<10} {}",
                    p.line,
                    p.symbol,
                    p.name,
                    p.quantity.map_or("-".to_string(), |q| q.to_string()),
                    show(p.cost),
                    show(p.value),
                    p.bought.as_deref().unwrap_or("-"),
                    p.asset_type
                );
            }
            for skipped in &read.skipped {
                println!(
                    "line {:<4} left out ({}): {}",
                    skipped.line, skipped.reason, skipped.text
                );
            }
            let Some(account) = account else {
                println!("\nGive account=NAME to see what taking this would change in an account.");
                return Ok(());
            };
            // Read only, and nothing kept: no cache folder.
            let reader = Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
            let id = current_or(sheet.as_ref())?;
            let view = reader.look(&id).map_err(fail)?;
            let kept: Vec<&str> = view
                .import_setups
                .iter()
                .map(|s| s.account.as_str())
                .collect();
            println!(
                "\nSetups kept in the spreadsheet: {}. One fits this file and account: {}.",
                if kept.is_empty() {
                    "none".to_string()
                } else {
                    kept.join(", ")
                },
                if import::setup_for(&view.import_setups, &account, &table).is_some() {
                    "yes"
                } else {
                    "no"
                }
            );
            let proposals =
                import::reconcile(&view, &account, &read, table.statement_date.as_deref());
            println!("\nIn the account \"{account}\", taking it would:");
            for p in &proposals {
                let figures = match (p.from, p.to) {
                    (Some(a), Some(b)) => format!("{a} -> {b}"),
                    (None, Some(b)) => format!("{b}"),
                    _ => String::new(),
                };
                println!(
                    "  {:<8} {:<44.44} {}{}",
                    format!("{:?}", p.change),
                    p.title,
                    figures,
                    if p.confirm { "   [to confirm]" } else { "" }
                );
                if !p.caution.is_empty() {
                    println!("           {}", p.caution);
                }
            }
            Ok(())
        }
        Some("explain-day") => {
            let id = args
                .get(1)
                .ok_or("usage: coffeecan explain-day SPREADSHEET-ID [YYYY-MM-DD]")?;
            // No cache folder: nothing read here is kept on this Mac.
            let reader = Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
            let (every, log) = reader.inspect_log(id).map_err(fail)?;
            let date = match args.get(2) {
                Some(text) => Some(
                    coffeecan::dates::parse_iso(text)
                        .ok_or_else(|| format!("\"{text}\" is not a date like 2026-11-30"))?,
                ),
                None => None,
            };
            explain_day(&every, &log, date);
            Ok(())
        }
        // Writes the current sheet's tables to a file: a kind (positions, lots, transactions, income) as CSV, or
        // all four as one spreadsheet file when the name ends in .xlsx. Reads only.
        Some("export") => {
            use coffeecan::export::{self, ExportFilter, ExportKind};
            let Some(out) = args.get(1) else {
                return Err("usage: coffeecan export FILE.csv|FILE.xlsx [positions|lots|transactions|income] [owner=NAME]... [account=NAME]...".into());
            };
            let filter = ExportFilter {
                owners: args[2..]
                    .iter()
                    .filter_map(|a| a.strip_prefix("owner="))
                    .map(str::to_string)
                    .collect(),
                accounts: args[2..]
                    .iter()
                    .filter_map(|a| a.strip_prefix("account="))
                    .map(str::to_string)
                    .collect(),
            };
            let kinds = [
                ("positions", ExportKind::Positions),
                ("lots", ExportKind::Lots),
                ("transactions", ExportKind::Transactions),
                ("income", ExportKind::Income),
            ];
            let reader = Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
            let view = reader.look(&current_or(None)?).map_err(fail)?;
            if out.ends_with(".xlsx") {
                let tables: Vec<_> = kinds
                    .iter()
                    .map(|(_, kind)| export::table(&view, *kind, &filter))
                    .collect();
                std::fs::write(out, export::xlsx(&tables)).map_err(|e| e.to_string())?;
                for table in &tables {
                    println!("{}: {} rows", table.title, table.rows.len());
                }
            } else {
                let wanted = args[2..]
                    .iter()
                    .find_map(|a| kinds.iter().find(|(name, _)| name == a))
                    .unwrap_or(&kinds[0]);
                let table = export::table(&view, wanted.1, &filter);
                std::fs::write(out, export::csv(&table)).map_err(|e| e.to_string())?;
                println!("{}: {} rows", table.title, table.rows.len());
            }
            Ok(())
        }
        // Writes a spreadsheet's portfolio and history as the sample the apps carry (crates/coffeecan/sample).
        // For the demonstration sheet only: what it writes goes into the public repository.
        Some("sample-export") => {
            let (Some(id), Some(out)) = (args.get(1), args.get(2)) else {
                return Err("usage: coffeecan sample-export SPREADSHEET-ID FILE".into());
            };
            let reader = Engine::new(Arc::new(UreqTransport::new()), Arc::new(auth::FileTokens));
            reader.sync(id, true).map_err(fail)?;
            let update = reader.update_history(id).map_err(fail)?;
            let sample = json!({
                // The day the history ends on, which is the spreadsheet's today: by the clock of another
                // time zone the sample would end a day out.
                "taken": update.history.dates.last().cloned()
                    .unwrap_or_else(|| coffeecan::dates::iso(coffeecan::dates::today_utc())),
                "view": update.view,
                "history": update.history,
            });
            std::fs::write(out, sample.to_string()).map_err(|e| e.to_string())?;
            println!(
                "{} holdings, {} dates, net worth {:.0}",
                update.view.holdings.len(),
                update.history.dates.len(),
                update.view.total.value
            );
            Ok(())
        }
        Some("history") => {
            let update = engine().update_history(&current_or(None)?).map_err(fail)?;
            print_history(&update);
            Ok(())
        }
        // For trying the MCP tools without the app: serves the current sheet over standard input and output, as
        // an assistant expects of a local server. `mcp percentages` serves it at that level.
        Some("mcp") => {
            use std::io::{BufRead, Write};
            let id = current_or(None)?;
            let update = engine().update_history(&id).map_err(fail)?;
            let level = if args.get(1).map(String::as_str) == Some("percentages") {
                coffeecan::mcp::McpLevel::Percentages
            } else {
                coffeecan::mcp::McpLevel::Full
            };
            let profiles = [coffeecan::mcp::McpProfile {
                id: id.clone(),
                name: "Development".into(),
                level,
                view: Some(update.view),
                history: Some(update.history),
            }];
            let mut out = std::io::stdout();
            for line in std::io::stdin().lock().lines() {
                let line = line.map_err(|e| e.to_string())?;
                if line.trim().is_empty() {
                    continue;
                }
                let answer = coffeecan::mcp::respond(
                    &line,
                    coffeecan::mcp::McpState::Ready,
                    &profiles,
                    Some(&id),
                    coffeecan::dates::today_utc(),
                );
                if let Some(answer) = answer {
                    writeln!(out, "{answer}")
                        .and_then(|_| out.flush())
                        .map_err(|e| e.to_string())?;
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

/// `name=value` arguments, in order. A value may itself contain `=`.
fn fields(args: &[String]) -> Result<Vec<(String, String)>, String> {
    args.iter()
        .map(|arg| {
            arg.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or(format!("expected name=value, got '{arg}'"))
        })
        .collect()
}

fn number(text: &str) -> Result<f64, String> {
    text.trim()
        .replace(',', "")
        .parse()
        .map_err(|_| format!("'{text}' is not a number"))
}

/// Bond terms from `maturity=`, `coupon=`, `frequency=` and `cusip=`. A
/// holding given a maturity date is a bond.
fn bond_terms(get: &dyn Fn(&str) -> Option<String>) -> Result<Option<BondTerms>, String> {
    let Some(maturity_date) = get("maturity") else {
        return Ok(None);
    };
    Ok(Some(BondTerms {
        maturity_date,
        coupon_pct: get("coupon").map(|v| number(&v)).transpose()?,
        coupon_frequency: get("frequency").map(|v| number(&v)).transpose()?,
        identifier: get("cusip").unwrap_or_default(),
    }))
}

fn price_input(
    manual: Option<String>,
    formula: Option<String>,
) -> Result<Option<PriceInput>, String> {
    match (manual, formula) {
        (Some(_), Some(_)) => Err("give manual= or formula=, not both".into()),
        (Some(value), None) => Ok(Some(PriceInput::Manual(number(&value)?))),
        (None, Some(formula)) => Ok(Some(PriceInput::Formula(formula))),
        (None, None) => Ok(None),
    }
}

/// One line per holding with its lots, for checking the effect of an edit.
/// Whether a date, `YYYY-MM-DD`, is after today.
fn ahead(date: Option<&str>) -> bool {
    date.and_then(coffeecan::dates::parse_iso)
        .is_some_and(|day| day > coffeecan::dates::today_utc())
}

fn print_brief(synced: &coffeecan::Synced) {
    let view = &synced.view;
    println!(
        "net worth {} {}  ({} holdings, {} unvalued)",
        money(Some(view.total.value)),
        view.view_currency,
        view.holdings.len(),
        view.unvalued
    );
    for h in &view.holdings {
        let labels = [h.asset_type.as_str(), h.subtype.as_str(), h.theme.as_str()].join(" / ");
        println!(
            "  {:<8} {:<14} {:<26} {:<7} {:>10} {:>12} {}{}{}",
            h.id,
            h.key,
            h.name.chars().take(26).collect::<String>(),
            h.price_source.as_deref().unwrap_or("none"),
            h.quantity,
            money(h.value.map(|v| if h.debt { -v } else { v })),
            labels,
            if h.debt { "  (debt)" } else { "" },
            h.problem
                .as_ref()
                .map_or(String::new(), |p| format!("  ! {p}")),
        );
        // With them, payments entered ahead of their date.
        for lot in h.lots.iter().chain(&h.scheduled) {
            let held = match (lot.account.is_empty(), lot.owner.is_empty()) {
                (true, true) => String::new(),
                (true, false) => format!("  owner {}", lot.owner),
                (false, _) => format!(
                    "  in {} ({}, {})",
                    lot.account, lot.owner, lot.tax_treatment
                ),
            };
            println!(
                "      {:<8} qty {:<8} bought {:<10} cost {}{held}",
                lot.id,
                lot.quantity.map_or("-".to_string(), |q| q.to_string()),
                lot.purchase_date.as_deref().unwrap_or("-"),
                lot.cost_basis
                    .map_or("-".to_string(), |c| format!("{c:.2}")),
            );
        }
    }
    for repair in &synced.repairs {
        println!("  repair: {repair:?}");
    }
    for notice in &synced.notices {
        println!("  notice: {notice:?}");
    }
}

/// Why a day of the history reads as it does. Amounts are in US dollars at
/// the rates logged, whatever the view currency.
fn explain_day(
    every: &[(usize, coffeecan::history::SnapshotRow)],
    log: &coffeecan::history::Log,
    date: Option<i64>,
) {
    use coffeecan::dates::iso;
    use std::collections::BTreeMap;
    let days = coffeecan::history::counted(log);
    let totals: Vec<(i64, f64)> = days
        .iter()
        .map(|(day, rows)| (*day, rows.iter().filter_map(|c| c.value).sum()))
        .collect();
    println!(
        "{} rows in the sheet, {} counted, {} dates. Amounts in USD.",
        every.len(),
        days.values().map(Vec::len).sum::<usize>(),
        totals.len()
    );
    let Some(date) = date else {
        // The days net worth moved most against the day before.
        let mut moves: Vec<(f64, usize)> = (1..totals.len())
            .filter(|i| totals[i - 1].1.abs() > 1e-9)
            .map(|i| ((totals[i].1 - totals[i - 1].1) / totals[i - 1].1.abs(), i))
            .collect();
        moves.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        println!("\nThe days net worth moved most:");
        println!(
            "{:<11} {:>14} {:>14} {:>8}",
            "date", "day before", "that day", "change"
        );
        for (change, i) in moves.into_iter().take(12) {
            println!(
                "{:<11} {:>14.0} {:>14.0} {:>+7.1}%",
                iso(totals[i].0),
                totals[i - 1].1,
                totals[i].1,
                change * 100.0
            );
        }
        println!("\nRun it again with one of these dates for the holdings behind it.");
        return;
    };
    let Some(at) = totals.iter().position(|(day, _)| *day == date) else {
        println!("Nothing is logged for {}.", iso(date));
        return;
    };
    let before = at.checked_sub(1).map(|i| totals[i].0);
    let after = totals.get(at + 1).map(|(day, _)| *day);
    let total = |day: Option<i64>| {
        day.and_then(|d| totals.iter().find(|(x, _)| *x == d))
            .map(|(_, v)| *v)
    };
    let show = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:.0}"));
    println!(
        "\nnet worth   {} {}   {} {}   {} {}",
        before.map_or("-".into(), iso),
        show(total(before)),
        iso(date),
        show(total(Some(date))),
        after.map_or("-".into(), iso),
        show(total(after)),
    );

    // Each holding's value on the three days, largest change into the day first.
    let of = |day: Option<i64>| -> BTreeMap<&str, f64> {
        let mut out = BTreeMap::new();
        for c in day.and_then(|d| days.get(&d)).into_iter().flatten() {
            *out.entry(c.row.holding_id.as_str()).or_default() += c.value.unwrap_or(0.0);
        }
        out
    };
    let (was, is, then) = (of(before), of(Some(date)), of(after));
    let mut ids: Vec<&str> = was.keys().chain(is.keys()).copied().collect();
    ids.sort();
    ids.dedup();
    let moved = |id: &str| is.get(id).unwrap_or(&0.0) - was.get(id).unwrap_or(&0.0);
    ids.sort_by(|a, b| moved(b).abs().total_cmp(&moved(a).abs()));
    println!("\nThe holdings that moved most into {}:", iso(date));
    for id in ids.into_iter().take(12) {
        if moved(id).abs() < 0.5 {
            break;
        }
        let key = days[&date]
            .iter()
            .chain(before.and_then(|d| days.get(&d)).into_iter().flatten())
            .find(|c| c.row.holding_id == id)
            .map_or("", |c| c.row.key.as_str());
        println!(
            "\n{} ({})   {} -> {} -> {}   change {:+.0}",
            key,
            id,
            show(was.get(id).copied()),
            show(is.get(id).copied()),
            show(then.get(id).copied()),
            moved(id)
        );
        for (label, day) in [
            ("before", before),
            ("that day", Some(date)),
            ("after", after),
        ] {
            let Some(day) = day else { continue };
            let parts: Vec<_> = days
                .get(&day)
                .into_iter()
                .flatten()
                .filter(|c| c.row.holding_id == id)
                .collect();
            if parts.is_empty() {
                println!("  {label:<9} not logged");
            }
            for c in &parts {
                // The sheet's rows for this place on this date: the last one is the one counted.
                let rows: Vec<usize> = every
                    .iter()
                    .filter(|(_, r)| {
                        r.date == day
                            && r.holding_id == id
                            && r.account == c.row.account
                            && r.owner == c.row.owner
                    })
                    .map(|(number, _)| *number)
                    .collect();
                println!(
                    "  {label:<9} qty {:<12} price {:<12} rate {:<8} = {:<12} {} account \"{}\" owner \"{}\"{}  sheet rows {:?}",
                    c.row.quantity,
                    c.row.price.map_or("none".into(), |p| p.to_string()),
                    c.row.fx_to_usd.map_or("none".into(), |f| f.to_string()),
                    show(c.value),
                    c.row.source.as_str(),
                    c.row.account,
                    c.row.owner,
                    if c.carried { "  (no price of its own: the last one seen)" } else { "" },
                    rows
                );
            }
            if parts.len() > 1 {
                println!(
                    "  {label:<9} counted in {} places: their values add up",
                    parts.len()
                );
            }
        }
    }
}

fn print_history(update: &coffeecan::HistoryUpdate) {
    let history = &update.history;
    println!(
        "{} dates logged; {} rows appended now{}",
        history.dates.len(),
        update.rows_logged,
        if update.tabs_recreated {
            "; a history tab was missing and was rebuilt"
        } else {
            ""
        }
    );
    if update.dates_filled > 0 {
        println!(
            "filled {} missing weekdays from historical prices",
            update.dates_filled
        );
    }
    if update.dates_estimated > 0 {
        println!(
            "reconstructed {} dates before first use from purchase dates (estimated)",
            update.dates_estimated
        );
    }
    if !update.series_missing.is_empty() {
        println!(
            "no historical prices for: {} (last known price used)",
            update.series_missing.join(", ")
        );
    }
    if let Some(error) = &update.backfill_error {
        println!("filling stopped: {error}");
    }
    let change = |label: &str, change: &Option<coffeecan::Change>| match change {
        Some(c) => println!(
            "  {label:<14} {:>12} {:>9}  since {}",
            money(Some(c.amount)),
            percent(c.pct),
            c.since
        ),
        None => println!("  {label:<14} {:>12}", "-"),
    };
    change("since last", &history.since_last);
    change("1 week", &history.recap.week);
    change("1 month", &history.recap.month);
    change("year to date", &history.recap.year_to_date);
    change("1 year", &history.recap.year);

    // The last eight dates, preceded by a thinned-out view of everything older.
    let recent = history.dates.len().saturating_sub(8);
    let step = (recent / 12).max(1);
    let shown: Vec<usize> = (0..recent)
        .step_by(step)
        .chain(recent..history.dates.len())
        .collect();
    let labels: Vec<&str> = history
        .by_type
        .iter()
        .map(|s| {
            if s.label.is_empty() {
                "(none)"
            } else {
                s.label.as_str()
            }
        })
        .collect();
    println!(
        "\n{:<11} {:>12}  {}",
        "date",
        history.view_currency,
        labels
            .iter()
            .map(|l| format!("{l:>12.12}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    for index in shown {
        println!(
            "{:<11} {:>12}  {}{}",
            history.dates[index],
            money(Some(history.net_worth[index])),
            history
                .by_type
                .iter()
                .map(|s| format!("{:>12}", money(Some(s.values[index]))))
                .collect::<Vec<_>>()
                .join(" "),
            if history.estimated[index] {
                "  (estimated)"
            } else {
                ""
            },
        );
    }
    if !history.holdings_since_last.is_empty() {
        println!(
            "\nper holding since {}:",
            history.holdings_since_last[0].change.since
        );
        for h in &history.holdings_since_last {
            println!(
                "  {:<8} {:>12} {:>9}",
                h.holding_id,
                money(Some(h.change.amount)),
                percent(h.change.pct)
            );
        }
    }
}

fn print_accounts(view: &coffeecan::PortfolioView) {
    println!(
        "{:<8} {:<26} {:<14} {:<14} {:>12}",
        "id", "account", "owner", "tax", "value"
    );
    for account in &view.accounts {
        let value = view
            .by_account
            .iter()
            .find(|l| l.label == account.name)
            .map(|l| l.value);
        println!(
            "{:<8} {:<26} {:<14} {:<14} {:>12}",
            account.id,
            account.name,
            account.owner,
            account.tax_treatment,
            money(value)
        );
    }
    if let Some(outside) = view.by_account.iter().find(|l| l.label.is_empty()) {
        println!(
            "{:<8} {:<26} {:<14} {:<14} {:>12}",
            "",
            "(not in an account)",
            "",
            "",
            money(Some(outside.value))
        );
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
    print_lines("by account", &view.by_account);
    print_lines("by owner", &view.by_owner);
    print_lines("by tax treatment", &view.by_tax);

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
            match (&h.price_date, &h.problem) {
                (Some(date), _) => format!("  (last logged price, {date})"),
                (None, Some(problem)) => format!("  ! {problem}"),
                (None, None) => String::new(),
            },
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
