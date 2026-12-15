//! Planning repairs to the layout and to row identity.
//!
//! Everything here is pure: it looks at a parsed spreadsheet and returns the
//! requests that would fix it plus a description of each fix. Nothing in a
//! plan deletes a non-blank row or merges rows.

use crate::error::{Error, Result};
use crate::layout::{self, meta, setting, tab, TabSpec, SCHEMA_VERSION};
use crate::raw::{Row, Spreadsheet, Tab, DATA_TABS};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// One fix the app applied, for the sync report. Rows are 1-based, as shown
/// in the sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum Repair {
    /// The spreadsheet had lost its schema version tag.
    SchemaTagged,
    /// A tab had lost its tag and was recognised by its title or headers.
    TabRetagged { tab: String, title: String },
    /// A tab the app can rebuild (Rates, Settings) was missing.
    TabRecreated { tab: String },
    /// Two tabs carried the same tag; the later one was untagged, not deleted.
    DuplicateTabUntagged { tab: String, title: String },
    /// A column had lost its tag and was recognised by its header.
    ColumnRetagged { tab: String, column: String },
    /// A column was missing and was added at the end.
    ColumnAdded { tab: String, column: String },
    /// Two columns carried the same tag; the later one was untagged.
    DuplicateColumnUntagged { tab: String, column: String },
    /// A row the user typed got an id.
    IdAssigned { tab: String, row: usize, id: String },
    /// A row's id cell was overwritten or cleared and was put back.
    IdCellRestored { tab: String, row: usize, id: String },
    /// A row carried a valid id in its cell but no tag, and was tagged with it.
    IdTagRestored { tab: String, row: usize, id: String },
    /// Tags left behind on now-empty rows were removed.
    StaleRowTagsRemoved { tab: String, count: usize },
    /// A lot named a holding that no longer exists under that name; the holding
    /// had been renamed in the sheet and the lot was pointed at the new name.
    LotRelinked { row: usize, holding: String },
    /// Formulas the app owns (name, day change, quote currency, trade time)
    /// were written or put back on this many cells.
    FormulasRestored { count: usize },
    /// Rows missing from the Settings tab were added.
    SettingsAdded { keys: Vec<String> },
    /// Exchange-rate rows were added for currencies now in use.
    RatesAdded { currencies: Vec<String> },
}

impl std::fmt::Display for Repair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Repair::SchemaTagged => write!(f, "Restored the spreadsheet's version tag."),
            Repair::TabRetagged { tab, title } => {
                write!(f, "Recognised the tab \"{title}\" as {tab} again.")
            }
            Repair::TabRecreated { tab } => {
                write!(f, "The {tab} tab was missing and was created again.")
            }
            Repair::DuplicateTabUntagged { tab, title } => {
                write!(
                    f,
                    "Two tabs were marked as {tab}; \"{title}\" is no longer used by the app."
                )
            }
            Repair::ColumnRetagged { tab, column } => {
                write!(f, "Recognised the {column} column in {tab} again.")
            }
            Repair::ColumnAdded { tab, column } => write!(
                f,
                "The {column} column was missing from {tab} and was added."
            ),
            Repair::DuplicateColumnUntagged { tab, column } => {
                write!(
                    f,
                    "Two columns in {tab} were marked as {column}; the copy is no longer used."
                )
            }
            Repair::IdAssigned { tab, row, .. } => {
                write!(f, "Started tracking row {row} of {tab}.")
            }
            Repair::IdCellRestored { tab, row, .. } => {
                write!(f, "Put back the ID on row {row} of {tab}.")
            }
            Repair::IdTagRestored { tab, row, .. } => {
                write!(f, "Re-linked row {row} of {tab} to its ID.")
            }
            Repair::StaleRowTagsRemoved { tab, count } => {
                write!(f, "Cleaned up {count} empty rows in {tab}.")
            }
            Repair::LotRelinked { row, holding } => {
                write!(
                    f,
                    "Lot on row {row} now points at \"{holding}\", which was renamed."
                )
            }
            Repair::FormulasRestored { count } => write!(f, "Wrote {count} price-related cells."),
            Repair::SettingsAdded { keys } => {
                write!(f, "Added missing settings: {}.", keys.join(", "))
            }
            Repair::RatesAdded { currencies } => {
                write!(f, "Added exchange rates for {}.", currencies.join(", "))
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// Requests for one atomic `batchUpdate`.
    pub requests: Vec<Value>,
    pub repairs: Vec<Repair>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    pub fn extend(&mut self, other: Plan) {
        self.requests.extend(other.requests);
        self.repairs.extend(other.repairs);
    }
}

