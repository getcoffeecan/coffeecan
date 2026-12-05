//! The import, end to end, on files of every layout it has met.
//!
//! Each folder under `tests/fixtures/import` is one case: the files a user
//! would give (`positions*.csv` in the Positions box, `transactions*.csv`
//! in the Transactions box), all of made-up data in a real layout, and
//! `expected.txt`: what the import makes of them, written out in full. The
//! files go through the same functions the apps call, in the same order,
//! into an account the app holds nothing in.
//!
//! A change to the import that changes what any case comes to fails here
//! and shows the difference. Where the change is meant, run
//!
//!     UPDATE_EXPECTED=1 cargo test -p coffeecan --test import_formats
//!
//! and read the difference in `expected.txt` before committing it. A new
//! layout is a new folder with its files; the same command writes its
//! `expected.txt`, to be read and checked by hand once.

use coffeecan::import::*;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// The day every case is read on, so that nothing depends on the clock.
const TODAY: &str = "2026-12-05";

fn short(value: f64) -> String {
    // Four places, or enough to show a small figure (a coin's 0.00001082).
    let text = if value != 0.0 && value.abs() < 0.01 {
        format!("{value:.8}")
    } else {
        format!("{value:.4}")
    };
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

fn maybe(value: Option<f64>) -> String {
    value.map_or("-".into(), short)
}

fn table_lines(out: &mut String, title: &str, table: &ImportTable, mapping: &ImportMapping) {
    let rows = table.rows.len() - table.header.map_or(0, |h| h as usize + 1);
    writeln!(
        out,
        "{title}: {:?}, headings on line {}, {rows} row{} under them",
        mapping.kind,
        table.header.map_or("none".into(), |h| (h + 1).to_string()),
        if rows == 1 { "" } else { "s" },
    )
    .unwrap();
    let heads = headings(table, mapping.header);
    let mut columns: Vec<String> = mapping
        .columns
        .iter()
        .map(|c| {
            format!(
                "{:?} = {}",
                c.field,
                heads.get(c.column as usize).map_or("?", String::as_str)
            )
        })
        .collect();
    columns.sort();
    for column in columns {
        writeln!(out, "  {column}").unwrap();
    }
    writeln!(
        out,
        "  day first: {}; decimal comma: {}; statement date: {}; subject: {}",
        mapping
            .day_first
            .or(table.day_first)
            .map_or("not known".into(), |d| d.to_string()),
        mapping
            .decimal_comma
            .map_or("not said".into(), |d| d.to_string()),
        table.statement_date.as_deref().unwrap_or("-"),
        mapping
            .subject
            .as_deref()
            .or(table.subject.as_deref())
            .unwrap_or("-"),
    )
    .unwrap();
    // Dates that read two ways with nothing to tell by: the user is asked.
    if mapping.day_first.or(table.day_first).is_none() {
        let first = table.header.map_or(0, |h| h as usize + 1);
        let doubt = [ImportField::Date, ImportField::PurchaseDate]
            .into_iter()
            .filter_map(|field| mapping.column(field))
            .flat_map(|at| {
                table
                    .rows
                    .iter()
                    .skip(first)
                    .filter_map(move |row| row.get(at))
            })
            .find(|cell| date(cell, None).is_none() && date(cell, Some(true)).is_some());
        if let Some(cell) = doubt {
            writeln!(
                out,
                "  asks: which way round the dates are ({})",
                cell.trim()
            )
            .unwrap();
        }
    }
    for missing in mapping.missing() {
        writeln!(out, "  asks: {missing}").unwrap();
    }
    if mapping.kind == ImportKind::Activity {
        for word in actions(table, mapping) {
            writeln!(
                out,
                "  word \"{}\" on {} row{}: {}",
                word.shown,
                word.rows,
                if word.rows == 1 { "" } else { "s" },
                word.means
                    .map_or("ASKED ABOUT".into(), |m| format!("{m:?}")),
            )
            .unwrap();
        }
    }
}

/// What the import makes of one case's files, as text.
fn report(folder: &Path) -> String {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".csv"))
        .collect();
    names.sort();
    assert!(!names.is_empty(), "{} has no files", folder.display());
    let files: Vec<ImportGiven> = names
        .iter()
        .map(|name| ImportGiven {
            name: name.clone(),
            bytes: fs::read(folder.join(name)).unwrap(),
            as_transactions: name.starts_with("transactions"),
        })
        .collect();
    // The boxes are filled one after the other, as a user would.
    let (first, second): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| !f.as_transactions);
    let account = "Test account";
    let mut gathered = ImportGathered::default();
    let mut out = String::new();
    for group in [first, second] {
        if group.is_empty() {
            continue;
        }
        gathered = gather(&gathered, &group, &[], account, &[]);
        if let Some(problem) = &gathered.problem {
            writeln!(out, "said on giving the files: {problem}").unwrap();
        }
    }

    // Files with rows of several accounts: the user is asked which one. A
    // case says the answer in `account.txt`.
    let several = accounts_in(&gathered);
    if !several.is_empty() {
        writeln!(
            out,
            "asks: which account's rows to read: {}",
            several.join(" | ")
        )
        .unwrap();
        if let Ok(picked) = fs::read_to_string(folder.join("account.txt")) {
            writeln!(out, "answered: {}", picked.trim()).unwrap();
            gathered = only_account(&gathered, picked.trim());
        }
    }

    let today = coffeecan::dates::parse_iso(TODAY).unwrap();
    let (mut view, _) = coffeecan::sample::sample(today).unwrap();
    view.holdings.clear();

    let mut statement = TODAY.to_string();
    let mut activity = gathered.activity.clone();
    let positions = gathered
        .positions
        .as_ref()
        .map(|table| (table, suggest(table)));
    if let Some((table, mapping)) = &positions {
        let title = format!("positions ({})", gathered.positions_name);
        table_lines(&mut out, &title, table, mapping);
        if let Some(day) = &table.statement_date {
            statement = day.clone();
        }
    }
    for (at, one) in activity.iter().enumerate() {
        table_lines(
            &mut out,
            &format!("transactions, table {}", at + 1),
            &one.table,
            &one.mapping,
        );
    }
    for hint in &gathered.hints {
        writeln!(
            out,
            "hint: {} held {} at {}",
            hint.key,
            short(hint.quantity),
            maybe(hint.price)
        )
        .unwrap();
    }

    let mut result = match &positions {
        Some((table, mapping)) if mapping.kind == ImportKind::Activity => {
            activity.insert(
                0,
                ImportActivity {
                    table: (*table).clone(),
                    mapping: mapping.clone(),
                },
            );
            merge(&view, account, None, &activity, &gathered.instruments)
        }
        Some((table, mapping)) => {
            let held = extract(table, mapping);
            if mapping.kind == ImportKind::Holdings && held.problems.is_empty() {
                merge(
                    &view,
                    account,
                    Some(&held),
                    &activity,
                    &gathered.instruments,
                )
            } else {
                held
            }
        }
        None if activity.is_empty() => ImportExtract::default(),
        None => merge(&view, account, None, &activity, &gathered.instruments),
    };
    // Transactions alone: what the file said is held, in a table of its own,
    // is the start for "Held now", and its price the holding's.
    if positions.is_none() {
        let key = |row: &FileRow| {
            if row.symbol.is_empty() {
                row.name.clone()
            } else {
                row.symbol.clone()
            }
        };
        for hint in &gathered.hints {
            if result
                .positions
                .iter()
                .any(|row| key(row).eq_ignore_ascii_case(&hint.key))
            {
                result = held_now(&result, &hint.key, hint.quantity);
            }
            for row in result
                .positions
                .iter_mut()
                .filter(|row| key(row).eq_ignore_ascii_case(&hint.key))
            {
                row.price = hint.price.or(row.price);
            }
        }
    }
    // A bank's balance is one amount held in the account, named as it.
    if let (Some((_, mapping)), Some(balance)) = (&positions, result.balance) {
        if mapping.kind == ImportKind::Balance {
            let named = format!("{account} {}", gathered.positions_name).to_lowercase();
            let kind = if named.contains("sav") {
                "Savings"
            } else {
                "Checking"
            };
            let row: FileRow = serde_json::from_value(serde_json::json!({
                "line": 0, "symbol": "", "label": account, "name": account, "quantity": null,
                "cost": null, "bought": null, "price": null, "value": balance,
                "currency": mapping.currency, "asset_type": format!("Cash, {kind}"), "note": "",
            }))
            .unwrap();
            result.positions = vec![row];
        }
    }
    if let Some(day) = &result.balance_date {
        statement = day.clone();
    }

    writeln!(out, "\nwhat it comes to:").unwrap();
    for problem in &result.problems {
        writeln!(out, "  PROBLEM: {problem}").unwrap();
    }
    for note in &result.notes {
        writeln!(out, "  note: {note}").unwrap();
    }
    if let Some(balance) = result.balance {
        writeln!(
            out,
            "  balance {} on {}",
            short(balance),
            result.balance_date.as_deref().unwrap_or("-")
        )
        .unwrap();
    }
    for row in &result.positions {
        let mut line =
            format!(
            "  {} | {} | quantity {} | cost {} | bought {} | price {} | value {} | {} | as {:?}",
            if row.symbol.is_empty() { "(no symbol)" } else { &row.symbol },
            if row.name.is_empty() { &row.label } else { &row.name },
            maybe(row.quantity),
            maybe(row.cost),
            row.bought.as_deref().unwrap_or("-"),
            maybe(row.price),
            maybe(row.value),
            if row.asset_type.is_empty() { "-" } else { &row.asset_type },
            preset_of(row),
        );
        if let Some(currency) = &row.currency {
            write!(line, " | {currency}").unwrap();
        }
        if row.bond {
            write!(
                line,
                " | bond, matures {}, coupon {}",
                row.maturity.as_deref().unwrap_or("-"),
                maybe(row.coupon)
            )
            .unwrap();
        }
        if let Some(google) = &row.google {
            write!(line, " | Google: {google}").unwrap();
        }
        writeln!(out, "{line}").unwrap();
    }
    for skipped in &result.skipped {
        writeln!(
            out,
            "  left out, line {}: {} ({})",
            skipped.line, skipped.text, skipped.reason
        )
        .unwrap();
    }
    let total: f64 = result.payments.iter().map(|p| p.amount).sum();
    if !result.payments.is_empty() {
        writeln!(
            out,
            "\npayments: {}, {} in all",
            result.payments.len(),
            short(total)
        )
        .unwrap();
        for paid in &result.payments {
            writeln!(
                out,
                "  {} | {} | {} | {}",
                paid.date,
                if paid.symbol.is_empty() {
                    if paid.name.is_empty() {
                        "(cash)"
                    } else {
                        &paid.name
                    }
                } else {
                    &paid.symbol
                },
                paid.kind,
                short(paid.amount),
            )
            .unwrap();
        }
    }

    writeln!(out, "\nchanges offered to an empty account:").unwrap();
    let proposals = reconcile(&view, account, &result, Some(&statement));
    if proposals.is_empty() {
        writeln!(out, "  none").unwrap();
    }
    for proposal in &proposals {
        let change = format!("{:?}", proposal.change);
        let change = change
            .split(['{', '('])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        writeln!(
            out,
            "  {change} {} | {} -> {} | {}{}",
            proposal.title,
            maybe(proposal.from),
            maybe(proposal.to),
            if proposal.confirm {
                "to be agreed"
            } else {
                "ticked"
            },
            if proposal.caution.is_empty() {
                String::new()
            } else {
                format!(" | {}", proposal.caution)
            },
        )
        .unwrap();
    }
    out
}

