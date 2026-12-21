//! Tables of the portfolio to take out of the app: what is held, lot by lot
//! or summed, what was bought and sold, and what was paid. Pure: the apps
//! choose what to export and where the file goes; this module says what is
//! in it and writes it as CSV or as a spreadsheet (XLSX).

use serde::{Deserialize, Serialize};

use crate::valuation::{HoldingView, LotView, PortfolioView};

/// What a table is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ExportKind {
    /// A row for each holding in each account.
    Positions,
    /// A row for each lot.
    Lots,
    /// Every purchase and sale the app knows of, the latest first.
    Transactions,
    /// Every payment recorded as received.
    Income,
}

/// Whose and where: nothing picked is everything.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ExportFilter {
    pub owners: Vec<String>,
    pub accounts: Vec<String>,
}

impl ExportFilter {
    fn has(list: &[String], name: &str) -> bool {
        list.is_empty()
            || list
                .iter()
                .any(|n| n.trim().eq_ignore_ascii_case(name.trim()))
    }

    fn takes(&self, account: &str, owner: &str) -> bool {
        Self::has(&self.accounts, account) && Self::has(&self.owners, owner)
    }
}

/// One cell: words, a figure, or nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ExportCell {
    Text { value: String },
    Number { value: f64 },
    Empty,
}

fn text(value: &str) -> ExportCell {
    if value.is_empty() {
        ExportCell::Empty
    } else {
        ExportCell::Text {
            value: value.to_string(),
        }
    }
}

fn number(value: Option<f64>) -> ExportCell {
    match value {
        Some(value) if value.is_finite() => ExportCell::Number { value },
        _ => ExportCell::Empty,
    }
}

/// A table to be written: its name, its headings, and its rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ExportTable {
    pub title: String,
    pub headings: Vec<String>,
    pub rows: Vec<Vec<ExportCell>>,
}

/// The part of a holding's value that a quantity of it is, in the view's
/// currency; a debt counts below nothing.
fn worth(holding: &HoldingView, quantity: f64) -> Option<f64> {
    let whole = holding.value?;
    if holding.quantity == 0.0 {
        return None;
    }
    let sign = if holding.debt { -1.0 } else { 1.0 };
    Some(sign * whole * quantity / holding.quantity)
}

/// A holding's lots that the filter takes. A fee holds nothing.
fn lots<'a>(holding: &'a HoldingView, filter: &ExportFilter) -> Vec<&'a LotView> {
    holding
        .lots
        .iter()
        .filter(|lot| filter.takes(&lot.account, &lot.owner))
        .collect()
}