/// A tab that carries no tab tag, described well enough to recognise it.
#[derive(Debug, Clone, PartialEq)]
pub struct UntaggedTab {
    pub sheet_id: i64,
    pub title: String,
    pub headers: Vec<String>,
}

/// What the rest of the spreadsheet looks like. Only needed when a data tab
/// is missing from the normal read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Surroundings {
    pub untagged: Vec<UntaggedTab>,
    /// Every sheet id in use, so a recreated tab gets a fresh one.
    pub sheet_ids: Vec<i64>,
}

/// Data tabs the read did not return.
pub fn missing_tabs(sheet: &Spreadsheet) -> Vec<&'static str> {
    DATA_TABS
        .iter()
        .copied()
        .filter(|key| sheet.tab(key).is_none())
        .collect()
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn header_matches(spec: &TabSpec, headers: &[String]) -> usize {
    spec.columns
        .iter()
        .filter(|c| headers.iter().any(|h| same(h, c.header) || same(h, c.key)))
        .count()
}

fn schema_plan(sheet: &Spreadsheet, plan: &mut Plan) -> Result<()> {
    let too_new = |found: u32| {
        Err(Error::SchemaTooNew {
            found,
            supported: SCHEMA_VERSION,
        })
    };
    let tag = sheet.meta(meta::SCHEMA);
    match tag.and_then(|m| m.value.parse::<u32>().ok()) {
        Some(found) if found > SCHEMA_VERSION => return too_new(found),
        Some(_) => return Ok(()),
        None => {}
    }
    // No usable tag. The Settings tab keeps a copy of the version.
    let from_settings = sheet.tab(tab::SETTINGS).and_then(|t| {
        let (key, value) = (t.column("key")?, t.column("value")?);
        t.data_rows()
            .find(|r| r.cell(key).text().as_deref() == Some(setting::SCHEMA_VERSION))
            .and_then(|r| r.cell(value).number())
    });
    if let Some(found) = from_settings
        .map(|n| n as u32)
        .filter(|v| *v > SCHEMA_VERSION)
    {
        return too_new(found);
    }
    plan.requests.push(match tag {
        Some(unreadable) => {
            layout::update_metadata_request(unreadable.id, &SCHEMA_VERSION.to_string())
        }
        None => layout::schema_metadata_request(),
    });
    plan.repairs.push(Repair::SchemaTagged);
    Ok(())
}

