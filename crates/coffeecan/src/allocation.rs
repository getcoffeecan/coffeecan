//! Target allocations: named plans that split the investable assets into
//! groups, each with a target share and a band around it, and how far the
//! portfolio is from each plan.
//!
//! A group is a name and a list of what belongs in it: asset types,
//! subtypes or single holdings. A holding goes to the group that names it
//! most exactly (itself, then its subtype, then its type), so a new holding
//! falls into place in every plan without being tagged.
//!
//! Everything is counted at what the user owns of it: a property is worth
//! its value less the mortgage secured by it. Debts that are secured by
//! nothing are not set against any group. Holdings marked as not investable
//! are left out.

use crate::performance::display_name;
use crate::valuation::{HoldingView, PortfolioView};
use serde::{Deserialize, Serialize};

/// The band a new group gets, as a percent of its target, and the wider one
/// for crypto, which swings more.
pub const DEFAULT_BAND: f64 = 20.0;
pub const CRYPTO_BAND: f64 = 50.0;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TargetGroup {
    pub name: String,
    /// The share of the investable assets it should be, as a percent.
    pub target_pct: f64,
    /// How far it may drift before it is flagged, as a percent of the
    /// target: 20 on a target of 10 means 8 to 12.
    pub band_pct: f64,
    /// What belongs in it: `type:Stocks`, `subtype:US stocks` or
    /// `holding:AAPL`, as [`selector`] writes them.
    pub includes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TargetPlan {
    pub name: String,
    pub groups: Vec<TargetGroup>,
}

/// A part of a holding that counts as something else: a share of a global
/// fund that is, in effect, US stocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct CountsAs {
    /// An asset type or a subtype, as the plans name them.
    pub label: String,
    /// The share of the holding, as a percent.
    pub pct: f64,
}

/// What a holding is made of, from a cell such as
/// `US stocks 55%; Developed markets stocks 30%`. Parts are split by
/// semicolons, commas or line breaks; a part with no label or no share
/// above zero is passed over.
pub fn parse_counts(text: &str) -> Vec<CountsAs> {
    let mut parts: Vec<CountsAs> = Vec::new();
    for piece in text.split([';', ',', '\n']) {
        let piece = piece.trim().trim_end_matches('%').trim_end();
        let Some(at) = piece.rfind(|c: char| !(c.is_ascii_digit() || c == '.')) else {
            continue;
        };
        let (label, number) = piece.split_at(at + 1);
        let label = label.trim().trim_end_matches([':', '=']).trim();
        let Ok(pct) = number.parse::<f64>() else {
            continue;
        };
        if label.is_empty() || !pct.is_finite() || pct <= 0.0 {
            continue;
        }
        match parts
            .iter_mut()
            .find(|p| p.label.eq_ignore_ascii_case(label))
        {
            Some(found) => found.pct += pct,
            None => parts.push(CountsAs {
                label: label.to_string(),
                pct,
            }),
        }
    }
    parts
}

