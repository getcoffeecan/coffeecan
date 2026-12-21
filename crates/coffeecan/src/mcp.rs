//! A local MCP server: an AI assistant on the user's own computer reads the
//! portfolio through the open app (notes/mcp-server.md).
//!
//! This module is the whole of the protocol and of the tools. It reads and
//! never writes: it is handed views the app already has and has no way to
//! reach the spreadsheet. The app carries the bytes: one JSON-RPC message in,
//! at most one out.
//!
//! Each profile comes with a level. Under `Percentages` no money amount and no
//! quantity may leave: that is enforced in one place, `withhold`, which every
//! answer passes through, and not by the tools one at a time. The rule there
//! is to refuse: a number goes out only under a name that says it is a
//! percentage or a count.

use serde_json::{json, Map, Value};

use crate::allocation;
use crate::dates;
use crate::history::{Change, History};
use crate::income::{self, IncomeQuery};
use crate::performance::{self, Cut, Measure, PerformanceQuery};
use crate::review;
use crate::valuation::{HoldingView, PortfolioView};

/// What an assistant may be given of a profile. A profile that is off is not
/// handed to this module at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum McpLevel {
    /// Shares, returns, drift and yields. No money amounts, no quantities.
    Percentages,
    /// Everything the app shows.
    Full,
}

/// One profile the assistant may read.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct McpProfile {
    pub id: String,
    pub name: String,
    pub level: McpLevel,
    /// What the app last read of it; `None` when it has not been read yet.
    pub view: Option<PortfolioView>,
    pub history: Option<History>,
}