fn columns_plan(spec: &TabSpec, tab: &Tab, plan: &mut Plan) {
    let headers = tab.headers();
    let mut claimed = HashSet::new();
    let mut to_add = Vec::new();
    for column in spec.columns {
        let tagged = tab.columns_tagged(column.key);
        for (_, metadata_id) in tagged.iter().skip(1) {
            plan.requests
                .push(layout::delete_metadata_request(*metadata_id));
            plan.repairs.push(Repair::DuplicateColumnUntagged {
                tab: spec.key.into(),
                column: column.key.into(),
            });
        }
        if !tagged.is_empty() {
            continue;
        }
        let by_header = (0..tab.column_count).find(|i| {
            !tab.is_column_tagged(*i)
                && !claimed.contains(i)
                && (same(&headers[*i], column.header) || same(&headers[*i], column.key))
        });
        match by_header {
            Some(index) => {
                claimed.insert(index);
                plan.requests.push(layout::column_metadata_request(
                    tab.sheet_id,
                    index,
                    column.key,
                ));
                plan.repairs.push(Repair::ColumnRetagged {
                    tab: spec.key.into(),
                    column: column.key.into(),
                });
            }
            None => to_add.push(column),
        }
    }
    if to_add.is_empty() {
        return;
    }
    plan.requests.push(json!({"appendDimension": {
        "sheetId": tab.sheet_id, "dimension": "COLUMNS", "length": to_add.len(),
    }}));
    for (offset, column) in to_add.into_iter().enumerate() {
        let index = tab.column_count + offset;
        plan.requests.push(layout::set_text_request(
            tab.sheet_id,
            0,
            index,
            column.header,
            true,
        ));
        plan.requests.push(layout::column_metadata_request(
            tab.sheet_id,
            index,
            column.key,
        ));
        plan.repairs.push(Repair::ColumnAdded {
            tab: spec.key.into(),
            column: column.key.into(),
        });
    }
}

/// Plans the fixes that bring the data tabs back to the expected layout.
///
/// An empty plan means the layout is sound. A non-empty plan must be applied
/// and the spreadsheet read again before planning anything else, because a
/// re-tagged tab only shows its columns on the next read.
///
/// Fails without a plan when the spreadsheet is from a newer app, or when
/// Holdings or Lots is gone: those hold the user's data and are never rebuilt
/// without asking.
pub fn plan_layout(sheet: &Spreadsheet, around: &Surroundings) -> Result<Plan> {
    let mut plan = Plan::default();
    schema_plan(sheet, &mut plan)?;

    let mut used_untagged = HashSet::new();
    let mut next_sheet_id = around.sheet_ids.iter().copied().max().unwrap_or(0) + 1;
    for key in DATA_TABS {
        let spec = layout::tab_spec(key).expect("data tabs have specs");
        let mut tagged = sheet.tabs_tagged(key);
        let first = tagged.next();
        for duplicate in tagged {
            for entry in duplicate.meta.iter().filter(|m| m.key == meta::TAB) {
                plan.requests
                    .push(layout::delete_metadata_request(entry.id));
            }
            plan.repairs.push(Repair::DuplicateTabUntagged {
                tab: spec.key.into(),
                title: duplicate.title.clone(),
            });
        }
        if let Some(tab) = first {
            columns_plan(spec, tab, &mut plan);
            continue;
        }

        // Not tagged anywhere. Look for a tab that is recognisably it.
        let candidate = around
            .untagged
            .iter()
            .filter(|t| !used_untagged.contains(&t.sheet_id))
            .map(|t| (header_matches(spec, &t.headers), t))
            .filter(|(matches, t)| {
                (same(&t.title, spec.title) && *matches >= 1)
                    || (*matches >= 2 && matches * 2 >= spec.columns.len())
            })
            // Best match wins; the earliest tab wins a tie.
            .fold(
                None,
                |best: Option<(usize, &UntaggedTab)>, current| match best {
                    Some(b) if b.0 >= current.0 => Some(b),
                    _ => Some(current),
                },
            );
        match candidate {
            Some((_, found)) => {
                used_untagged.insert(found.sheet_id);
                plan.requests
                    .push(layout::tab_metadata_request(found.sheet_id, spec.key));
                plan.repairs.push(Repair::TabRetagged {
                    tab: spec.key.into(),
                    title: found.title.clone(),
                });
            }
            None if matches!(*key, tab::HOLDINGS | tab::LOTS) => {
                return Err(Error::LayoutNeedsDecision(format!(
                    "the {} tab is missing",
                    spec.title
                )));
            }
            None => {
                plan.requests
                    .push(layout::add_tab_request(spec, next_sheet_id));
                plan.requests.extend(layout::tab_setup_requests(
                    spec,
                    next_sheet_id,
                    "USD",
                    "repair",
                ));
                plan.repairs.push(Repair::TabRecreated {
                    tab: spec.key.into(),
                });
                next_sheet_id += 1;
            }
        }
    }
    Ok(plan)
}