/// The parts as the sheet holds them: `US stocks 55%; Bonds 20%`.
pub fn counts_cell(parts: &[CountsAs]) -> String {
    parts
        .iter()
        .map(|p| format!("{} {}%", p.label.trim(), p.pct))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The kinds of thing a group can name.
pub const KINDS: &[&str] = &["type", "subtype", "holding"];

/// A group member as it is kept: the kind, a colon and the label, with the
/// label trimmed. `None` for an unknown kind or an empty label.
pub fn selector(kind: &str, label: &str) -> Option<String> {
    let kind = kind.trim().to_ascii_lowercase();
    // An asset type or subtype is tidied as the holdings' own are, so the two meet.
    let label = match kind.as_str() {
        "holding" => label.trim().to_string(),
        _ => crate::model::tidy_label(label),
    };
    (KINDS.contains(&kind.as_str()) && !label.is_empty()).then(|| format!("{kind}:{label}"))
}

/// The members in a cell such as `type: Stocks; subtype: US stocks`. A part
/// with no kind is read as an asset type.
pub fn parse_includes(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in text.split(';') {
        let entry = match part.split_once(':') {
            Some((kind, label)) => selector(kind, label),
            None => selector("type", part),
        };
        if let Some(entry) = entry {
            if !found.iter().any(|f| f.eq_ignore_ascii_case(&entry)) {
                found.push(entry);
            }
        }
    }
    found
}

/// The members as the sheet holds them: `type: Stocks; subtype: US stocks`.
pub fn includes_cell(includes: &[String]) -> String {
    includes
        .iter()
        .filter_map(|entry| entry.split_once(':'))
        .map(|(kind, label)| format!("{kind}: {label}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// One holding inside a group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct AllocationHolding {
    pub holding_id: String,
    pub name: String,
    /// What is counted: its value less any debt secured by it.
    pub value: f64,
    /// The debt secured by it, when there is one.
    pub loan: f64,
    /// The share of the holding that is in this group, as a percent: under
    /// 100 when the holding counts as several things.
    pub part_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct AllocationRow {
    pub group: String,
    pub target_pct: f64,
    pub band_pct: f64,
    pub value: f64,
    pub actual_pct: f64,
    /// How far the actual share is from the target, as a percent of the
    /// target. `None` when the target is zero.
    pub drift_pct: Option<f64>,
    /// The drift is beyond the band.
    pub outside: bool,
    /// What to buy (positive) or sell (negative) to be back on target.
    pub rebalance: f64,
    /// Largest first.
    pub holdings: Vec<AllocationHolding>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Allocation {
    pub plan: String,
    /// Everything the shares are of: the investable assets, at what is
    /// owned of them.
    pub total: f64,
    /// What the targets add up to: 100 when the plan is complete.
    pub target_total_pct: f64,
    pub rows: Vec<AllocationRow>,
    /// Investable holdings no group names. They count in `total`.
    pub unassigned: AllocationRow,
    /// Holdings marked as not investable, at what is owned of them.
    pub left_out: f64,
    /// Those holdings, largest first.
    pub left_out_holdings: Vec<AllocationHolding>,
    /// Debts secured by nothing, which no group is reduced by.
    pub debts_not_counted: f64,
    /// What is owed on properties beyond what they are worth. A property
    /// counts as nothing at worst, so this much debt shows nowhere above.
    pub owed_beyond_value: f64,
    /// Assets with no value today, by name. They count nowhere.
    pub unvalued: Vec<String>,
    /// Assets less debts, as far as they have a value. It equals `total`
    /// plus `left_out`, less `debts_not_counted` and `owed_beyond_value`.
    pub net_worth: f64,
}

/// What is owned of an asset: its value less the debts secured by it, and
/// the sum of those debts as far as the value covers them. Never below zero.
fn owned(view: &PortfolioView, holding: &HoldingView) -> (f64, f64) {
    let (equity, loan, _) = owned_and_short(view, holding);
    (equity, loan)
}

/// [`owned`], with what is owed beyond the asset's value.
fn owned_and_short(view: &PortfolioView, holding: &HoldingView) -> (f64, f64, f64) {
    let value = holding.value.unwrap_or(0.0).max(0.0);
    let loan: f64 = view
        .holdings
        .iter()
        .filter(|d| d.debt && d.secured_by.as_deref() == Some(holding.id.as_str()))
        .filter_map(|d| d.value)
        .sum();
    (
        (value - loan).max(0.0),
        loan.min(value),
        (loan - value).max(0.0),
    )
}

/// The view with every asset at what is owned of it, for showing the
/// composition on the same footing as the plans: a property's value and its
/// positions are reduced by the debt secured by it. Totals are not redone.
pub fn at_equity(view: &PortfolioView) -> PortfolioView {
    let mut result = view.clone();
    for index in 0..result.holdings.len() {
        let holding = &view.holdings[index];
        if holding.debt {
            continue;
        }
        let (equity, loan) = owned(view, holding);
        if loan <= 0.0 {
            continue;
        }
        let whole = holding.value.unwrap_or(0.0);
        let factor = if whole > 0.0 { equity / whole } else { 0.0 };
        result.holdings[index].value = Some(equity);
        for position in result
            .positions
            .iter_mut()
            .filter(|p| p.holding_id == holding.id)
        {
            position.value = position.value.map(|v| v * factor);
        }
    }
    result
}

/// Debts in the view that are secured by nothing in it.
pub fn unsecured_debts(view: &PortfolioView) -> f64 {
    view.holdings
        .iter()
        .filter(|d| {
            d.debt
                && !d
                    .secured_by
                    .as_deref()
                    .is_some_and(|id| view.holdings.iter().any(|h| h.id == id && !h.debt))
        })
        .filter_map(|d| d.value)
        .sum()
}

/// How exactly a group names a piece of a holding: 3 by the holding itself,
/// 2 by its subtype, 1 by its type, 0 not at all. `counts_as` is what the
/// piece counts as, when the holding is made of several things: it is read
/// as a subtype first and as a type second, and the holding's own type
/// still speaks for it when no group names the part.
fn claim(group: &TargetGroup, holding: &HoldingView, counts_as: Option<&str>) -> u8 {
    let same = |a: &str, b: &str| {
        crate::model::tidy_label(a).to_lowercase() == crate::model::tidy_label(b).to_lowercase()
    };
    let subtype = counts_as.unwrap_or(&holding.subtype);
    group
        .includes
        .iter()
        .filter_map(|entry| entry.split_once(':'))
        .map(|(kind, label)| match kind {
            "holding" if same(label, &holding.key) || same(label, &holding.name) => 3,
            "subtype" if !subtype.trim().is_empty() && same(label, subtype) => 2,
            "type" if counts_as.is_some_and(|part| same(label, part)) => 2,
            "type" if same(label, &holding.asset_type) => 1,
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// A holding in pieces: each part it counts as with its share, then what is
/// left over as the holding's own. The shares are fractions that add up to 1.
fn pieces(holding: &HoldingView) -> Vec<(Option<&str>, f64)> {
    let mut result = Vec::new();
    let mut left = 1.0_f64;
    for part in &holding.counts_as {
        let share = (part.pct / 100.0).clamp(0.0, left);
        if share > 0.0 {
            result.push((Some(part.label.as_str()), share));
            left -= share;
        }
    }
    if left > 1e-9 {
        result.push((None, left));
    }
    result
}

/// Where the portfolio stands against `plan`.
pub fn allocation(view: &PortfolioView, plan: &TargetPlan) -> Allocation {
    let mut rows: Vec<AllocationRow> = plan
        .groups
        .iter()
        .map(|group| AllocationRow {
            group: group.name.clone(),
            target_pct: group.target_pct,
            band_pct: group.band_pct,
            ..Default::default()
        })
        .collect();
    let mut unassigned = AllocationRow::default();
    let mut left_out = 0.0;
    let mut left_out_holdings = Vec::new();
    let mut owed_beyond_value = 0.0;
    let mut unvalued = Vec::new();
    for holding in view.holdings.iter().filter(|h| !h.debt) {
        if holding.value.is_none() {
            unvalued.push(display_name(holding));
        }
        let (value, loan, short) = owned_and_short(view, holding);
        owed_beyond_value += short;
        if value <= 0.0 {
            continue;
        }
        if holding.not_investable {
            left_out += value;
            left_out_holdings.push(AllocationHolding {
                holding_id: holding.id.clone(),
                name: display_name(holding),
                value,
                loan,
                part_pct: 100.0,
            });
            continue;
        }
        for (counts_as, share) in pieces(holding) {
            // The most exact claim wins; the earlier group wins a tie.
            let best = plan
                .groups
                .iter()
                .enumerate()
                .map(|(index, group)| (claim(group, holding, counts_as), index))
                .filter(|(strength, _)| *strength > 0)
                .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
            let row = match best {
                Some((_, index)) => &mut rows[index],
                None => &mut unassigned,
            };
            row.value += value * share;
            // Two parts of one holding can land in the same group.
            match row.holdings.iter_mut().find(|h| h.holding_id == holding.id) {
                Some(entry) => {
                    entry.value += value * share;
                    entry.loan += loan * share;
                    entry.part_pct += share * 100.0;
                }
                None => row.holdings.push(AllocationHolding {
                    holding_id: holding.id.clone(),
                    name: display_name(holding),
                    value: value * share,
                    loan: loan * share,
                    part_pct: share * 100.0,
                }),
            }
        }
    }

    let total: f64 = rows.iter().map(|r| r.value).sum::<f64>() + unassigned.value;
    for row in rows.iter_mut().chain(std::iter::once(&mut unassigned)) {
        row.holdings.sort_by(|a, b| {
            b.value
                .total_cmp(&a.value)
                .then_with(|| a.name.cmp(&b.name))
        });
        if total <= 0.0 {
            continue;
        }
        row.actual_pct = row.value / total * 100.0;
        row.rebalance = row.target_pct / 100.0 * total - row.value;
        if row.target_pct > 0.0 {
            let drift = (row.actual_pct / row.target_pct - 1.0) * 100.0;
            row.drift_pct = Some(drift);
            row.outside = drift.abs() > row.band_pct + 1e-9;
        }
    }
    // Nothing should be unassigned: whatever is there is off target.
    unassigned.group = String::new();
    unassigned.outside = unassigned.value > 0.0;
    left_out_holdings.sort_by(|a, b| {
        b.value
            .total_cmp(&a.value)
            .then_with(|| a.name.cmp(&b.name))
    });
    let debts_not_counted = unsecured_debts(view);
    Allocation {
        net_worth: total + left_out - debts_not_counted - owed_beyond_value,
        left_out_holdings,
        owed_beyond_value,
        unvalued,
        plan: plan.name.clone(),
        total,
        target_total_pct: plan.groups.iter().map(|g| g.target_pct).sum(),
        rows,
        unassigned,
        left_out,
        debts_not_counted,
    }
}

/// Where a group would stand once the proposed changes are made.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct AllocationAfter {
    pub value: f64,
    pub actual_pct: f64,
    /// As in [`AllocationRow`]: `None` when the target is zero.
    pub drift_pct: Option<f64>,
    pub outside: bool,
}

/// A holding in one account, as far as it counts in a group: what a sale
/// can be chosen from.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SalePosition {
    pub group: String,
    pub holding_id: String,
    pub name: String,
    /// The account; empty for lots held outside any.
    pub account: String,
    /// Whether a gain here is taxed: not in a tax-deferred or tax-free account.
    pub taxed: bool,
    /// What of it counts in the group, in the view currency.
    pub value: f64,
}

/// What the user chose to sell of one position.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SalePick {
    pub group: String,
    pub holding_id: String,
    pub account: String,
    /// How much to sell, in the view currency.
    pub amount: f64,
}

/// A lot, or a part of one, that a chosen sale would sell.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SoldLot {
    pub group: String,
    pub holding_id: String,
    pub name: String,
    /// The account the lot is in; empty for none.
    pub account: String,
    pub purchase_date: Option<String>,
    /// What is sold of it, in the view currency.
    pub proceeds: f64,
    /// The share of the lot that is sold, from 0 to 1.
    pub part: f64,
    /// What was paid for the part sold, in the view currency. `None` when
    /// the lot has no cost recorded: the whole of it then counts as gain.
    pub cost: Option<f64>,
    /// The proceeds less the cost. Negative for a loss.
    pub gain: f64,
    /// Whether the gain is taxed: not in a tax-deferred or tax-free account.
    pub taxed: bool,
}

/// What some chosen sales would sell, and the tax on it. An estimate for
/// planning: one rate on the whole gain, nothing about holding periods,
/// other income or what was realised earlier in the year.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SalePlan {
    /// In the order they are sold.
    pub lots: Vec<SoldLot>,
    pub proceeds: f64,
    /// The gains less the losses of what is taxed. May be negative.
    pub gain: f64,
    /// The rate on that gain; nothing on a loss.
    pub tax: f64,
    /// What was to be sold beyond what the positions hold.
    pub short: f64,
}

/// Whether a sale in an account with this tax treatment is taxed.
fn taxed(treatment: &str) -> bool {
    treatment.is_empty() || treatment.eq_ignore_ascii_case("Taxable")
}

/// A lot that can be sold, as far as its holding counts in a group.
struct Sellable<'a> {
    lot: &'a crate::valuation::LotView,
    /// What can be sold of it in the group, in the view currency.
    room: f64,
    /// What it cost for each unit of what it is worth. `None` when no cost is recorded.
    cost_rate: Option<f64>,
}

/// The lots of a holding that can be sold, at what of each counts in a
/// group that holds `counted_value` of the holding.
fn sellable(holding: &HoldingView, counted_value: f64) -> Vec<Sellable<'_>> {
    let Some(value) = holding.value.filter(|v| *v > 0.0) else {
        return Vec::new();
    };
    let lots: Vec<_> = holding
        .lots
        .iter()
        .filter(|l| !l.planned && !l.fee && l.quantity.is_some_and(|q| q > 0.0))
        .collect();
    let units: f64 = lots.iter().filter_map(|l| l.quantity).sum();
    if units <= 0.0 {
        return Vec::new();
    }
    // What of the holding counts in the group: less than all of it for a
    // fund split between groups, or a property with a loan.
    let counted = (counted_value / value).clamp(0.0, 1.0);
    let rate = holding.currency_rate.unwrap_or(1.0);
    lots.into_iter()
        .map(|lot| {
            let worth = value * lot.quantity.unwrap_or(0.0) / units;
            Sellable {
                lot,
                room: worth * counted,
                cost_rate: lot.cost_basis.map(|cost| cost * rate / worth),
            }
        })
        .collect()
}

/// The positions a sale can be chosen from: each holding of each group of
/// `result.rows`, account by account, the largest first within a group.
pub fn sale_positions(view: &PortfolioView, result: &Allocation) -> Vec<SalePosition> {
    let mut found = Vec::new();
    for row in &result.rows {
        let mut positions: Vec<SalePosition> = Vec::new();
        for held in &row.holdings {
            let Some(holding) = view.holdings.iter().find(|h| h.id == held.holding_id) else {
                continue;
            };
            for lot in sellable(holding, held.value) {
                let place = positions
                    .iter_mut()
                    .find(|p| p.holding_id == holding.id && p.account == lot.lot.account);
                match place {
                    Some(position) => position.value += lot.room,
                    None => positions.push(SalePosition {
                        group: row.group.clone(),
                        holding_id: holding.id.clone(),
                        name: display_name(holding),
                        account: lot.lot.account.clone(),
                        taxed: taxed(&lot.lot.tax_treatment),
                        value: lot.room,
                    }),
                }
            }
        }
        positions.sort_by(|a, b| {
            b.value
                .total_cmp(&a.value)
                .then_with(|| a.name.cmp(&b.name))
        });
        found.extend(positions);
    }
    found
}

/// The lots the chosen sales would sell, and the tax at `rate_pct`.
///
/// Which position to sell is the user's choice: the app does not know which
/// losing position is held from conviction, or which account cannot really
/// be sold from. Within the position chosen, the lots that cost the most
/// for what they are worth go first, which gives the smallest gain.
pub fn sale(
    view: &PortfolioView,
    result: &Allocation,
    picks: &[SalePick],
    rate_pct: f64,
) -> SalePlan {
    let mut sold = SalePlan::default();
    for pick in picks {
        let mut wanted = pick.amount;
        if wanted < 0.005 {
            continue;
        }
        let held = result
            .rows
            .iter()
            .find(|row| row.group == pick.group)
            .and_then(|row| {
                row.holdings
                    .iter()
                    .find(|h| h.holding_id == pick.holding_id)
            });
        let holding = view.holdings.iter().find(|h| h.id == pick.holding_id);
        let (Some(held), Some(holding)) = (held, holding) else {
            sold.short += wanted;
            continue;
        };
        let mut lots: Vec<_> = sellable(holding, held.value)
            .into_iter()
            .filter(|l| l.lot.account == pick.account)
            .collect();
        // The highest cost for its value first; a lot with no cost recorded last.
        lots.sort_by(|a, b| {
            b.cost_rate
                .unwrap_or(f64::NEG_INFINITY)
                .total_cmp(&a.cost_rate.unwrap_or(f64::NEG_INFINITY))
                .then(b.room.total_cmp(&a.room))
        });
        for lot in lots {
            if wanted < 0.005 {
                break;
            }
            let proceeds = wanted.min(lot.room);
            if proceeds <= 0.0 {
                continue;
            }
            wanted -= proceeds;
            let cost = lot.cost_rate.map(|rate| rate * proceeds);
            let gain = proceeds - cost.unwrap_or(0.0);
            let is_taxed = taxed(&lot.lot.tax_treatment);
            sold.proceeds += proceeds;
            if is_taxed {
                sold.gain += gain;
            }
            sold.lots.push(SoldLot {
                group: pick.group.clone(),
                holding_id: holding.id.clone(),
                name: display_name(holding),
                account: lot.lot.account.clone(),
                purchase_date: lot.lot.purchase_date.clone(),
                proceeds,
                part: proceeds / lot.room,
                cost,
                gain,
                taxed: is_taxed,
            });
        }
        sold.short += wanted.max(0.0);
    }
    sold.tax = sold.gain.max(0.0) * rate_pct.max(0.0) / 100.0;
    sold
}

/// The least change that brings the plan back inside its bands: what to
/// buy (positive) or sell (negative) of each group, one amount for each of
/// `result.rows` in order, in whole units.
///
/// Living inside the bands is the norm, so nothing aims at the targets:
///
/// - A group inside its band is never touched, however far from target.
///   Selling it would be a sale (and a tax bill) the plan did not ask for.
/// - A group beyond its band has to move at least to the edge of the band,
///   and may move as far as its target, no further.
/// - The sales pay for the purchases. Enough is sold to bring every group
///   of both sides inside its band, as far as the sellers' room to their
///   targets allows.
/// - Nothing is bought that the sales do not pay for. Where they fall
///   short, the groups under their bands share what there is and stay short
///   of them; where nothing is beyond its band on the selling side, nothing
///   is proposed, and what to sell is for the user to say.
/// - What the sales leave beyond what the buyers can take without passing
///   their targets is left to place.
///
/// The amounts are for groups. Which positions to sell, and so the tax, is
/// the user's choice afterwards (see [`sale`]). Holdings in no group are
/// not proposed for: the plan does not say what they are.
pub fn propose(result: &Allocation) -> Vec<f64> {
    let rows = &result.rows;
    // For each group beyond its band: the least it has to move to be inside
    // it again (with a unit to spare, so that rounding does not leave it on
    // the wrong side), and the most, which takes it to target. Both as
    // amounts without a sign; `buying` says which way.
    struct Reach {
        index: usize,
        buying: bool,
        least: f64,
        most: f64,
    }
    let reaches: Vec<Reach> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.outside && row.target_pct > 0.0 && result.total > 0.0)
        .map(|(index, row)| Reach {
            index,
            buying: row.rebalance > 0.0,
            least: least_move(row, result.total),
            most: row.rebalance.abs(),
        })
        .collect();
    let sums = |buying: bool| -> (f64, f64) {
        reaches
            .iter()
            .filter(|r| r.buying == buying)
            .fold((0.0, 0.0), |sum, r| (sum.0 + r.least, sum.1 + r.most))
    };
    // A side's total spread over its groups: every group its least, and of
    // what moves beyond that a part in proportion to its room up to target;
    // or, when there is not enough for that, in proportion to its least.
    let spread = |buying: bool, total: f64| -> Vec<f64> {
        let (least, most) = sums(buying);
        let mut amounts = vec![0.0; rows.len()];
        for reach in reaches.iter().filter(|r| r.buying == buying) {
            let amount = if total < least {
                reach.least * total / least
            } else if most > least {
                reach.least
                    + (reach.most - reach.least) * ((total - least) / (most - least)).min(1.0)
            } else {
                reach.least
            };
            amounts[reach.index] = if buying { amount } else { -amount };
        }
        amounts
    };
    let (buy_least, buy_most) = sums(true);
    let (sell_least, sell_most) = sums(false);
    let mut amounts = spread(false, buy_least.max(sell_least).min(sell_most));
    for amount in amounts.iter_mut() {
        *amount = amount.round();
    }
    let sold: f64 = -amounts.iter().sum::<f64>();
    // Whole units, and no more than the sale leaves.
    let buying = sold.min(buy_most).floor();
    let mut bought = spread(true, buying);
    for amount in bought.iter_mut() {
        *amount = amount.round();
    }
    let over = bought.iter().sum::<f64>() - buying;
    if over != 0.0 {
        if let Some(largest) = bought.iter_mut().max_by(|a, b| a.total_cmp(b)) {
            *largest -= over;
        }
    }
    for (amount, buy) in amounts.iter_mut().zip(bought) {
        *amount += buy;
    }
    amounts
}