/// The table of one kind for the portfolio as it is shown, narrowed to the
/// owners and accounts picked.
pub fn table(view: &PortfolioView, kind: ExportKind, filter: &ExportFilter) -> ExportTable {
    let money = &view.view_currency;
    let head = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    match kind {
        ExportKind::Positions => {
            let mut rows = Vec::new();
            for holding in &view.holdings {
                let own = lots(holding, filter);
                // One row for each account and owner it is held in.
                let mut places: Vec<(&str, &str)> = Vec::new();
                for lot in own.iter().filter(|l| !l.fee) {
                    let place = (lot.account.as_str(), lot.owner.as_str());
                    if !places.contains(&place) {
                        places.push(place);
                    }
                }
                for (account, owner) in places {
                    let here: Vec<&&LotView> = own
                        .iter()
                        .filter(|l| l.account == account && l.owner == owner)
                        .collect();
                    let quantity: f64 = here
                        .iter()
                        .filter(|l| !l.fee)
                        .filter_map(|l| l.quantity)
                        .sum();
                    let cost: Option<f64> = here.iter().map(|l| l.cost_basis).sum();
                    let value = worth(holding, quantity);
                    let gain = (holding.currency == *money)
                        .then(|| Some(value? - cost? * if holding.debt { -1.0 } else { 1.0 }))
                        .flatten();
                    rows.push(vec![
                        text(account),
                        text(owner),
                        text(&holding.key),
                        text(&holding.name),
                        text(&holding.asset_type),
                        text(&holding.subtype),
                        number(Some(quantity)),
                        number(holding.price),
                        text(&holding.price_currency),
                        number(value),
                        number(cost),
                        text(&holding.currency),
                        number(gain),
                        text(here.first().map_or("", |l| l.tax_treatment.as_str())),
                    ]);
                }
            }
            ExportTable {
                title: "Positions".into(),
                headings: vec![
                    "Account".into(),
                    "Owner".into(),
                    "Symbol".into(),
                    "Name".into(),
                    "Asset type".into(),
                    "Subtype".into(),
                    "Quantity".into(),
                    "Price".into(),
                    "Price currency".into(),
                    format!("Value ({money})"),
                    "Cost".into(),
                    "Cost currency".into(),
                    format!("Gain ({money})"),
                    "Tax treatment".into(),
                ],
                rows,
            }
        }
        ExportKind::Lots => {
            let mut rows = Vec::new();
            for holding in &view.holdings {
                for lot in lots(holding, filter) {
                    let quantity = lot.quantity.filter(|_| !lot.fee);
                    rows.push(vec![
                        text(&lot.account),
                        text(&lot.owner),
                        text(&holding.key),
                        text(&holding.name),
                        text(&holding.asset_type),
                        text(lot.purchase_date.as_deref().unwrap_or("")),
                        number(quantity),
                        number(lot.cost_basis),
                        text(&holding.currency),
                        number(quantity.and_then(|q| worth(holding, q))),
                        text(if lot.fee { "Fee or tax" } else { "" }),
                        text(&lot.note),
                    ]);
                }
            }
            ExportTable {
                title: "Lots".into(),
                headings: vec![
                    "Account".into(),
                    "Owner".into(),
                    "Symbol".into(),
                    "Name".into(),
                    "Asset type".into(),
                    "Date bought".into(),
                    "Quantity".into(),
                    "Cost".into(),
                    "Cost currency".into(),
                    format!("Value ({money})"),
                    "Kind".into(),
                    "Note".into(),
                ],
                rows,
            }
        }
        ExportKind::Transactions => {
            // (day, row): what is held was bought; what was sold was bought
            // and sold.
            let mut found: Vec<(String, Vec<ExportCell>)> = Vec::new();
            let row = |day: &str,
                       kind: &str,
                       account: &str,
                       owner: &str,
                       symbol: &str,
                       name: &str,
                       quantity: Option<f64>,
                       amount: Option<f64>,
                       currency: &str| {
                (
                    day.to_string(),
                    vec![
                        text(day),
                        text(kind),
                        text(account),
                        text(owner),
                        text(symbol),
                        text(name),
                        number(quantity),
                        number(amount),
                        text(currency),
                    ],
                )
            };
            for holding in &view.holdings {
                for lot in lots(holding, filter) {
                    found.push(row(
                        lot.purchase_date.as_deref().unwrap_or(""),
                        if lot.fee { "Fee or tax" } else { "Buy" },
                        &lot.account,
                        &lot.owner,
                        &holding.key,
                        &holding.name,
                        lot.quantity.filter(|_| !lot.fee),
                        lot.cost_basis,
                        &holding.currency,
                    ));
                }
            }
            for sold in view
                .closed
                .iter()
                .filter(|c| filter.takes(&c.account, &c.owner))
            {
                found.push(row(
                    sold.purchase_date.as_deref().unwrap_or(""),
                    "Buy",
                    &sold.account,
                    &sold.owner,
                    &sold.holding,
                    &sold.name,
                    Some(sold.quantity),
                    sold.cost,
                    &sold.currency,
                ));
                found.push(row(
                    &sold.sale_date,
                    "Sell",
                    &sold.account,
                    &sold.owner,
                    &sold.holding,
                    &sold.name,
                    Some(sold.quantity),
                    Some(sold.proceeds),
                    &sold.currency,
                ));
            }
            // The latest first; what has no day last.
            found.sort_by(|a, b| match (a.0.is_empty(), b.0.is_empty()) {
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => b.0.cmp(&a.0),
            });
            ExportTable {
                title: "Transactions".into(),
                headings: head(&[
                    "Date", "Type", "Account", "Owner", "Symbol", "Name", "Quantity", "Amount",
                    "Currency",
                ]),
                rows: found.into_iter().map(|(_, row)| row).collect(),
            }
        }
        ExportKind::Income => {
            let accounts: Vec<&str> = view.accounts.iter().map(|a| a.name.as_str()).collect();
            let mut found: Vec<(String, Vec<ExportCell>)> = Vec::new();
            for holding in &view.holdings {
                // Only of what the filter holds some of.
                if lots(holding, filter).is_empty() {
                    continue;
                }
                for paid in &holding.distributions {
                    // A payment recorded for an account has its name as the
                    // note: it goes with that account.
                    let of_account = accounts
                        .iter()
                        .find(|a| a.eq_ignore_ascii_case(paid.note.trim()))
                        .copied();
                    if of_account.is_some_and(|a| !ExportFilter::has(&filter.accounts, a)) {
                        continue;
                    }
                    found.push((
                        paid.date.clone(),
                        vec![
                            text(&paid.date),
                            text(of_account.unwrap_or("")),
                            text(&holding.key),
                            text(&holding.name),
                            text(&paid.kind),
                            number(Some(paid.amount)),
                            text(&holding.currency),
                            text(if of_account.is_some() { "" } else { &paid.note }),
                        ],
                    ));
                }
            }
            found.sort_by(|a, b| b.0.cmp(&a.0));
            ExportTable {
                title: "Income".into(),
                headings: head(&[
                    "Date", "Account", "Symbol", "Name", "Kind", "Amount", "Currency", "Note",
                ]),
                rows: found.into_iter().map(|(_, row)| row).collect(),
            }
        }
    }
}