/// How rows of one tab are identified.
pub struct IdentitySpec {
    pub tab: &'static str,
    /// Metadata key that carries the row's id.
    pub row_key: &'static str,
    pub prefix: &'static str,
    /// Other row metadata that should not outlive the row's content.
    pub companion_keys: &'static [&'static str],
}

pub const HOLDING_IDS: IdentitySpec = IdentitySpec {
    tab: tab::HOLDINGS,
    row_key: meta::HOLDING_ROW,
    prefix: "h_",
    companion_keys: &[],
};
pub const ACCOUNT_IDS: IdentitySpec = IdentitySpec {
    tab: tab::ACCOUNTS,
    row_key: meta::ACCOUNT_ROW,
    prefix: "a_",
    companion_keys: &[],
};
pub const LOT_IDS: IdentitySpec = IdentitySpec {
    tab: tab::LOTS,
    row_key: meta::LOT_ROW,
    prefix: "l_",
    companion_keys: &[meta::LOT_HOLDING],
};

/// True for ids of the shape the app issues: prefix plus 3 to 16 of `a-z0-9`.
pub fn is_well_formed(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|rest| {
        (3..=16).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Identity {
    pub plan: Plan,
    /// The id of every non-blank row, by zero-based row index, as it will be
    /// once the plan is applied.
    pub ids: BTreeMap<usize, String>,
}

/// Decides which id each row has and plans the writes that make the id cell
/// and the row tag agree.
///
/// A row tag follows its row through sorts, inserts and moves, but a paste
/// replaces cell contents and leaves the tag behind, and cutting cells does
/// the reverse. So the two are reconciled, in this order:
///
/// 1. Tag and id cell agree: settled.
/// 2. A row with no tag whose id cell holds a well-formed id that no
///    non-blank row is tagged with, and that no other untagged row claims,
///    takes that id. (Cells cut and pasted to another row; a row whose
///    tagging was interrupted.)
/// 3. A row whose tag is still free keeps it and its id cell is rewritten.
///    (The id column was pasted over, sorted alone, or cleared.)
/// 4. Any other non-blank row gets a new id. (Rows the user typed or copied.)
/// 5. Tags on blank rows are removed.
pub fn plan_identity(
    tab: &Tab,
    spec: &IdentitySpec,
    new_id: &mut dyn FnMut() -> String,
) -> Identity {
    let mut out = Identity::default();
    let Some(id_column) = tab.column("id") else {
        return out;
    };
    let name = || spec.tab.to_string();
    let (blank, rows): (Vec<&Row>, Vec<&Row>) = tab
        .data_rows()
        .partition(|r| r.is_blank_except(&[id_column]));

    let cell_id = |row: &Row| {
        row.cell(id_column)
            .text()
            .filter(|text| is_well_formed(text, spec.prefix))
    };
    // The first non-blank row tagged with an id owns that tag.
    let mut tag_owner: HashMap<&str, usize> = HashMap::new();
    for row in &rows {
        if let Some(tag) = row.meta(spec.row_key) {
            tag_owner.entry(tag.value.as_str()).or_insert(row.index);
        }
    }
    let own_tag = |row: &Row| -> Option<String> {
        let value = row.meta(spec.row_key)?.value.as_str();
        (tag_owner.get(value) == Some(&row.index)).then(|| value.to_string())
    };

    let mut taken: HashSet<String> = HashSet::new();
    let mut assigned: BTreeMap<usize, (String, Option<Repair>)> = BTreeMap::new();

    // 1. Tag and cell agree.
    for row in &rows {
        if let (Some(tag), Some(cell)) = (own_tag(row), cell_id(row)) {
            if tag == cell {
                taken.insert(cell.clone());
                assigned.insert(row.index, (cell, None));
            }
        }
    }
    // 2. Untagged rows follow their id cell.
    let mut claims: HashMap<String, usize> = HashMap::new();
    for row in rows.iter().filter(|r| own_tag(r).is_none()) {
        if let Some(cell) = cell_id(row) {
            *claims.entry(cell).or_default() += 1;
        }
    }
    for row in rows.iter().filter(|r| own_tag(r).is_none()) {
        if assigned.contains_key(&row.index) {
            continue;
        }
        if let Some(cell) = cell_id(row) {
            if claims[&cell] == 1
                && !taken.contains(&cell)
                && !tag_owner.contains_key(cell.as_str())
            {
                taken.insert(cell.clone());
                let repair = Repair::IdTagRestored {
                    tab: name(),
                    row: row.index + 1,
                    id: cell.clone(),
                };
                assigned.insert(row.index, (cell, Some(repair)));
            }
        }
    }
    // 3. Tagged rows keep their tag.
    for row in &rows {
        if assigned.contains_key(&row.index) {
            continue;
        }
        if let Some(tag) = own_tag(row).filter(|tag| !taken.contains(tag)) {
            taken.insert(tag.clone());
            let repair = Repair::IdCellRestored {
                tab: name(),
                row: row.index + 1,
                id: tag.clone(),
            };
            assigned.insert(row.index, (tag, Some(repair)));
        }
    }
    // 4. Everything else is new.
    for row in &rows {
        if assigned.contains_key(&row.index) {
            continue;
        }
        let id = loop {
            let candidate = new_id();
            if !taken.contains(&candidate) && !tag_owner.contains_key(candidate.as_str()) {
                break candidate;
            }
        };
        taken.insert(id.clone());
        let repair = Repair::IdAssigned {
            tab: name(),
            row: row.index + 1,
            id: id.clone(),
        };
        assigned.insert(row.index, (id, Some(repair)));
    }

    // Make the sheet agree with the decisions.
    for row in &rows {
        let (id, repair) = &assigned[&row.index];
        if row.cell(id_column).text().as_deref() != Some(id.as_str()) {
            out.plan.requests.push(layout::set_text_request(
                tab.sheet_id,
                row.index,
                id_column,
                id,
                false,
            ));
        }
        let mut tags = row.meta.iter().filter(|m| m.key == spec.row_key);
        match tags.next() {
            None => out.plan.requests.push(layout::row_metadata_request(
                tab.sheet_id,
                row.index,
                spec.row_key,
                id,
            )),
            Some(tag) if tag.value != *id => out
                .plan
                .requests
                .push(layout::update_metadata_request(tag.id, id)),
            Some(_) => {}
        }
        out.plan
            .requests
            .extend(tags.map(|extra| layout::delete_metadata_request(extra.id)));
        out.plan.repairs.extend(repair.clone());
        out.ids.insert(row.index, id.clone());
    }
    // 5. Blank rows carry no tags.
    let stale: Vec<i64> = blank
        .iter()
        .flat_map(|row| row.meta.iter())
        .filter(|m| m.key == spec.row_key || spec.companion_keys.contains(&m.key.as_str()))
        .map(|m| m.id)
        .collect();
    if !stale.is_empty() {
        out.plan.repairs.push(Repair::StaleRowTagsRemoved {
            tab: name(),
            count: stale.len(),
        });
        out.plan
            .requests
            .extend(stale.into_iter().map(layout::delete_metadata_request));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::{self, Cell, Computed, Entered, Meta};

    fn fixture() -> Spreadsheet {
        raw::parse(&raw::testing::seeded_by_hand())
    }

    fn text_cell(text: &str) -> Cell {
        if text.is_empty() {
            return raw::EMPTY_CELL.clone();
        }
        Cell {
            entered: Entered::Text(text.into()),
            computed: Computed::Text(text.into()),
        }
    }

    /// A two-column holdings tab (id, key). Each row is (tag, id cell, key);
    /// an empty key makes the row blank apart from its id cell.
    fn holdings(rows: &[(Option<&str>, &str, &str)]) -> Tab {
        let tag = |id: i64, key: &str, value: &str| Meta {
            id,
            key: key.into(),
            value: value.into(),
        };
        let mut out = vec![Row {
            index: 0,
            meta: vec![],
            cells: vec![text_cell("ID"), text_cell("Symbol or name")],
        }];
        for (i, (row_tag, id_cell, key)) in rows.iter().enumerate() {
            let meta: Vec<Meta> = row_tag
                .iter()
                .map(|v| tag(100 + i as i64, meta::HOLDING_ROW, v))
                .collect();
            if meta.is_empty() && id_cell.is_empty() && key.is_empty() {
                continue;
            }
            out.push(Row {
                index: i + 1,
                meta,
                cells: vec![text_cell(id_cell), text_cell(key)],
            });
        }
        Tab {
            meta: vec![tag(1, meta::TAB, tab::HOLDINGS)],
            sheet_id: 7,
            title: "Holdings".into(),
            row_count: 50,
            column_count: 2,
            column_meta: vec![
                vec![tag(2, meta::COLUMN, "id")],
                vec![tag(3, meta::COLUMN, "key")],
            ],
            rows: out,
        }
    }

    fn identity(tab: &Tab) -> Identity {
        let mut n = 0;
        plan_identity(tab, &HOLDING_IDS, &mut || {
            n += 1;
            format!("h_new{n}")
        })
    }

    fn ids(identity: &Identity) -> Vec<(usize, &str)> {
        identity
            .ids
            .iter()
            .map(|(row, id)| (*row, id.as_str()))
            .collect()
    }

    fn count(plan: &Plan, request: &str) -> usize {
        plan.requests
            .iter()
            .filter(|r| !r[request].is_null())
            .count()
    }

    #[test]
    fn well_formed_ids() {
        assert!(is_well_formed("h_7kq2", "h_"));
        assert!(!is_well_formed("h_7K", "h_"));
        assert!(!is_well_formed("l_7kq2", "h_"));
        assert!(!is_well_formed("h_", "h_"));
        assert!(!is_well_formed("AAPL", "h_"));
    }

    #[test]
    fn settled_rows_need_nothing() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa1", "AAPL"),
            (Some("h_aa2"), "h_aa2", "VTI"),
        ]));
        assert!(out.plan.is_empty());
        assert_eq!(ids(&out), vec![(1, "h_aa1"), (2, "h_aa2")]);
    }

    #[test]
    fn rows_the_user_typed_get_an_id_in_both_places() {
        let out = identity(&holdings(&[
            (None, "", "AAPL"),
            (None, "", ""),
            (None, "nonsense", "VTI"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_new1"), (3, "h_new2")]);
        assert_eq!(count(&out.plan, "updateCells"), 2);
        assert_eq!(count(&out.plan, "createDeveloperMetadata"), 2);
        assert_eq!(
            out.plan.repairs[0],
            Repair::IdAssigned {
                tab: "holdings".into(),
                row: 2,
                id: "h_new1".into()
            }
        );
    }

    /// The state Isaac left the spike tab in: ids pasted over other ids, a
    /// row deleted, blank rows inserted.
    #[test]
    fn pasted_over_id_column_is_restored_from_tags() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa6", "AAPL"),
            (Some("h_aa2"), "h_aa5", "VTI"),
            (None, "", ""),
            (Some("h_aa4"), "h_aa3", "BTCUSD"),
            (None, "", ""),
            (Some("h_aa6"), "h_aa6", "MSFT"),
            (Some("h_aa5"), "h_aa5", "House NJ"),
        ]));
        assert_eq!(
            ids(&out),
            vec![
                (1, "h_aa1"),
                (2, "h_aa2"),
                (4, "h_aa4"),
                (6, "h_aa6"),
                (7, "h_aa5")
            ]
        );
        assert_eq!(count(&out.plan, "updateCells"), 3);
        assert_eq!(out.plan.requests.len(), 3);
        assert!(out
            .plan
            .repairs
            .iter()
            .all(|r| matches!(r, Repair::IdCellRestored { .. })));
    }

    #[test]
    fn id_follows_cells_cut_and_pasted_to_an_untagged_row() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa1", "AAPL"),
            (Some("h_aa5"), "", ""),
            (None, "h_aa5", "House NJ"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_aa1"), (3, "h_aa5")]);
        assert_eq!(count(&out.plan, "createDeveloperMetadata"), 1);
        assert_eq!(count(&out.plan, "deleteDeveloperMetadata"), 1);
        assert_eq!(count(&out.plan, "updateCells"), 0);
        assert_eq!(
            out.plan.repairs,
            vec![
                Repair::IdTagRestored {
                    tab: "holdings".into(),
                    row: 4,
                    id: "h_aa5".into()
                },
                Repair::StaleRowTagsRemoved {
                    tab: "holdings".into(),
                    count: 1
                },
            ]
        );
    }

    #[test]
    fn id_column_sorted_alone_does_not_swap_identities() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa2", "AAPL"),
            (Some("h_aa2"), "h_aa1", "VTI"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_aa1"), (2, "h_aa2")]);
        assert_eq!(count(&out.plan, "updateCells"), 2);
    }

    #[test]
    fn a_copied_row_becomes_a_new_holding() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa1", "AAPL"),
            (None, "h_aa1", "AAPL"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_aa1"), (2, "h_new1")]);
    }

    #[test]
    fn two_untagged_rows_claiming_one_id_both_get_new_ids() {
        let out = identity(&holdings(&[
            (None, "h_aa1", "AAPL"),
            (None, "h_aa1", "VTI"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_new1"), (2, "h_new2")]);
    }

    #[test]
    fn a_duplicated_tag_is_rewritten_on_the_later_row() {
        let out = identity(&holdings(&[
            (Some("h_aa1"), "h_aa1", "AAPL"),
            (Some("h_aa1"), "h_aa1", "VTI"),
        ]));
        assert_eq!(ids(&out), vec![(1, "h_aa1"), (2, "h_new1")]);
        assert_eq!(count(&out.plan, "updateDeveloperMetadata"), 1);
        assert_eq!(count(&out.plan, "createDeveloperMetadata"), 0);
    }

    #[test]
    fn a_sound_layout_needs_no_plan() {
        assert!(missing_tabs(&fixture()).is_empty());
        assert_eq!(
            plan_layout(&fixture(), &Surroundings::default()),
            Ok(Plan::default())
        );
    }

    #[test]
    fn a_column_that_lost_its_tag_is_found_by_header() {
        let mut sheet = fixture();
        sheet.tabs[0].column_meta[8].clear(); // price
        let plan = plan_layout(&sheet, &Surroundings::default()).unwrap();
        assert_eq!(
            plan.repairs,
            vec![Repair::ColumnRetagged {
                tab: "holdings".into(),
                column: "price".into()
            }]
        );
        let location = &plan.requests[0]["createDeveloperMetadata"]["developerMetadata"]
            ["location"]["dimensionRange"];
        assert_eq!(location["startIndex"], 8);
    }

    #[test]
    fn deleted_columns_are_added_back_at_the_end() {
        let mut sheet = fixture();
        let holdings = &mut sheet.tabs[0];
        // The user deleted the last five columns (counts as, last reviewed,
        // commitment, contract price, notes).
        holdings.column_meta.truncate(24);
        holdings.column_count = 24;
        let plan = plan_layout(&sheet, &Surroundings::default()).unwrap();
        assert_eq!(
            plan.repairs,
            vec![
                Repair::ColumnAdded {
                    tab: "holdings".into(),
                    column: "counts_as".into()
                },
                Repair::ColumnAdded {
                    tab: "holdings".into(),
                    column: "reviewed".into()
                },
                Repair::ColumnAdded {
                    tab: "holdings".into(),
                    column: "commitment".into()
                },
                Repair::ColumnAdded {
                    tab: "holdings".into(),
                    column: "contract_price".into()
                },
                Repair::ColumnAdded {
                    tab: "holdings".into(),
                    column: "notes".into()
                },
            ]
        );
        assert_eq!(plan.requests[0]["appendDimension"]["length"], 5);
        assert_eq!(plan.requests[1]["updateCells"]["start"]["columnIndex"], 24);
        assert_eq!(plan.requests[3]["updateCells"]["start"]["columnIndex"], 25);
    }

    #[test]
    fn a_copied_column_loses_its_duplicate_tag() {
        let mut sheet = fixture();
        let copy = sheet.tabs[0].column_meta[1].clone();
        sheet.tabs[0].column_meta[5] = copy;
        let plan = plan_layout(&sheet, &Surroundings::default()).unwrap();
        assert!(plan.repairs.contains(&Repair::DuplicateColumnUntagged {
            tab: "holdings".into(),
            column: "key".into()
        }));
        // Column 5 (theme) lost its own tag to the copy and is found again by header on the next pass.
        assert_eq!(count(&plan, "deleteDeveloperMetadata"), 1);
    }

    #[test]
    fn an_untagged_holdings_tab_is_recognised_by_its_headers() {
        let mut sheet = fixture();
        let lost = sheet.tabs.remove(0);
        assert_eq!(missing_tabs(&sheet), vec![tab::HOLDINGS]);
        let around = Surroundings {
            untagged: vec![
                UntaggedTab {
                    sheet_id: 50,
                    title: "Notes".into(),
                    headers: vec!["Date".into(), "Note".into()],
                },
                UntaggedTab {
                    sheet_id: 51,
                    title: "Copy of Holdings".into(),
                    headers: lost.headers(),
                },
            ],
            sheet_ids: vec![1, 2, 3, 4, 50, 51],
        };
        let plan = plan_layout(&sheet, &around).unwrap();
        assert_eq!(
            plan.repairs,
            vec![Repair::TabRetagged {
                tab: "holdings".into(),
                title: "Copy of Holdings".into()
            }]
        );
        let tagged = &plan.requests[0]["createDeveloperMetadata"]["developerMetadata"];
        assert_eq!(tagged["location"]["sheetId"], 51);
    }

    #[test]
    fn a_missing_holdings_tab_is_never_rebuilt_silently() {
        let mut sheet = fixture();
        sheet.tabs.remove(0);
        let result = plan_layout(
            &sheet,
            &Surroundings {
                untagged: vec![],
                sheet_ids: vec![2, 3, 4],
            },
        );
        assert_eq!(
            result,
            Err(Error::LayoutNeedsDecision(
                "the Holdings tab is missing".into()
            ))
        );
    }

    #[test]
    fn a_missing_rates_tab_is_recreated_with_a_fresh_sheet_id() {
        let mut sheet = fixture();
        sheet.tabs.remove(2);
        let plan = plan_layout(
            &sheet,
            &Surroundings {
                untagged: vec![],
                sheet_ids: vec![1, 2, 4, 9],
            },
        )
        .unwrap();
        assert_eq!(
            plan.repairs,
            vec![Repair::TabRecreated {
                tab: "rates".into()
            }]
        );
        assert_eq!(plan.requests[0]["addSheet"]["properties"]["sheetId"], 10);
    }

    #[test]
    fn schema_tag_is_checked_and_restored() {
        let mut sheet = fixture();
        sheet.meta[0].value = "2".into();
        assert_eq!(
            plan_layout(&sheet, &Surroundings::default()),
            Err(Error::SchemaTooNew {
                found: 2,
                supported: 1
            })
        );
        sheet.meta.clear();
        let plan = plan_layout(&sheet, &Surroundings::default()).unwrap();
        assert_eq!(plan.repairs, vec![Repair::SchemaTagged]);
        assert_eq!(count(&plan, "createDeveloperMetadata"), 1);
    }
}