/// The least a group beyond its band has to be bought or sold to be inside
/// it again, with a unit to spare so that rounding does not leave it on the
/// wrong side, and never more than takes it to target. Zero for a group
/// inside its band.
pub fn least_move(row: &AllocationRow, total: f64) -> f64 {
    if !row.outside || row.target_pct <= 0.0 || total <= 0.0 {
        return 0.0;
    }
    let side = row.rebalance.signum();
    // Over target, it is sold down to the upper edge; under, bought up to the lower one.
    let edge = row.target_pct * (1.0 - side * row.band_pct / 100.0) / 100.0 * total;
    ((edge - row.value).abs().ceil() + 1.0).min(row.rebalance.abs())
}

/// Each group of `result.rows` after buying or selling `amounts` of it (one
/// for each row, in order; a missing one is no change), with `tax` paid out
/// of the plan on what is sold. The shares are of the plan's total less that
/// tax, whatever the amounts add up to: changes that do not yet add up are
/// unfinished, and what is left to place will come from, or go to, the rest
/// of the same plan. Counting the total with them would make every share
/// look wrong until the last amount is typed.
pub fn after(result: &Allocation, amounts: &[f64], tax: f64) -> Vec<AllocationAfter> {
    let change = |index: usize| amounts.get(index).copied().unwrap_or(0.0);
    let total = total_after(result, tax);
    result
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let value = row.value + change(index);
            let actual_pct = if total > 0.0 {
                value / total * 100.0
            } else {
                0.0
            };
            let drift_pct = (row.target_pct > 0.0 && total > 0.0)
                .then(|| (actual_pct / row.target_pct - 1.0) * 100.0);
            AllocationAfter {
                value,
                actual_pct,
                drift_pct,
                outside: drift_pct.is_some_and(|d| d.abs() > row.band_pct + 1e-9),
            }
        })
        .collect()
}