/// How each holding has done: what was put in, what it is worth, what it has
/// paid, the gain and the return, as the Performance page works them out,
/// with a line for the whole at the end. `from` is the first day of the
/// period; none measures each lot from the day it was bought. Lots that
/// cannot be measured (no day, no cost) are not in it, as on that page.
pub fn performance(
    view: &PortfolioView,
    history: Option<&crate::history::History>,
    filter: &ExportFilter,
    from: Option<&str>,
    today: i64,
) -> ExportTable {
    use crate::performance::{Cut, HiddenLabel, PerformanceQuery};
    // The owners and accounts not picked are left out of the figures.
    let mut hidden: Vec<HiddenLabel> = Vec::new();
    for lot in view.holdings.iter().flat_map(|h| h.lots.iter()) {
        for (cut, label, wanted) in [
            (Cut::Account, lot.account.trim(), &filter.accounts),
            (Cut::Owner, lot.owner.trim(), &filter.owners),
        ] {
            if !ExportFilter::has(wanted, label)
                && !hidden.iter().any(|h| h.cut == cut && h.label == label)
            {
                hidden.push(HiddenLabel {
                    cut,
                    label: label.to_string(),
                });
            }
        }
    }
    let query = PerformanceQuery {
        from: from.map(str::to_string),
        to: None,
        by: Cut::Holding,
        hidden,
        with_sold: false,
    };
    let result = crate::performance::performance(view, history, &query, today);
    let line = |symbol: &str, name: &str, m: &crate::performance::Measure| {
        vec![
            text(symbol),
            text(name),
            text(m.since.as_deref().unwrap_or("")),
            number(Some(m.money_in)),
            number(Some(m.value)),
            number(Some(m.income)),
            number(Some(m.gain)),
            number(m.simple_pct),
            number(m.annual_pct),
        ]
    };
    let mut rows = Vec::new();
    for row in result.groups.iter().flat_map(|g| g.holdings.iter()) {
        let symbol = view
            .holdings
            .iter()
            .find(|h| h.id == row.holding_id)
            .map_or("", |h| h.key.as_str());
        rows.push(line(symbol, &row.name, &row.measure));
    }
    if !rows.is_empty() {
        rows.push(line("", "Total", &result.total));
    }
    let money = &view.view_currency;
    ExportTable {
        title: "Performance".into(),
        headings: vec![
            "Symbol".into(),
            "Name".into(),
            "Measured from".into(),
            format!("Start and added ({money})"),
            format!("Value ({money})"),
            format!("Income ({money})"),
            format!("Gain ({money})"),
            "Return %".into(),
            "A year %".into(),
        ],
        rows,
    }
}