#[test]
fn every_layout_reads_as_it_did() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import");
    let update = std::env::var("UPDATE_EXPECTED").is_ok();
    let mut cases: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty());
    let mut failed = Vec::new();
    for case in &cases {
        let name = case.file_name().unwrap().to_string_lossy().to_string();
        let got = report(case);
        let kept = case.join("expected.txt");
        let expected = fs::read_to_string(&kept).unwrap_or_default();
        if got == expected {
            continue;
        }
        if update || expected.is_empty() {
            fs::write(&kept, &got).unwrap();
            eprintln!("wrote {name}/expected.txt");
            continue;
        }
        let mut difference = String::new();
        let (was, now): (Vec<&str>, Vec<&str>) =
            (expected.lines().collect(), got.lines().collect());
        for line in &was {
            if !now.contains(line) {
                writeln!(difference, "    was: {line}").unwrap();
            }
        }
        for line in &now {
            if !was.contains(line) {
                writeln!(difference, "    now: {line}").unwrap();
            }
        }
        failed.push(format!("  {name}\n{difference}"));
    }
    assert!(
        failed.is_empty(),
        "{} of {} layouts no longer read as they did:\n{}\nIf this is meant, run with UPDATE_EXPECTED=1 and read the difference.",
        failed.len(),
        cases.len(),
        failed.join("\n")
    );
}