/// Whether the app is in a state to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum McpState {
    Ready,
    /// The switch in Settings is off.
    Off,
    /// The app is locked.
    Locked,
    SignedOut,
    /// The free trial is over and the app has not been unlocked.
    Unpaid,
    /// The app is not running: said by the relay the assistant starts, which
    /// has no one to pass the question to.
    Closed,
    /// The app is running but did not take the key the assistant was set up
    /// with: also said by the relay.
    Refused,
}

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// Answers one message from the assistant. `None` for a notification, which
/// takes no answer. `current` is the profile open in the app, used when a
/// request names none.
pub fn respond(
    message: &str,
    state: McpState,
    profiles: &[McpProfile],
    current: Option<&str>,
    today: i64,
) -> Option<String> {
    let request: Value = match serde_json::from_str(message) {
        Ok(value) => value,
        Err(_) => return Some(failure(Value::Null, -32700, "This is not JSON.")),
    };
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    // A message without an id is a notification.
    let id = id?;
    let result = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = if VERSIONS.contains(&asked) {
                asked
            } else {
                VERSIONS[0]
            };
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "coffee-can", "title": "Coffee Can", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Coffee Can is the user's net worth tracker. These tools read their portfolio; nothing can be changed through them. Start with `profiles`: each profile is a separate portfolio, and each has a level. A profile at the level \"percentages\" gives shares, returns and yields but no money amounts and no quantities: do not ask the user for them or try to work them out. Amounts are in the profile's currency. This is information, not financial advice.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call(name, &arguments, state, profiles, current, today) {
                Ok(value) => json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() }],
                    "isError": false,
                }),
                Err(reason) => {
                    json!({ "content": [{ "type": "text", "text": reason }], "isError": true })
                }
            }
        }
        _ => return Some(failure(id, -32601, "Coffee Can does not know this method.")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

fn failure(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

// MARK: The tools, as the assistant is told of them

fn tools() -> Value {
    let profile = json!({ "type": "string", "description": "The profile to read, by name. Leave out for the one open in the app." });
    let by = json!({ "type": "string", "enum": ["asset type", "subtype", "theme", "account", "owner", "tax", "holding"] });
    let tool = |name: &str, title: &str, description: &str, mut properties: Value| {
        if name != "profiles" {
            properties["profile"] = profile.clone();
        }
        json!({
            "name": name, "title": title, "description": description,
            "inputSchema": { "type": "object", "properties": properties, "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        })
    };
    json!([
        tool("profiles", "Profiles", "The portfolios the user has allowed, each with its level: \"full\", or \"percentages\" (no money amounts or quantities). Call this first.", json!({})),
        tool("summary", "Summary", "Net worth, assets, debts, gain and today's change, and how the assets divide by asset type.", json!({})),
        tool("holdings", "Holdings", "Every holding with its share of the assets, gain and yield. Name one to get it in full: its lots, the accounts it is held in, and what kind of holding it is.",
             json!({ "holding": { "type": "string", "description": "A holding's name or symbol, to get that one in full." } })),
        tool("allocation", "Allocation", "How the portfolio divides, cut one way and optionally a second. A property counts at what is owned of it: its value less the debt secured by it.",
             json!({ "by": by, "then": by })),
        tool("targets", "Targets", "The user's target allocation plans: each group's target, actual share and drift, and what would bring it back to target.",
             json!({ "plan": { "type": "string", "description": "A plan's name. Leave out for all of them." } })),
        tool("performance", "Performance", "Money-weighted return (a year, and in total) with gain and income, for the whole portfolio and for each group or holding. The return a year is given only for what has been held, or measured, for a year or more; for less, use the return over the period and do not annualize it.",
             json!({ "period": { "type": "string", "enum": ["1M", "3M", "this year", "1Y", "3Y", "all"], "description": "Defaults to all." }, "by": by })),
        tool("income", "Income", "Income expected over the next twelve months, month by month: dividends, interest, rent and coupons. A forecast, before tax.",
             json!({ "by": by })),
        tool("history", "History", "Net worth over time, and the change over the last week, month and year.",
             json!({ "points": { "type": "integer", "description": "How many points to return, evenly spaced. Defaults to 60." } })),
        tool("review", "Review", "What the app is asking the user to update: values typed by hand that have gone stale, maturities, payments coming up, and holdings with details missing.", json!({})),
    ])
}

// MARK: Answering a call

fn call(
    name: &str,
    arguments: &Value,
    state: McpState,
    profiles: &[McpProfile],
    current: Option<&str>,
    today: i64,
) -> Result<Value, String> {
    match state {
        McpState::Ready => {}
        McpState::Off => return Err("Coffee Can is not sharing with assistants. The user can turn this on in Coffee Can: Settings, Connect an AI assistant.".into()),
        McpState::Locked => return Err("Coffee Can is locked. Ask the user to unlock it.".into()),
        McpState::SignedOut => return Err("Coffee Can is signed out. Ask the user to open it and sign in.".into()),
        McpState::Unpaid => return Err("The free trial of Coffee Can is over. Sharing with assistants works again once the app is unlocked.".into()),
        McpState::Refused => return Err("Coffee Can did not accept this assistant's key. Ask the user to open Coffee Can, go to Settings, Connect an AI assistant, copy the lines there into the assistant's settings again, and restart the assistant.".into()),
        McpState::Closed => return Err("Coffee Can is not open. Ask the user to open the Coffee Can app, then try again.".into()),
    }
    if profiles.is_empty() {
        return Err("No profile is shared with assistants. The user can choose which in Coffee Can: Settings, Connect an AI assistant.".into());
    }
    if name == "profiles" {
        return Ok(json!({ "profiles": profiles.iter().map(|p| json!({
            "name": p.name,
            "level": level_name(p.level),
            "open_in_the_app": Some(p.id.as_str()) == current,
        })).collect::<Vec<_>>() }));
    }
    let asked = arguments
        .get("profile")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let profile = match asked {
        Some(asked) => profiles.iter().find(|p| p.name.eq_ignore_ascii_case(asked) || p.id == asked)
            .ok_or_else(|| format!("There is no shared profile called \"{asked}\". Call `profiles` for the ones there are."))?,
        None => current.and_then(|id| profiles.iter().find(|p| p.id == id)).or(profiles.first())
            .ok_or_else(|| "No profile is shared.".to_string())?,
    };
    let view = profile.view.as_ref().ok_or_else(|| {
        format!(
            "Coffee Can has not read \"{}\" yet. Ask the user to open that profile in the app.",
            profile.name
        )
    })?;
    let text = |key: &str| {
        arguments
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let mut answer = match name {
        "summary" => summary(view),
        "holdings" => holdings(view, text("holding"))?,
        "allocation" => allocation_tool(
            view,
            cut(text("by"))?.unwrap_or(Cut::AssetType),
            cut(text("then"))?,
        ),
        "targets" => targets(view, text("plan"))?,
        "performance" => performance_tool(
            view,
            profile.history.as_ref(),
            text("period"),
            cut(text("by"))?.unwrap_or(Cut::AssetType),
            today,
        )?,
        "income" => income_tool(view, cut(text("by"))?.unwrap_or(Cut::Holding), today),
        "history" => history_tool(
            profile.history.as_ref(),
            arguments
                .get("points")
                .and_then(Value::as_u64)
                .unwrap_or(60) as usize,
        )?,
        "review" => review_tool(view, today),
        _ => return Err(format!("Coffee Can has no tool called \"{name}\".")),
    };
    if let Value::Object(map) = &mut answer {
        map.insert("profile".into(), json!(profile.name));
        map.insert("currency".into(), json!(view.view_currency));
        map.insert("level".into(), json!(level_name(profile.level)));
    }
    Ok(match profile.level {
        McpLevel::Full => answer,
        McpLevel::Percentages => {
            let mut kept = withhold(answer);
            if let Value::Object(map) = &mut kept {
                map.insert("note".into(), json!("This profile is shared as percentages only: money amounts and quantities are withheld. Do not estimate them."));
            }
            kept
        }
    })
}

fn level_name(level: McpLevel) -> &'static str {
    match level {
        McpLevel::Full => "full",
        McpLevel::Percentages => "percentages",
    }
}

fn cut(text: Option<&str>) -> Result<Option<Cut>, String> {
    Ok(Some(match text.map(str::to_lowercase).as_deref() {
        None => return Ok(None),
        Some("asset type") | Some("type") => Cut::AssetType,
        Some("subtype") => Cut::Subtype,
        Some("theme") => Cut::Theme,
        Some("account") => Cut::Account,
        Some("owner") => Cut::Owner,
        Some("tax") | Some("tax treatment") => Cut::Tax,
        Some("holding") => Cut::Holding,
        Some(other) => return Err(format!("\"{other}\" is not a way to cut the portfolio. Use asset type, subtype, theme, account, owner, tax or holding.")),
    }))
}

// MARK: Withholding

/// Whether a number under this name may go out at the level `Percentages`:
/// only what is named as a percentage, a count or a number of days.
fn shareable(key: &str) -> bool {
    key.ends_with("_pct") || key.ends_with("_count") || key.ends_with("_days")
}

/// Takes every number out of an answer unless its name says it is a
/// percentage or a count. The one place amounts are withheld: a tool need
/// not know the level, and a figure added to a tool later is withheld unless
/// it is named as shareable.
fn withhold(value: Value) -> Value {
    fn numbers_only(value: &Value) -> bool {
        match value {
            Value::Number(_) => true,
            Value::Array(items) => !items.is_empty() && items.iter().all(numbers_only),
            _ => false,
        }
    }
    match value {
        Value::Object(map) => {
            let mut kept = Map::new();
            for (key, inner) in map {
                if numbers_only(&inner) {
                    if shareable(&key) {
                        kept.insert(key, inner);
                    }
                } else {
                    kept.insert(key, withhold(inner));
                }
            }
            Value::Object(kept)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(withhold).collect()),
        // A number with no name of its own, outside any list of numbers.
        Value::Number(_) => Value::Null,
        other => other,
    }
}

// MARK: The tools

fn rounded(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

fn money(value: f64) -> Value {
    json!(rounded(value, 2))
}

fn pct(value: f64) -> Value {
    json!(rounded(value, 2))
}

fn optional(value: Option<f64>, as_value: fn(f64) -> Value) -> Value {
    value.map(as_value).unwrap_or(Value::Null)
}

fn share(part: f64, whole: f64) -> Value {
    if whole > 0.0 {
        pct(part / whole * 100.0)
    } else {
        Value::Null
    }
}

fn summary(view: &PortfolioView) -> Value {
    json!({
        "net_worth": money(view.total.value),
        "assets": money(view.assets),
        "debts": money(view.debts),
        "debts_share_of_assets_pct": share(view.debts, view.assets),
        "gain": optional(view.total.gain, money),
        "gain_pct": optional(view.total.gain_pct, pct),
        "today": optional(view.total.day_change, money),
        "today_pct": optional(view.total.day_change_pct, pct),
        "today_covers_only_priced_holdings": view.total.day_change_partial,
        "holdings_count": view.holdings.len(),
        "by_asset_type": view.by_type.iter().map(|line| json!({
            "asset_type": line.label,
            "value": money(line.value),
            // Of the assets. A debt's line has no share.
            "share_of_assets_pct": if line.value > 0.0 { share(line.value, view.assets) } else { Value::Null },
            "gain_pct": optional(line.gain_pct, pct),
            "holdings_count": line.holdings,
        })).collect::<Vec<_>>(),
    })
}

fn holding_line(holding: &HoldingView, assets: f64) -> Value {
    json!({
        "name": holding.name,
        "symbol": if holding.price_source.as_deref() == Some("ticker") { json!(holding.key) } else { Value::Null },
        "asset_type": holding.asset_type,
        "subtype": holding.subtype,
        "theme": holding.theme,
        "is_a_debt": holding.debt,
        "value": optional(holding.value, money),
        "share_of_assets_pct": match holding.value { Some(value) if !holding.debt => share(value, assets), _ => Value::Null },
        "gain": optional(holding.gain, money),
        "gain_pct": optional(holding.gain_pct, pct),
        "today_pct": optional(holding.day_change_pct, pct),
        // For a debt, its interest rate.
        "yield_pct": optional(holding.yield_pct, pct),
    })
}

fn holdings(view: &PortfolioView, named: Option<&str>) -> Result<Value, String> {
    let Some(named) = named else {
        let mut sorted: Vec<&HoldingView> = view.holdings.iter().collect();
        sorted.sort_by(|a, b| b.value.unwrap_or(0.0).total_cmp(&a.value.unwrap_or(0.0)));
        return Ok(
            json!({ "holdings": sorted.into_iter().map(|h| holding_line(h, view.assets)).collect::<Vec<_>>() }),
        );
    };
    let wanted = named.to_lowercase();
    let holding = view.holdings.iter()
        .find(|h| h.name.to_lowercase() == wanted || h.key.to_lowercase() == wanted)
        .or_else(|| view.holdings.iter().find(|h| h.name.to_lowercase().contains(&wanted)))
        .ok_or_else(|| format!("There is no holding called \"{named}\". Call `holdings` without a name for the list."))?;
    let mut line = holding_line(holding, view.assets);
    let detail = json!({
        "currency_of_the_holding": holding.currency,
        "priced_by": holding.price_source,
        "quantity": holding.quantity,
        "price": optional(holding.price, money),
        "cost": optional(holding.cost, money),
        "last_checked": holding.reviewed,
        "left_out_of_target_plans": holding.not_investable,
        "bond": holding.bond.as_ref().map(|bond| json!({
            "matures": bond.maturity_date, "coupon_pct": optional(bond.coupon_pct, pct), "identifier": bond.identifier,
        })),
        "commitment": optional(holding.commitment, money),
        "held_in": view.positions.iter().filter(|p| p.holding_id == holding.id).map(|p| json!({
            "account": p.account, "owner": p.owner, "tax_treatment": p.tax_treatment,
            "value": optional(p.value, money),
            "share_of_the_holding_pct": match (p.value, holding.value) { (Some(part), Some(whole)) => share(part, whole), _ => Value::Null },
            "gain_pct": optional(p.gain_pct, pct),
        })).collect::<Vec<_>>(),
        "lots": holding.lots.iter().map(|lot| json!({
            "bought": lot.purchase_date, "quantity": lot.quantity, "cost": optional(lot.cost_basis, money),
            "account": lot.account, "owner": lot.owner, "note": lot.note,
        })).collect::<Vec<_>>(),
        "payments_received": holding.distributions.iter().map(|paid| json!({
            "date": paid.date, "amount": money(paid.amount), "kind": paid.kind,
        })).collect::<Vec<_>>(),
    });
    if let (Value::Object(line), Value::Object(detail)) = (&mut line, detail) {
        line.extend(detail);
    }
    Ok(json!({ "holding": line }))
}

/// One piece of the portfolio with every label it can be cut by.
struct Atom<'a> {
    holding: &'a HoldingView,
    account: &'a str,
    owner: &'a str,
    tax: &'a str,
    value: f64,
}

impl Atom<'_> {
    fn label(&self, cut: Cut) -> String {
        let text = match cut {
            Cut::AssetType => self.holding.asset_type.as_str(),
            Cut::Subtype => self.holding.subtype.as_str(),
            Cut::Theme => self.holding.theme.as_str(),
            Cut::Account => self.account,
            Cut::Owner => self.owner,
            Cut::Tax => self.tax,
            Cut::Holding => self.holding.name.as_str(),
        };
        if text.is_empty() {
            match cut {
                Cut::AssetType => "No asset type",
                Cut::Subtype => "No subtype",
                Cut::Theme => "No theme",
                Cut::Account | Cut::Tax => "Not in an account",
                Cut::Owner => "No owner set",
                Cut::Holding => "Unnamed",
            }
            .into()
        } else {
            text.into()
        }
    }
}

fn grouped(atoms: &[&Atom], by: Cut) -> Vec<(String, Vec<usize>, f64)> {
    let mut groups: Vec<(String, Vec<usize>, f64)> = Vec::new();
    for (index, atom) in atoms.iter().enumerate() {
        let label = atom.label(by);
        match groups.iter_mut().find(|group| group.0 == label) {
            Some(group) => {
                group.1.push(index);
                group.2 += atom.value;
            }
            None => groups.push((label, vec![index], atom.value)),
        }
    }
    groups.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    groups
}

fn allocation_tool(whole: &PortfolioView, by: Cut, then: Option<Cut>) -> Value {
    // Everything at what is owned of it: a property less the debt secured by it.
    let view = allocation::at_equity(whole);
    let loose = allocation::unsecured_debts(whole);
    let mut atoms: Vec<Atom> = Vec::new();
    for holding in view.holdings.iter().filter(|h| !h.debt) {
        let parts: Vec<_> = view
            .positions
            .iter()
            .filter(|p| p.holding_id == holding.id)
            .collect();
        if parts.is_empty() {
            if let Some(value) = holding.value.filter(|v| *v > 0.0) {
                atoms.push(Atom {
                    holding,
                    account: "",
                    owner: "",
                    tax: "",
                    value,
                });
            }
        } else {
            for part in parts {
                if let Some(value) = part.value.filter(|v| *v > 0.0) {
                    atoms.push(Atom {
                        holding,
                        account: &part.account,
                        owner: &part.owner,
                        tax: &part.tax_treatment,
                        value,
                    });
                }
            }
        }
    }
    let all: Vec<&Atom> = atoms.iter().collect();
    let total: f64 = all.iter().map(|atom| atom.value).sum();
    let groups = grouped(&all, by)
        .into_iter()
        .map(|(label, members, value)| {
            let mut line =
                json!({ "label": label, "value": money(value), "share_pct": share(value, total) });
            if let Some(second) = then.filter(|second| *second != by) {
                let inner: Vec<&Atom> = members.iter().map(|index| all[*index]).collect();
                line["parts"] = grouped(&inner, second)
                    .into_iter()
                    .map(|(label, _, part)| {
                        json!({
                            "label": label, "value": money(part), "share_pct": share(part, total),
                        })
                    })
                    .collect();
            }
            line
        })
        .collect::<Vec<_>>();
    json!({
        "total": money(total),
        "what_the_total_is": if whole.debts - loose <= 0.5 { "assets" } else if loose <= 0.5 { "net worth: debt secured by a property is taken off that property" } else { "assets less the debt secured by them" },
        "debt_taken_off_what_secures_it": money(whole.debts - loose),
        "other_debts_not_in_this_picture": money(loose),
        "groups": groups,
    })
}

fn targets(view: &PortfolioView, named: Option<&str>) -> Result<Value, String> {
    if view.plans.is_empty() {
        return Err("This profile has no target plans. The user can make one in Coffee Can: Allocation, Targets.".into());
    }
    let chosen: Vec<_> = match named {
        Some(named) => {
            let found: Vec<_> = view
                .plans
                .iter()
                .filter(|plan| plan.name.eq_ignore_ascii_case(named))
                .collect();
            if found.is_empty() {
                return Err(format!(
                    "There is no plan called \"{named}\". The plans are: {}.",
                    view.plans
                        .iter()
                        .map(|p| p.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            found
        }
        None => view.plans.iter().collect(),
    };
    let plans = chosen.into_iter().map(|plan| {
        let found = allocation::allocation(view, plan);
        let row = |row: &allocation::AllocationRow| json!({
            "group": row.group,
            "target_pct": pct(row.target_pct),
            "actual_pct": pct(row.actual_pct),
            // How far the actual share is from the target, as a percent of the target.
            "drift_pct": optional(row.drift_pct, pct),
            "band_pct": pct(row.band_pct),
            "outside_its_band": row.outside,
            "value": money(row.value),
            // What to buy (positive) or sell (negative) to be back on target.
            "to_rebalance": money(row.rebalance),
            "to_rebalance_share_of_plan_pct": share(row.rebalance, found.total),
            "holdings": row.holdings.iter().map(|h| json!({ "name": h.name, "value": money(h.value), "part_counted_pct": pct(h.part_pct) })).collect::<Vec<_>>(),
        });
        json!({
            "plan": found.plan,
            "total_in_the_plan": money(found.total),
            "targets_add_up_to_pct": pct(found.target_total_pct),
            "groups": found.rows.iter().map(row).collect::<Vec<_>>(),
            "in_no_group": if found.unassigned.value.abs() > 0.5 { row(&found.unassigned) } else { Value::Null },
            "left_out_of_plans": money(found.left_out),
            "left_out_holdings": found.left_out_holdings.iter().map(|h| h.name.clone()).collect::<Vec<_>>(),
        })
    }).collect::<Vec<_>>();
    Ok(json!({ "plans": plans }))
}

fn measure(found: &Measure) -> Value {
    // A return over less than a year, stretched to a year, is a large and misleading figure: a month's
    // rise of 5% reads as 80% a year. An assistant would quote it, so it is not sent (Isaac, 2026-12-02).
    let a_year = if found.days >= 365 {
        optional(found.annual_pct, pct)
    } else {
        Value::Null
    };
    json!({
        // Money-weighted: it counts when money went in. Not given for less than a year.
        "return_a_year_pct": a_year,
        "measured_over_days": found.days,
        "return_in_all_pct": optional(found.simple_pct, pct),
        "return_over_the_period_pct": optional(found.period_pct, pct),
        "gain_with_income": money(found.gain),
        "of_it_income": money(found.income),
        "money_in": money(found.money_in),
        "value_now": money(found.value),
        "since": found.since,
    })
}

fn performance_tool(
    view: &PortfolioView,
    history: Option<&History>,
    period: Option<&str>,
    by: Cut,
    today: i64,
) -> Result<Value, String> {
    let from = match period.map(str::to_lowercase).as_deref() {
        None | Some("all") => None,
        Some("1m") => Some(dates::months_before(today, 1)),
        Some("3m") => Some(dates::months_before(today, 3)),
        Some("this year") | Some("ytd") => Some(dates::start_of_year(today)),
        Some("1y") => Some(dates::months_before(today, 12)),
        Some("3y") => Some(dates::months_before(today, 36)),
        Some(other) => {
            return Err(format!(
                "\"{other}\" is not a period. Use 1M, 3M, this year, 1Y, 3Y or all."
            ))
        }
    };
    let query = PerformanceQuery {
        from: from.map(dates::iso),
        to: None,
        by,
        hidden: Vec::new(),
        with_sold: false,
    };
    let found = performance::performance(view, history, &query, today);
    let mut notes = vec!["Holdings that were sold are not included. Costs in other currencies are converted at today's rate.".to_string()];
    if found.income_recorded && found.income_estimated {
        notes.push("Income is the payments the user recorded and, for the rest, an estimate from the yield, dividend, rent or coupon entered.".into());
    } else if found.income_recorded {
        notes.push("Income is the payments the user recorded as received.".into());
    } else if found.income_estimated {
        notes.push("Income is an estimate from the yield, dividend, rent or coupon entered on each holding.".into());
    } else {
        notes.push("Price changes only: no income is counted.".into());
    }
    Ok(json!({
        "period": period.unwrap_or("all"),
        "total": measure(&found.total),
        "covers_of_assets_pct": optional(found.covered_pct, pct),
        "groups": found.groups.iter().map(|group| {
            let mut line = measure(&group.measure);
            line["label"] = json!(group.label);
            if by != Cut::Holding {
                line["holdings"] = group.holdings.iter().map(|row| {
                    let mut inner = measure(&row.measure);
                    inner["name"] = json!(row.name);
                    inner
                }).collect();
            }
            line
        }).collect::<Vec<_>>(),
        "left_out": found.left_out.iter().map(|left| json!({ "name": left.name, "why": left.reason })).collect::<Vec<_>>(),
        "notes": notes,
    }))
}

fn income_tool(view: &PortfolioView, by: Cut, today: i64) -> Value {
    let query = IncomeQuery {
        start: None,
        months: 12,
        by,
        hidden: Vec::new(),
        reinvest: true,
    };
    let found = income::income(view, &query, today);
    let value_of = |id: &str| {
        view.holdings
            .iter()
            .find(|h| h.id == id)
            .and_then(|h| h.value)
    };
    let row = |row: &income::IncomeRow| {
        json!({
            "name": row.name,
            "what_it_pays": row.source,
            "estimated": row.estimated,
            "over_the_year": money(row.total),
            "share_of_income_pct": share(row.total, found.total),
            "yield_on_its_value_pct": value_of(&row.holding_id).map(|value| share(row.total, value)).unwrap_or(Value::Null),
        })
    };
    json!({
        "over_the_year": money(found.total),
        "a_month_on_average": money(found.total / 12.0),
        "yield_on_assets_pct": share(found.total, view.assets),
        "months": found.months,
        "by_month": found.amounts.iter().map(|amount| money(*amount)).collect::<Vec<_>>(),
        // Each month as a share of the year's income, which shows the pattern without the amounts.
        "by_month_share_of_year_pct": found.amounts.iter().map(|amount| share(*amount, found.total)).collect::<Vec<_>>(),
        "groups": found.groups.iter().map(|group| if by == Cut::Holding {
            group.holdings.first().map(row).unwrap_or(Value::Null)
        } else {
            json!({
                "label": group.label,
                "over_the_year": money(group.total),
                "share_of_income_pct": share(group.total, found.total),
                "holdings": group.holdings.iter().map(row).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>(),
        "nothing_known_about_what_these_pay": found.missing.iter().map(|missing| missing.name.clone()).collect::<Vec<_>>(),
        "notes": ["A forecast from today's balances, rates, dividends and exchange rates, before tax.",
                  "When something matures, what was paid for it is assumed to be put to work again at the rate it had."],
    })
}

fn history_tool(history: Option<&History>, points: usize) -> Result<Value, String> {
    let history = history.filter(|h| h.dates.len() > 1)
        .ok_or_else(|| "There is no history to show yet for this profile. Ask the user to open it in the app; the history builds up from then on.".to_string())?;
    let count = history.dates.len();
    let points = points.clamp(2, 400).min(count);
    // Evenly spaced, and always the first and the last.
    let picked: Vec<usize> = (0..points)
        .map(|i| i * (count - 1) / (points - 1))
        .collect();
    let first = history.net_worth[0];
    let change = |change: &Option<Change>| {
        change.as_ref().map(|change| json!({
        "since": change.since, "amount": money(change.amount), "change_pct": optional(change.pct, pct),
    })).unwrap_or(Value::Null)
    };
    Ok(json!({
        "dates": picked.iter().map(|i| history.dates[*i].clone()).collect::<Vec<_>>(),
        "net_worth": picked.iter().map(|i| money(history.net_worth[*i])).collect::<Vec<_>>(),
        // Net worth with the first day as 100: the shape of the line without the amounts.
        "net_worth_first_day_is_100_pct": picked.iter().map(|i| if first.abs() > 0.0 { pct(history.net_worth[*i] / first * 100.0) } else { Value::Null }).collect::<Vec<_>>(),
        "days_count": count,
        "one_week": change(&history.recap.week),
        "one_month": change(&history.recap.month),
        "this_year": change(&history.recap.year_to_date),
        "one_year": change(&history.recap.year),
        "note": "Days before the user first opened the app are an estimate drawn from what was paid and when.",
    }))
}

fn review_tool(view: &PortfolioView, today: i64) -> Value {
    let found = review::review(view, today);
    let item = |item: &review::ReviewItem| {
        json!({
            "name": item.name, "what": item.kind, "date": item.date, "age_or_wait_days": item.days,
            "value": optional(item.value, money), "currency_of_the_holding": item.currency,
        })
    };
    let payment = |payment: &review::UpcomingPayment| {
        json!({
            "name": payment.name, "what": payment.kind, "date": payment.date, "in_days": payment.days,
            "amount": optional(payment.amount, money), "currency_of_the_holding": payment.currency,
        })
    };
    json!({
        "waiting_count": found.due,
        "values_to_check": found.stale.iter().map(item).collect::<Vec<_>>(),
        "maturing": found.maturing.iter().map(item).collect::<Vec<_>>(),
        "payments_coming_up": found.upcoming.iter().map(payment).collect::<Vec<_>>(),
        "payments_to_confirm": found.unconfirmed.iter().map(payment).collect::<Vec<_>>(),
        "details_missing": found.gaps.iter().map(|gap| json!({
            "what": gap.kind, "holdings": gap.holdings.iter().map(|h| h.name.clone()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allocation::{TargetGroup, TargetPlan};
    use crate::history::Recap;
    use crate::valuation::{Line, LotView, Position};

    fn holding(key: &str, kind: &str, subtype: &str, value: f64, cost: f64) -> HoldingView {
        HoldingView {
            notes: String::new(),
            id: format!("h_{key}"),
            key: key.into(),
            name: key.into(),
            asset_type: kind.into(),
            subtype: subtype.into(),
            theme: String::new(),
            debt: false,
            currency: "USD".into(),
            price_source: Some("manual".into()),
            quantity: 37.0,
            price: Some(value / 37.0),
            price_currency: "USD".into(),
            value: Some(value),
            cost: Some(cost),
            gain: Some(value - cost),
            gain_pct: Some((value - cost) / cost * 100.0),
            day_change: Some(412.0),
            day_change_pct: Some(0.4),
            as_of: None,
            price_date: None,
            problem: None,
            yield_pct: Some(1.9),
            income_monthly: None,
            dividend: None,
            pay_months: Vec::new(),
            currency_rate: Some(1.0),
            tax_kind: String::new(),
            not_investable: false,
            counts_as: Vec::new(),
            reviewed: None,
            commitment: None,
            off_plan: None,
            scheduled: Vec::new(),
            distributions: Vec::new(),
            sold: Vec::new(),
            bond: None,
            secured_by: None,
            lots: vec![LotView {
                id: format!("l_{key}"),
                quantity: Some(37.0),
                purchase_date: Some("2021-03-04".into()),
                cost_basis: Some(cost),
                account: "Brokerage".into(),
                owner: "Sam".into(),
                tax_treatment: "Taxable".into(),
                pieces: None,
                note: String::new(),
                planned: false,
                fee: false,
            }],
        }
    }

    fn portfolio() -> PortfolioView {
        let mut mortgage = holding("Mortgage", "Debt", "Mortgage", 151_337.0, 151_337.0);
        mortgage.debt = true;
        mortgage.secured_by = Some("House".into());
        let holdings = vec![
            holding("VTI", "Stocks", "US stocks", 628_625.0, 291_500.0),
            holding("BND", "Bonds", "Bond funds", 155_474.0, 172_000.0),
            holding(
                "House",
                "Real estate",
                "Rental property",
                318_250.0,
                236_000.0,
            ),
            holding("Savings", "Cash", "Savings", 30_125.0, 30_125.0),
            mortgage,
        ];
        let positions = holdings
            .iter()
            .map(|h| Position {
                holding_id: h.id.clone(),
                account: "Brokerage".into(),
                owner: "Sam".into(),
                tax_treatment: "Taxable".into(),
                debt: h.debt,
                quantity: h.quantity,
                value: h.value,
                cost: h.cost,
                gain: h.gain,
                gain_pct: h.gain_pct,
                day_change: h.day_change,
                day_change_pct: h.day_change_pct,
            })
            .collect();
        let assets = 628_625.0 + 155_474.0 + 318_250.0 + 30_125.0;
        PortfolioView {
            view_currency: "USD".into(),
            assets,
            debts: 151_337.0,
            total: Line {
                label: "Net worth".into(),
                holdings: 5,
                value: assets - 151_337.0,
                gain: Some(251_512.0),
                gain_pct: Some(34.4),
                day_change: Some(6_258.0),
                day_change_pct: Some(0.6),
                day_change_partial: true,
            },
            by_type: vec![
                Line {
                    label: "Stocks".into(),
                    holdings: 1,
                    value: 628_625.0,
                    gain_pct: Some(115.7),
                    ..Default::default()
                },
                Line {
                    label: "Bonds".into(),
                    holdings: 1,
                    value: 155_474.0,
                    ..Default::default()
                },
            ],
            positions,
            plans: vec![TargetPlan {
                name: "Simple".into(),
                groups: vec![
                    TargetGroup {
                        name: "Stocks".into(),
                        target_pct: 70.0,
                        band_pct: 20.0,
                        includes: vec!["type:Stocks".into()],
                    },
                    TargetGroup {
                        name: "Bonds".into(),
                        target_pct: 30.0,
                        band_pct: 20.0,
                        includes: vec!["type:Bonds".into()],
                    },
                ],
            }],
            holdings,
            ..Default::default()
        }
    }

    fn history() -> History {
        History {
            view_currency: "USD".into(),
            dates: vec![
                "2026-11-01".into(),
                "2026-11-15".into(),
                "2026-12-01".into(),
            ],
            net_worth: vec![941_200.0, 955_310.0, 981_137.0],
            estimated: vec![false, false, false],
            recap: Recap {
                month: Some(Change {
                    since: "2026-11-01".into(),
                    amount: 39_937.0,
                    pct: Some(4.2),
                }),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn profile(level: McpLevel) -> McpProfile {
        McpProfile {
            id: "sheet".into(),
            name: "Household".into(),
            level,
            view: Some(portfolio()),
            history: Some(history()),
        }
    }

    fn today() -> i64 {
        dates::parse_iso("2026-12-02").unwrap()
    }

    fn ask(method: &str, params: Value, profiles: &[McpProfile], state: McpState) -> Value {
        let message =
            json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
        serde_json::from_str(&respond(&message, state, profiles, Some("sheet"), today()).unwrap())
            .unwrap()
    }

    fn tool(name: &str, arguments: Value, level: McpLevel) -> String {
        let answer = ask(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
            &[profile(level)],
            McpState::Ready,
        );
        assert_eq!(
            answer["result"]["isError"],
            json!(false),
            "{name}: {answer}"
        );
        answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    }

    const EVERY_CALL: [(&str, &str); 14] = [
        ("summary", "{}"),
        ("holdings", "{}"),
        ("holdings", r#"{"holding":"VTI"}"#),
        ("holdings", r#"{"holding":"House"}"#),
        ("allocation", "{}"),
        ("allocation", r#"{"by":"owner","then":"holding"}"#),
        ("targets", "{}"),
        ("performance", "{}"),
        ("performance", r#"{"period":"1Y","by":"holding"}"#),
        ("income", "{}"),
        ("income", r#"{"by":"asset type"}"#),
        ("history", "{}"),
        ("history", r#"{"points":2}"#),
        ("review", "{}"),
    ];

    #[test]
    fn it_greets_and_lists_its_tools() {
        let hello = ask(
            "initialize",
            json!({ "protocolVersion": "2025-03-26" }),
            &[],
            McpState::Ready,
        );
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(hello["result"]["serverInfo"]["name"], "coffee-can");
        let unknown = ask(
            "initialize",
            json!({ "protocolVersion": "1999-01-01" }),
            &[],
            McpState::Ready,
        );
        assert_eq!(unknown["result"]["protocolVersion"], VERSIONS[0]);
        let listed = ask("tools/list", json!({}), &[], McpState::Ready);
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "profiles",
                "summary",
                "holdings",
                "allocation",
                "targets",
                "performance",
                "income",
                "history",
                "review"
            ]
        );
        // A notification takes no answer.
        assert!(respond(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            McpState::Ready,
            &[],
            None,
            today()
        )
        .is_none());
        assert_eq!(
            ask("no/such", json!({}), &[], McpState::Ready)["error"]["code"],
            -32601
        );
    }

    #[test]
    fn every_tool_answers_at_both_levels() {
        for (name, arguments) in EVERY_CALL {
            for level in [McpLevel::Full, McpLevel::Percentages] {
                let text = tool(name, serde_json::from_str(arguments).unwrap(), level);
                assert!(text.contains("Household"), "{name}: {text}");
            }
        }
        let full = tool("summary", json!({}), McpLevel::Full);
        assert!(full.contains("981137"), "{full}");
    }

    /// The promise of the level: no amount, quantity or price in the portfolio
    /// appears in anything said at `Percentages`, whatever the tool.
    #[test]
    fn at_percentages_no_amount_or_quantity_leaves() {
        let view = portfolio();
        let past = history();
        let mut secret: Vec<f64> = vec![
            view.assets,
            view.debts,
            view.total.value,
            251_512.0,
            6_258.0,
            412.0,
            37.0,
            39_937.0,
        ];
        secret.extend(past.net_worth.iter());
        for h in &view.holdings {
            secret.extend([
                h.value.unwrap(),
                h.cost.unwrap(),
                h.gain.unwrap(),
                h.price.unwrap(),
            ]);
        }
        // A gain of nothing is no secret, and would be mistaken for a percentage of nought.
        secret.retain(|amount| amount.abs() >= 1.0);
        // Every number in an answer must be under a name that may carry one, and none may be one of the amounts.
        fn check(value: &Value, key: &str, secret: &[f64], call: &str) {
            match value {
                Value::Object(map) => map.iter().for_each(|(k, v)| check(v, k, secret, call)),
                Value::Array(items) => items.iter().for_each(|v| check(v, key, secret, call)),
                Value::Number(number) => {
                    assert!(shareable(key), "{call}: a number under \"{key}\"");
                    let number = number.as_f64().unwrap();
                    assert!(
                        !secret.iter().any(|s| (s - number).abs() < 0.005),
                        "{call}: {number} under \"{key}\" is an amount"
                    );
                }
                _ => {}
            }
        }
        for (name, arguments) in EVERY_CALL {
            let text = tool(
                name,
                serde_json::from_str(arguments).unwrap(),
                McpLevel::Percentages,
            );
            let answer: Value = serde_json::from_str(&text).unwrap();
            check(&answer, "", &secret, name);
            assert_eq!(answer["level"], "percentages");
            // And as plain text: none of the larger amounts, with or without its cents.
            for amount in secret.iter().filter(|s| **s >= 1000.0) {
                assert!(
                    !text.contains(&format!("{}", amount.round() as i64)),
                    "{name}: {amount} in {text}"
                );
            }
        }
        // The shares that were promised are there.
        let holdings = tool("holdings", json!({}), McpLevel::Percentages);
        assert!(
            holdings.contains("share_of_assets_pct") && holdings.contains("gain_pct"),
            "{holdings}"
        );
        let targets = tool("targets", json!({}), McpLevel::Percentages);
        assert!(
            targets.contains("drift_pct") && targets.contains("to_rebalance_share_of_plan_pct"),
            "{targets}"
        );
    }

    #[test]
    fn it_refuses_when_the_app_is_not_ready_or_the_profile_is_not_shared() {
        for (state, word) in [
            (McpState::Off, "not sharing"),
            (McpState::Locked, "locked"),
            (McpState::SignedOut, "signed out"),
            (McpState::Unpaid, "trial"),
        ] {
            let answer = ask(
                "tools/call",
                json!({ "name": "summary", "arguments": {} }),
                &[profile(McpLevel::Full)],
                state,
            );
            assert_eq!(answer["result"]["isError"], json!(true));
            assert!(answer["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(word));
        }
        let none = ask(
            "tools/call",
            json!({ "name": "summary", "arguments": {} }),
            &[],
            McpState::Ready,
        );
        assert!(none["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("No profile is shared"));
        // A profile that is off was never handed over, so it cannot be named.
        let other = ask(
            "tools/call",
            json!({ "name": "summary", "arguments": { "profile": "Trust" } }),
            &[profile(McpLevel::Full)],
            McpState::Ready,
        );
        assert_eq!(other["result"]["isError"], json!(true));
        let listed = ask(
            "tools/call",
            json!({ "name": "profiles", "arguments": {} }),
            &[profile(McpLevel::Percentages)],
            McpState::Ready,
        );
        let text = listed["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("Household") && text.contains("percentages") && !text.contains("Trust")
        );
    }

    #[test]
    fn the_relay_says_why_the_app_does_not_answer() {
        for (state, word) in [
            (McpState::Closed, "not open"),
            (McpState::Refused, "did not accept"),
        ] {
            let answer = ask(
                "tools/call",
                json!({ "name": "summary", "arguments": {} }),
                &[],
                state,
            );
            assert!(answer["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(word));
        }
    }

    #[test]
    fn a_return_is_not_stretched_to_a_year_for_less_than_a_year() {
        let mut short = Measure {
            annual_pct: Some(83.4),
            period_pct: Some(5.1),
            simple_pct: Some(5.1),
            days: 31,
            ..Default::default()
        };
        assert_eq!(measure(&short)["return_a_year_pct"], Value::Null);
        assert_eq!(measure(&short)["return_over_the_period_pct"], json!(5.1));
        short.days = 364;
        assert_eq!(measure(&short)["return_a_year_pct"], Value::Null);
        short.days = 365;
        assert_eq!(measure(&short)["return_a_year_pct"], json!(83.4));
    }
}