/// A figure as a file holds it: no grouping, a point for the decimals, and
/// no more of them than it has.
fn plain(value: f64) -> String {
    let rounded = (value * 1e8).round() / 1e8;
    let text = format!("{rounded:.8}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.to_string()
    }
}

/// The table as CSV: commas between cells, quotes round a cell that has a
/// comma, a quote or a line break in it, and a mark at the start so that
/// spreadsheet programs read its letters as they are.
pub fn csv(table: &ExportTable) -> String {
    let quoted = |cell: &str| {
        if cell.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", cell.replace('"', "\"\""))
        } else {
            cell.to_string()
        }
    };
    let mut out = String::from("\u{feff}");
    out.push_str(
        &table
            .headings
            .iter()
            .map(|h| quoted(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push_str("\r\n");
    for row in &table.rows {
        let cells: Vec<String> = row
            .iter()
            .map(|cell| match cell {
                ExportCell::Text { value } => quoted(value),
                ExportCell::Number { value } => plain(*value),
                ExportCell::Empty => String::new(),
            })
            .collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

// MARK: A spreadsheet file

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A zip archive of files stored as they are, which is all a spreadsheet
/// file needs to be.
fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let header = |signature: u32, extra: &[u8]| {
            let mut h = Vec::new();
            h.extend(signature.to_le_bytes());
            h.extend(extra);
            h.extend(20u16.to_le_bytes()); // version needed
            h.extend(0u16.to_le_bytes()); // flags
            h.extend(0u16.to_le_bytes()); // stored
            h.extend(0u16.to_le_bytes()); // time
            h.extend(0x21u16.to_le_bytes()); // date: 1980-01-01
            h.extend(crc.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes()); // extra length
            h
        };
        out.extend(header(0x0403_4b50, &[]));
        out.extend(name.as_bytes());
        out.extend(data);
        let mut entry = header(0x0201_4b50, &20u16.to_le_bytes());
        entry.extend(0u16.to_le_bytes()); // comment length
        entry.extend(0u16.to_le_bytes()); // disk
        entry.extend(0u16.to_le_bytes()); // internal attributes
        entry.extend(0u32.to_le_bytes()); // external attributes
        entry.extend(offset.to_le_bytes());
        entry.extend(name.as_bytes());
        directory.extend(entry);
    }
    let start = out.len() as u32;
    let count = files.len() as u16;
    out.extend(&directory);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn escaped(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// The letters of a column: A, B, ... Z, AA.
fn column(index: usize) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let rest = (n - 1) % 26;
        out.insert(0, (b'A' + rest as u8) as char);
        n = (n - 1) / 26;
    }
    out
}

/// The tables as one spreadsheet file (XLSX), a sheet for each, its
/// headings in bold. Figures are figures, so that they can be added up.
pub fn xlsx(tables: &[ExportTable]) -> Vec<u8> {
    let sheet = |table: &ExportTable| -> String {
        let cell = |at: (usize, usize), value: &ExportCell, bold: bool| -> String {
            let place = format!("{}{}", column(at.1), at.0 + 1);
            let style = if bold { " s=\"1\"" } else { "" };
            match value {
                ExportCell::Text { value } => format!(
                    "<c r=\"{place}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    escaped(value)
                ),
                ExportCell::Number { value } => {
                    format!("<c r=\"{place}\"{style}><v>{}</v></c>", plain(*value))
                }
                ExportCell::Empty => String::new(),
            }
        };
        let mut rows = String::new();
        let top: String = table
            .headings
            .iter()
            .enumerate()
            .map(|(at, h)| cell((0, at), &text(h), true))
            .collect();
        rows.push_str(&format!("<row r=\"1\">{top}</row>"));
        for (index, row) in table.rows.iter().enumerate() {
            let cells: String = row
                .iter()
                .enumerate()
                .map(|(at, value)| cell((index + 1, at), value, false))
                .collect();
            rows.push_str(&format!("<row r=\"{}\">{cells}</row>", index + 2));
        }
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>\
<sheetData>{rows}</sheetData></worksheet>"
        )
    };
    // A sheet's name: thirty-one characters at most, and none of these.
    let named = |title: &str, index: usize| -> String {
        let clean: String = title
            .chars()
            .filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
            .take(31)
            .collect();
        if clean.trim().is_empty() {
            format!("Sheet{}", index + 1)
        } else {
            clean
        }
    };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut types = String::new();
    let mut sheets = String::new();
    let mut links = String::new();
    for (index, table) in tables.iter().enumerate() {
        let n = index + 1;
        types.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
        sheets.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            escaped(&named(&table.title, index))
        ));
        links.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }
    let styles = tables.len() + 1;
    files.push((
        "[Content_Types].xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
{types}</Types>"
        )
        .into_bytes(),
    ));
    files.push((
        "_rels/.rels".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
</Relationships>"
            .as_bytes()
            .to_vec(),
    ));
    files.push((
        "xl/workbook.xml".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets>{sheets}</sheets></workbook>"
        )
        .into_bytes(),
    ));
    files.push((
        "xl/_rels/workbook.xml.rels".into(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
{links}<Relationship Id=\"rId{styles}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
</Relationships>"
        )
        .into_bytes(),
    ));
    files.push((
        "xl/styles.xml".into(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>\
</styleSheet>"
            .as_bytes()
            .to_vec(),
    ));
    for (index, table) in tables.iter().enumerate() {
        files.push((
            format!("xl/worksheets/sheet{}.xml", index + 1),
            sheet(table).into_bytes(),
        ));
    }
    zip(&files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PortfolioView {
        let day = crate::dates::parse_iso("2026-12-04").unwrap();
        crate::sample::sample(day).unwrap().0
    }

    fn figure(cell: &ExportCell) -> f64 {
        match cell {
            ExportCell::Number { value } => *value,
            _ => 0.0,
        }
    }

    fn words(cell: &ExportCell) -> &str {
        match cell {
            ExportCell::Text { value } => value,
            _ => "",
        }
    }

    #[test]
    fn positions_add_up_to_the_net_worth() {
        let view = sample();
        let all = table(&view, ExportKind::Positions, &ExportFilter::default());
        assert_eq!(all.headings.len(), all.rows[0].len());
        let value: f64 = all.rows.iter().map(|row| figure(&row[9])).sum();
        // Everything valued, debts below nothing: what the Overview's headline says.
        assert!((value - (view.assets - view.debts)).abs() < 1.0, "{value}");
        // A holding in two accounts has a row for each.
        let lots = table(&view, ExportKind::Lots, &ExportFilter::default());
        assert!(lots.rows.len() >= all.rows.len());
    }

    #[test]
    fn owners_and_accounts_narrow_every_table() {
        let view = sample();
        let owner = view.owners.first().cloned().expect("the sample has owners");
        let filter = ExportFilter {
            owners: vec![owner.to_uppercase()],
            accounts: Vec::new(),
        };
        for kind in [
            ExportKind::Positions,
            ExportKind::Lots,
            ExportKind::Transactions,
        ] {
            let all = table(&view, kind, &ExportFilter::default());
            let some = table(&view, kind, &filter);
            assert!(
                !some.rows.is_empty() && some.rows.len() < all.rows.len(),
                "{kind:?}"
            );
            let column = all.headings.iter().position(|h| h == "Owner").unwrap();
            assert!(some.rows.iter().all(|row| words(&row[column]) == owner));
        }
        // An account nobody has gives tables with their headings and no rows.
        let none = ExportFilter {
            owners: Vec::new(),
            accounts: vec!["No such account".into()],
        };
        assert!(table(&view, ExportKind::Lots, &none).rows.is_empty());
        assert!(table(&view, ExportKind::Income, &none).rows.is_empty());
    }

    #[test]
    fn performance_lists_each_holding_and_ends_with_the_whole() {
        let day = crate::dates::parse_iso("2026-12-04").unwrap();
        let (view, history) = crate::sample::sample(day).unwrap();
        let all = performance(&view, Some(&history), &ExportFilter::default(), None, day);
        assert_eq!(all.headings.len(), all.rows[0].len());
        let total = all.rows.last().unwrap();
        assert_eq!(words(&total[1]), "Total");
        // The whole is the sum of its parts: what was put in, and the gain.
        for column in [3, 6] {
            let parts: f64 = all.rows[..all.rows.len() - 1]
                .iter()
                .map(|row| figure(&row[column]))
                .sum();
            assert!(
                (parts - figure(&total[column])).abs() < 1.0,
                "column {column}"
            );
        }
        // One owner's is less than everyone's.
        let owner = view.owners.first().cloned().unwrap();
        let one = performance(
            &view,
            Some(&history),
            &ExportFilter {
                owners: vec![owner],
                accounts: Vec::new(),
            },
            None,
            day,
        );
        assert!(figure(&one.rows.last().unwrap()[4]) < figure(&total[4]));
    }

    #[test]
    fn transactions_run_from_the_latest_back_with_the_undated_last() {
        let view = sample();
        let moves = table(&view, ExportKind::Transactions, &ExportFilter::default());
        let days: Vec<&str> = moves.rows.iter().map(|row| words(&row[0])).collect();
        let dated: Vec<&&str> = days.iter().filter(|d| !d.is_empty()).collect();
        assert!(dated.windows(2).all(|two| two[0] >= two[1]));
        if let Some(first_blank) = days.iter().position(|d| d.is_empty()) {
            assert!(days[first_blank..].iter().all(|d| d.is_empty()));
        }
        assert!(moves
            .rows
            .iter()
            .all(|row| ["Buy", "Sell", "Fee or tax"].contains(&words(&row[1]))));
    }

    #[test]
    fn a_csv_quotes_what_needs_it_and_writes_figures_plainly() {
        let made = ExportTable {
            title: "Made up".into(),
            headings: vec!["Name".into(), "Amount, in all".into()],
            rows: vec![
                vec![text("Fund \"A\", class 1"), number(Some(1234.5))],
                vec![text("Plain"), number(Some(-0.1 - 0.2))],
                vec![ExportCell::Empty, number(None)],
            ],
        };
        assert_eq!(
            csv(&made),
            "\u{feff}Name,\"Amount, in all\"\r\n\"Fund \"\"A\"\", class 1\",1234.5\r\nPlain,-0.3\r\n,\r\n"
        );
    }

    #[test]
    fn a_spreadsheet_file_is_a_zip_with_a_sheet_for_each_table() {
        let view = sample();
        let tables = [
            table(&view, ExportKind::Positions, &ExportFilter::default()),
            table(&view, ExportKind::Income, &ExportFilter::default()),
        ];
        let file = xlsx(&tables);
        assert_eq!(&file[..4], b"PK\x03\x04");
        let has = |needle: &str| file.windows(needle.len()).any(|w| w == needle.as_bytes());
        // Stored as they are, so the names and the cells can be found in it.
        assert!(has("xl/worksheets/sheet1.xml") && has("xl/worksheets/sheet2.xml"));
        assert!(has("<sheet name=\"Positions\"") && has("<sheet name=\"Income\""));
        assert!(has("t=\"inlineStr\"") && has("<v>"));
        // The end of the archive counts its files.
        let end = file.len() - 22;
        assert_eq!(&file[end..end + 4], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([file[end + 10], file[end + 11]]), 7);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(
            (column(0), column(25), column(26), column(27)),
            ("A".into(), "Z".into(), "AA".into(), "AB".into())
        );
    }
}