/// What the plan holds once `tax` on the sales has been paid out of it.
pub fn total_after(result: &Allocation, tax: f64) -> f64 {
    (result.total - tax.max(0.0)).max(0.0)
}

/// A plan to start from: a group for each asset type among the investable
/// assets, with today's shares, rounded to whole percents that add up to
/// 100, as the targets.
pub fn starter_plan(view: &PortfolioView, name: &str) -> TargetPlan {
    let mut types: Vec<(String, f64)> = Vec::new();
    for holding in view
        .holdings
        .iter()
        .filter(|h| !h.debt && !h.not_investable)
    {
        let (value, _) = owned(view, holding);
        let label = holding.asset_type.trim();
        if value <= 0.0 || label.is_empty() {
            continue;
        }
        match types
            .iter_mut()
            .find(|(t, _)| t.eq_ignore_ascii_case(label))
        {
            Some(entry) => entry.1 += value,
            None => types.push((label.to_string(), value)),
        }
    }
    types.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total: f64 = types.iter().map(|(_, v)| v).sum();
    // Whole percents by largest remainder, so they add up to 100.
    let exact: Vec<f64> = types.iter().map(|(_, v)| v / total * 100.0).collect();
    let mut whole: Vec<f64> = exact.iter().map(|e| e.floor()).collect();
    let mut order: Vec<usize> = (0..exact.len()).collect();
    order.sort_by(|a, b| (exact[*b] - whole[*b]).total_cmp(&(exact[*a] - whole[*a])));
    let short = (100.0 - whole.iter().sum::<f64>()).round().max(0.0) as usize;
    for index in order.into_iter().take(short) {
        whole[index] += 1.0;
    }
    TargetPlan {
        name: name.trim().to_string(),
        groups: types
            .iter()
            .zip(whole)
            .map(|((label, _), target)| TargetGroup {
                name: label.clone(),
                target_pct: target,
                band_pct: if label.eq_ignore_ascii_case("crypto") {
                    CRYPTO_BAND
                } else {
                    DEFAULT_BAND
                },
                includes: vec![format!("type:{label}")],
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn holding(key: &str, kind: &str, subtype: &str, value: f64) -> HoldingView {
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
            quantity: 1.0,
            price: Some(value),
            price_currency: "USD".into(),
            value: Some(value),
            cost: None,
            gain: None,
            gain_pct: None,
            day_change: None,
            day_change_pct: None,
            as_of: None,
            price_date: None,
            problem: None,
            yield_pct: None,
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
            lots: Vec::new(),
        }
    }

    fn group(name: &str, target: f64, band: f64, includes: &[&str]) -> TargetGroup {
        TargetGroup {
            name: name.into(),
            target_pct: target,
            band_pct: band,
            includes: includes.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn portfolio() -> PortfolioView {
        let mut mortgage = holding("Mortgage", "Debt", "Mortgage", 300_000.0);
        mortgage.debt = true;
        mortgage.secured_by = Some("h_House".into());
        let mut card = holding("Card", "Debt", "", 5_000.0);
        card.debt = true;
        let mut home = holding("Home", "Real estate", "Primary home", 900_000.0);
        home.not_investable = true;
        PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![
                holding("VTI", "Stocks", "US stocks", 500_000.0),
                holding("VXUS", "Stocks", "International markets stocks", 100_000.0),
                holding("BTC", "Crypto", "Bitcoin", 100_000.0),
                // Worth 500,000 with 300,000 owed on it.
                holding("House", "Real estate", "Rental property", 500_000.0),
                holding("Savings", "Cash", "Savings", 100_000.0),
                mortgage,
                card,
                home,
            ],
            ..Default::default()
        }
    }

    #[test]
    fn groups_take_what_names_them_most_exactly_at_what_is_owned() {
        let plan = TargetPlan {
            name: "By type".into(),
            groups: vec![
                group("Stocks", 50.0, 20.0, &["type:Stocks"]),
                group("US", 30.0, 20.0, &["subtype:us stocks"]),
                group("Bitcoin", 5.0, 50.0, &["holding:BTC"]),
                group("Property", 15.0, 20.0, &["type:Real estate"]),
            ],
        };
        let result = allocation(&portfolio(), &plan);
        // 500 + 100 + 100 + (500 - 300) + 100, in thousands. The home is
        // left out and the card is set against nothing.
        assert!(close(result.total, 1_000_000.0));
        assert!(close(result.left_out, 900_000.0));
        assert_eq!(result.left_out_holdings[0].name, "Home");
        assert!(close(result.debts_not_counted, 5_000.0));
        // Everything is accounted for: assets of 2,200,000 less 305,000 owed.
        assert!(close(result.net_worth, 1_895_000.0));
        assert!(close(result.owed_beyond_value, 0.0));
        assert!(result.unvalued.is_empty());
        assert!(close(result.target_total_pct, 100.0));
        let values: Vec<(&str, f64)> = result
            .rows
            .iter()
            .map(|r| (r.group.as_str(), r.value))
            .collect();
        assert_eq!(
            values,
            vec![
                // VTI goes to US, which names its subtype.
                ("Stocks", 100_000.0),
                ("US", 500_000.0),
                ("Bitcoin", 100_000.0),
                ("Property", 200_000.0),
            ]
        );
        assert!(close(result.rows[3].holdings[0].loan, 300_000.0));
        // US is at 50% against a target of 30%: 66.7% over, outside 20%.
        let us = &result.rows[1];
        assert!(close(us.actual_pct, 50.0));
        assert!((us.drift_pct.unwrap() - 66.666_666).abs() < 1e-3);
        assert!(us.outside);
        assert!(close(us.rebalance, -200_000.0));
        // Bitcoin is at 10% against 5%: 100% over, outside even 50%.
        assert!(result.rows[2].outside);
        // Property is at 20% against 15%: 33% over.
        assert!(result.rows[3].outside);
        // Cash is named by no group.
        assert!(close(result.unassigned.value, 100_000.0));
        assert_eq!(result.unassigned.holdings[0].name, "Savings");
        assert!(result.unassigned.outside);
    }

    fn lot(
        quantity: f64,
        cost: Option<f64>,
        account: &str,
        treatment: &str,
    ) -> crate::valuation::LotView {
        crate::valuation::LotView {
            id: format!("l{quantity}{account}"),
            quantity: Some(quantity),
            purchase_date: None,
            cost_basis: cost,
            account: account.into(),
            owner: String::new(),
            tax_treatment: treatment.into(),
            pieces: None,
            note: String::new(),
            planned: false,
            fee: false,
        }
    }

    /// A plan of single holdings, each (name, target %, band %, value, lots as (share of it, cost, tax treatment)).
    #[allow(clippy::type_complexity)]
    fn held(
        groups: &[(&str, f64, f64, f64, &[(f64, Option<f64>, &str)])],
    ) -> (PortfolioView, Allocation) {
        let holdings = groups
            .iter()
            .map(|(name, _, _, value, lots)| {
                let mut holding = holding(name, name, "", *value);
                holding.lots = lots
                    .iter()
                    .enumerate()
                    .map(|(index, (share, cost, treatment))| {
                        lot(*share, *cost, &format!("A{index}"), treatment)
                    })
                    .collect();
                if holding.lots.is_empty() {
                    holding.lots = vec![lot(1.0, Some(*value), "", "")];
                }
                holding.quantity = holding.lots.iter().filter_map(|l| l.quantity).sum();
                holding
            })
            .collect();
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings,
            ..Default::default()
        };
        let plan = TargetPlan {
            name: "P".into(),
            groups: groups
                .iter()
                .map(|(name, target, band, _, _)| {
                    group(name, *target, *band, &[&format!("type:{name}")])
                })
                .collect(),
        };
        let result = allocation(&view, &plan);
        (view, result)
    }

    #[test]
    fn a_proposal_brings_groups_inside_their_bands_and_leaves_the_rest_alone() {
        // Isaac's case, of 1,000,000. Stocks 8% over a target of 50, inside its
        // band of 20. Gold at 0.8 against 10 (92% under). Cash at 17 against 10
        // (70% over). The rest, 28.2 against 30, is inside its band.
        let (_, result) = held(&[
            ("Stocks", 50.0, 20.0, 540_000.0, &[]),
            ("Gold", 10.0, 20.0, 8_000.0, &[]),
            ("Cash", 10.0, 20.0, 170_000.0, &[]),
            ("Rest", 30.0, 20.0, 282_000.0, &[]),
        ]);
        assert!(!result.rows[0].outside && !result.rows[3].outside);
        assert!(result.rows[1].outside && result.rows[2].outside);
        let amounts = propose(&result);
        // Stocks are not sold, and nothing inside its band is touched.
        assert_eq!((amounts[0], amounts[3]), (0.0, 0.0));
        // Gold needs 72,000 to reach its band (80,000); cash has only 70,000
        // to its target, and gives that. Gold gets what was sold, no more,
        // and stays a little short of its band.
        assert_eq!(amounts[2], -70_000.0);
        assert_eq!(amounts[1], 70_000.0);
        let then = after(&result, &amounts, 0.0);
        assert!(!then[2].outside);
        assert!(close(then[2].actual_pct, 10.0));
        assert!(then[1].outside);
    }

    #[test]
    fn a_proposal_moves_no_more_than_the_bands_ask_for() {
        // Of 1,000,000: the first is 30% over 30 (band 20), the second 30%
        // under 30 (band 20), the third on its target of 40.
        let (_, result) = held(&[
            ("A", 30.0, 20.0, 390_000.0, &[]),
            ("B", 30.0, 20.0, 210_000.0, &[]),
            ("C", 40.0, 20.0, 400_000.0, &[]),
        ]);
        let amounts = propose(&result);
        // Each is 30,000 beyond its band and 90,000 from target: 30,001 moves, not 90,000.
        assert_eq!(amounts, vec![-30_001.0, 30_001.0, 0.0]);
        assert!(after(&result, &amounts, 0.0).iter().all(|a| !a.outside));

        // One needs more than the other: the larger need is what moves, and
        // the other goes further inside its band, towards its target.
        let (_, result) = held(&[
            ("A", 30.0, 20.0, 420_000.0, &[]),
            ("B", 30.0, 20.0, 230_000.0, &[]),
            ("C", 40.0, 20.0, 350_000.0, &[]),
        ]);
        let amounts = propose(&result);
        assert_eq!(amounts, vec![-60_001.0, 60_001.0, 0.0]);
        assert!(after(&result, &amounts, 0.0).iter().all(|a| !a.outside));

        // Nothing beyond its band: nothing is proposed, however uneven.
        let (_, result) = held(&[
            ("A", 50.0, 20.0, 540_000.0, &[]),
            ("B", 50.0, 20.0, 460_000.0, &[]),
        ]);
        assert_eq!(propose(&result), vec![0.0, 0.0]);
    }

    #[test]
    fn a_proposal_with_one_side_only_buys_nothing_it_cannot_pay_for() {
        // Only the first is beyond its band, over; the others are under and inside theirs.
        let (_, result) = held(&[
            ("A", 40.0, 20.0, 500_000.0, &[]),
            ("B", 30.0, 25.0, 240_000.0, &[]),
            ("C", 30.0, 25.0, 260_000.0, &[]),
        ]);
        let amounts = propose(&result);
        // It is sold down to its band (48%): 20,001. What to buy with that is left to place.
        assert_eq!(amounts, vec![-20_001.0, 0.0, 0.0]);
        assert!(!after(&result, &amounts, 0.0)[0].outside);

        // Only the first is beyond its band, under: nothing is sold to pay for it, so nothing is proposed.
        let (_, result) = held(&[
            ("A", 40.0, 20.0, 300_000.0, &[]),
            ("B", 30.0, 25.0, 340_000.0, &[]),
            ("C", 30.0, 25.0, 360_000.0, &[]),
        ]);
        assert!(result.rows[0].outside && !result.rows[1].outside);
        assert_eq!(propose(&result), vec![0.0, 0.0, 0.0]);
        // No change given: where it stands now.
        let now = after(&result, &[], 0.0);
        assert!(now[0].outside);
        assert!(close(now[0].actual_pct, result.rows[0].actual_pct));
    }

    #[test]
    fn the_tax_on_a_sale_leaves_the_plan_and_the_shares_are_of_what_remains() {
        let (_, result) = held(&[
            ("A", 50.0, 20.0, 600_000.0, &[]),
            ("B", 50.0, 20.0, 400_000.0, &[]),
        ]);
        // 100,000 sold, 20,000 of it tax, 80,000 bought: 980,000 remains.
        let then = after(&result, &[-100_000.0, 80_000.0], 20_000.0);
        assert!(close(total_after(&result, 20_000.0), 980_000.0));
        assert!(close(then[0].value + then[1].value, 980_000.0));
        assert!(close(then[0].actual_pct + then[1].actual_pct, 100.0));
        assert!(close(then[0].actual_pct, 500_000.0 / 980_000.0 * 100.0));
    }

    #[test]
    fn a_sale_is_of_the_position_chosen_and_takes_its_dearest_lots_first() {
        // A, worth 390,000, in four equal lots of 97,500: three in a brokerage
        // account (one at a loss, one that gained a quarter, one with no cost
        // recorded) and one in a retirement account.
        let lots: &[(f64, Option<f64>, &str)] = &[
            (1.0, Some(78_000.0), ""),
            (1.0, None, ""),
            (1.0, Some(110_000.0), ""),
            (1.0, Some(10_000.0), "Tax-deferred"),
        ];
        let (mut view, result) = held(&[
            ("A", 30.0, 20.0, 390_000.0, lots),
            ("B", 30.0, 20.0, 210_000.0, &[]),
            ("C", 40.0, 20.0, 400_000.0, &[]),
        ]);
        for (index, lot) in view.holdings[0].lots.iter_mut().enumerate() {
            lot.account = if index == 3 {
                "IRA".into()
            } else {
                "Brokerage".into()
            };
        }
        let result = allocation(
            &view,
            &TargetPlan {
                name: "P".into(),
                groups: result
                    .rows
                    .iter()
                    .map(|r| {
                        group(
                            &r.group,
                            r.target_pct,
                            r.band_pct,
                            &[&format!("type:{}", r.group)],
                        )
                    })
                    .collect(),
            },
        );

        // What can be chosen from: A in each of its accounts, and the others.
        let positions = sale_positions(&view, &result);
        let of_a: Vec<(&str, f64, bool)> = positions
            .iter()
            .filter(|p| p.group == "A")
            .map(|p| (p.account.as_str(), p.value.round(), p.taxed))
            .collect();
        assert_eq!(
            of_a,
            vec![("Brokerage", 292_500.0, true), ("IRA", 97_500.0, false)]
        );
        assert_eq!(positions.len(), 4);

        let pick = |account: &str, amount: f64| SalePick {
            group: "A".into(),
            holding_id: "h_A".into(),
            account: account.into(),
            amount,
        };
        // 150,000 of the brokerage account: the lot at a loss (the dearest)
        // whole, then 52,500 of the one that gained a quarter. The lot with
        // no cost is last, and the retirement account is not touched.
        let sold = sale(&view, &result, &[pick("Brokerage", 150_000.0)], 20.0);
        let taken: Vec<(Option<f64>, f64)> = sold
            .lots
            .iter()
            .map(|l| (l.cost.map(f64::round), l.proceeds.round()))
            .collect();
        assert_eq!(
            taken,
            vec![(Some(110_000.0), 97_500.0), (Some(42_000.0), 52_500.0)]
        );
        assert!(sold
            .lots
            .iter()
            .all(|l| l.account == "Brokerage" && l.taxed));
        // A loss of 12,500 and a gain of 10,500: no tax.
        assert!(close(sold.gain, -2_000.0));
        assert!(close(sold.tax, 0.0));

        // All of the brokerage account and more: the lot with no cost counts
        // as all gain, and what the position does not hold is reported.
        let sold = sale(&view, &result, &[pick("Brokerage", 300_000.0)], 20.0);
        assert!(close(sold.proceeds, 292_500.0));
        assert!(close(sold.short, 7_500.0));
        assert_eq!(sold.lots.last().unwrap().cost, None);
        assert!(close(sold.gain, -12_500.0 + 19_500.0 + 97_500.0));
        assert!(close(sold.tax, 20_900.0));

        // The retirement account: a gain, and no tax on it.
        let sold = sale(&view, &result, &[pick("IRA", 50_000.0)], 20.0);
        assert!(close(sold.proceeds, 50_000.0));
        assert!(!sold.lots[0].taxed);
        assert!(close(sold.gain, 0.0) && close(sold.tax, 0.0));

        // The least each group has to move to be inside its band again.
        assert_eq!(least_move(&result.rows[0], result.total), 30_001.0);
        assert_eq!(least_move(&result.rows[2], result.total), 0.0);
    }

    #[test]
    fn what_is_in_no_group_is_not_proposed_for() {
        let mut view = portfolio();
        view.holdings.retain(|h| !h.debt && !h.not_investable);
        // Stocks far over its target, crypto far under, and the rest named by no group.
        let plan = TargetPlan {
            name: "P".into(),
            groups: vec![
                group("Stocks", 30.0, 10.0, &["type:Stocks"]),
                group("Crypto", 30.0, 10.0, &["type:Crypto"]),
            ],
        };
        let result = allocation(&view, &plan);
        assert!(result.unassigned.value > 0.0);
        let amounts = propose(&result);
        assert_eq!(amounts.len(), 2);
        assert!(amounts[0] < 0.0 && amounts[1] > 0.0);
        assert!(close(amounts.iter().sum(), 0.0));
    }

    #[test]
    fn a_fund_made_of_several_things_is_split_between_groups() {
        let mut fund = holding("Global fund", "Stocks", "", 100_000.0);
        fund.counts_as = parse_counts("US stocks 55%; Developed markets stocks: 30; Bonds 5%");
        assert_eq!(
            counts_cell(&fund.counts_as),
            "US stocks 55%; Developed markets stocks 30%; Bonds 5%"
        );
        let view = PortfolioView {
            view_currency: "USD".into(),
            holdings: vec![fund, holding("VTI", "Stocks", "US stocks", 100_000.0)],
            ..Default::default()
        };
        let detailed = TargetPlan {
            name: "Detailed".into(),
            groups: vec![
                group("US", 50.0, 20.0, &["subtype:US stocks"]),
                group(
                    "Developed",
                    20.0,
                    20.0,
                    &["subtype:Developed markets stocks"],
                ),
                group("Other stocks", 20.0, 20.0, &["type:Stocks"]),
                group("Fixed income", 10.0, 20.0, &["type:Bonds"]),
            ],
        };
        let result = allocation(&view, &detailed);
        let values: Vec<(&str, f64)> = result
            .rows
            .iter()
            .map(|r| (r.group.as_str(), r.value.round()))
            .collect();
        // 55, 30 and 5 thousand go where they count; the 10 left over is
        // the fund's own, placed by its type.
        assert_eq!(
            values,
            vec![
                ("US", 155_000.0),
                ("Developed", 30_000.0),
                ("Other stocks", 10_000.0),
                ("Fixed income", 5_000.0),
            ]
        );
        let part = &result.rows[0].holdings[1];
        assert_eq!(part.name, "Global fund");
        assert!(close(part.part_pct, 55.0));
        assert!(close(result.unassigned.value, 0.0));

        // A plan that only knows types: the stock parts follow the fund's
        // type, the bond part goes to bonds.
        let simple = TargetPlan {
            name: "Simple".into(),
            groups: vec![
                group("Equity", 90.0, 20.0, &["type:Stocks"]),
                group("Fixed income", 10.0, 20.0, &["type:Bonds"]),
            ],
        };
        let result = allocation(&view, &simple);
        assert!(close(result.rows[0].value, 195_000.0));
        assert!(close(result.rows[0].holdings.len() as f64, 2.0));
        assert!(close(result.rows[1].value, 5_000.0));
        // A plan that names the fund itself takes all of it.
        let whole = TargetPlan {
            name: "Whole".into(),
            groups: vec![
                group("The fund", 50.0, 20.0, &["holding:Global fund"]),
                group("US", 50.0, 20.0, &["subtype:US stocks"]),
            ],
        };
        let result = allocation(&view, &whole);
        assert!(close(result.rows[0].value, 100_000.0));
        assert!(close(result.rows[0].holdings[0].part_pct, 100.0));
    }

    #[test]
    fn what_counts_nowhere_is_reported() {
        let mut view = portfolio();
        // The mortgage grows past what the house is worth, and the coin
        // loses its price.
        view.holdings[5].value = Some(560_000.0);
        view.holdings[2].value = None;
        let plan = starter_plan(&view, "x");
        let result = allocation(&view, &plan);
        assert!(close(result.owed_beyond_value, 60_000.0));
        assert_eq!(result.unvalued, vec!["BTC"]);
        // 600,000 of stocks and 100,000 of cash in the plan; the house
        // counts as nothing.
        assert!(close(result.total, 700_000.0));
        // 700,000 + 900,000 left out - 5,000 - 60,000, which is assets of
        // 2,100,000 less debts of 565,000.
        assert!(close(result.net_worth, 1_535_000.0));
    }

    #[test]
    fn drift_inside_the_band_is_not_flagged() {
        let plan = TargetPlan {
            name: "Simple".into(),
            groups: vec![
                group("Growth", 75.0, 20.0, &["type:Stocks", "type:Crypto"]),
                group("Rest", 25.0, 20.0, &["type:Real estate", "type:Cash"]),
            ],
        };
        let result = allocation(&portfolio(), &plan);
        // 70% against 75% is 6.7% under; 30% against 25% is 20% over, which
        // is on the edge of the band and not beyond it.
        assert!((result.rows[0].drift_pct.unwrap() + 6.666_666).abs() < 1e-3);
        assert!(!result.rows[0].outside);
        assert!(close(result.rows[0].rebalance, 50_000.0));
        assert!(close(result.rows[1].drift_pct.unwrap(), 20.0));
        assert!(!result.rows[1].outside);
        assert!(close(result.unassigned.value, 0.0));
        assert!(!result.unassigned.outside);
    }

    #[test]
    fn a_starter_plan_has_a_group_per_type_adding_up_to_a_hundred() {
        let plan = starter_plan(&portfolio(), " Mine ");
        assert_eq!(plan.name, "Mine");
        let groups: Vec<(&str, f64, f64)> = plan
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.target_pct, g.band_pct))
            .collect();
        assert_eq!(
            groups,
            vec![
                ("Stocks", 60.0, 20.0),
                ("Real estate", 20.0, 20.0),
                ("Cash", 10.0, 20.0),
                ("Crypto", 10.0, 50.0),
            ]
        );
        assert_eq!(plan.groups[0].includes, vec!["type:Stocks"]);
        // Shares that do not divide evenly still add up.
        let mut view = portfolio();
        view.holdings.truncate(3);
        view.holdings[2].value = Some(150_000.0);
        let plan = starter_plan(&view, "x");
        assert!(close(
            plan.groups.iter().map(|g| g.target_pct).sum::<f64>(),
            100.0
        ));
    }

    #[test]
    fn members_are_read_from_and_written_to_a_cell() {
        let read = parse_includes(
            " Type: Stocks ; subtype:US stocks; Gold; holding: BTC ;; bogus: x; type:stocks",
        );
        assert_eq!(
            read,
            vec![
                "type:Stocks",
                "subtype:US stocks",
                "type:Gold",
                "holding:BTC"
            ]
        );
        assert_eq!(
            includes_cell(&read),
            "type: Stocks; subtype: US stocks; type: Gold; holding: BTC"
        );
    }

    #[test]
    fn the_view_at_equity_reduces_a_property_and_its_positions() {
        let mut view = portfolio();
        view.positions = vec![crate::valuation::Position {
            holding_id: "h_House".into(),
            account: String::new(),
            owner: "Ann".into(),
            tax_treatment: String::new(),
            debt: false,
            quantity: 1.0,
            value: Some(250_000.0),
            cost: None,
            gain: None,
            gain_pct: None,
            day_change: None,
            day_change_pct: None,
        }];
        let net = at_equity(&view);
        let house = net.holdings.iter().find(|h| h.key == "House").unwrap();
        assert!(close(house.value.unwrap(), 200_000.0));
        // Ann's half of the house is worth 40% of what it was.
        assert!(close(net.positions[0].value.unwrap(), 100_000.0));
        assert!(close(net.holdings[0].value.unwrap(), 500_000.0));
    }
}
