//! The holding editor's form, without its screen: what each kind of holding
//! sets, how a holding is read into the fields, and what a save writes.
//!
//! The apps hold what is typed and draw it; this module decides what it
//! means, so that the Mac, the iPhone and Android cannot drift apart and the
//! rules can be tested. Everything here is pure: nothing is read or written.

use crate::allocation::{parse_counts, CountsAs};
use crate::dates;
use crate::edits::{BondTerms, HoldingPatch, LotPatch, NewHolding, NewLot, PriceInput};
use crate::valuation::{Distribution, HoldingView, LotView, OffPlanView, Pieces};

/// The symbol physical gold is priced with: gold per troy ounce.
pub const GOLD_SYMBOL: &str = "COMEX:GCW00";
const OUNCE_GRAMS: f64 = 31.103_476_8;
/// Weights gold is entered in, and the grams in one of each.
const GOLD_UNITS: [(&str, f64); 4] = [
    ("g", 1.0),
    ("oz", OUNCE_GRAMS),
    ("tola", 11.663_803_8),
    ("kg", 1000.0),
];
const BANK_KINDS: [&str; 3] = ["Checking", "Savings", "Business checking"];
/// Notes and coins: the subtype that tells them from a bank account.
pub const PHYSICAL_CASH: &str = "Physical cash";

/// How a holding gets its price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum FormKind {
    Market,
    Manual,
    Formula,
}

/// What an own-value holding is, which decides what the form asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum FormPreset {
    Plain,
    Bank,
    /// Notes and coins: a currency and an amount, and nothing it pays.
    Cash,
    Deposit,
    Fund,
    Bond,
    Property,
    OffPlan,
    Personal,
    PrivateFund,
    Mortgage,
    Debt,
}

/// What recording a sale asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum SaleAsk {
    /// All of it at once: only what it fetched.
    Whole,
    /// How many units of each lot, at a price or for a total.
    Units,
    /// How many shares of each lot of a money market fund. A share is worth
    /// 1, so the total may be left out.
    Shares,
    /// How much face of each lot of a bond, for a total.
    Face,
}

/// What was typed as sold from one lot.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SaleLot {
    pub lot_id: String,
    pub sold: String,
}

/// How dates are typed and shown. The spreadsheet always holds year-month-day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum DateStyle {
    Iso,
    Us,
    DayFirst,
    Words,
}

/// What the form needs to know about dates on this device.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FormDates {
    pub style: DateStyle,
    /// The device's region writes the month first. Only asked where the
    /// chosen style spells the month and figures alone are typed.
    pub month_first_region: bool,
    /// Today, `YYYY-MM-DD`, as the device has it.
    pub today: String,
}

/// One lot as the form holds it: every figure as typed.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FormLot {
    /// The id of the lot in the spreadsheet, or empty for one being added.
    pub original: String,
    pub quantity: String,
    pub date: String,
    pub cost: String,
    /// The account's name, or empty when the lot is held outside any account.
    pub account: String,
    /// Who owns it. In an account the owner is the account's, not the lot's.
    pub owner: String,
    /// Properties and debts: this owner's share of the whole, in percent.
    pub share: String,
    pub note: String,
    /// Physical gold: how many pieces, what one weighs, in what, and how pure.
    pub count: String,
    pub weight: String,
    pub unit: String,
    pub karat: String,
    /// A schedule row still to be confirmed, and its date and amount as they
    /// were read.
    pub planned: bool,
    pub planned_as: String,
}

/// A payment received, while it is being typed.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FormPayment {
    pub date: String,
    pub amount: String,
    pub note: String,
    /// Kept from the spreadsheet; a new payment gets the holding's usual kind.
    pub kind: String,
}

/// Everything typed into the holding editor.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HoldingForm {
    pub kind: FormKind,
    pub preset: FormPreset,
    pub symbol: String,
    pub name: String,
    pub value: String,
    pub formula: String,
    pub currency: String,
    pub asset_type: String,
    pub subtype: String,
    pub theme: String,
    /// Kept with the holding as typed: sources, links, a word for someone.
    pub notes: String,
    pub debt: bool,
    pub principal: String,
    pub opened: String,
    /// Debts: the key of the property that secures it, or empty.
    pub secured_by: String,
    pub maturity: String,
    pub coupon: String,
    pub frequency: String,
    pub identifier: String,
    pub rate: String,
    pub property_date: String,
    pub property_paid: String,
    pub income: String,
    pub pay_yield: String,
    pub pay_dividend: String,
    pub pay_months: Vec<u32>,
    /// The holding pays no income: kept as a yield of zero.
    pub pays_nothing: bool,
    pub tax_kind: String,
    pub not_investable: bool,
    pub counts_as: String,
    pub commitment: String,
    /// A property under construction: the agreed price. Its lots are the
    /// schedule, `plan_owners` who owns it and `fees` what is paid on top.
    pub contract: String,
    pub lots: Vec<FormLot>,
    pub plan_owners: Vec<FormLot>,
    pub fees: Vec<FormLot>,
    pub payments: Vec<FormPayment>,
}

/// An empty form for a new holding, in the portfolio's currency.
pub fn blank(currency: &str) -> HoldingForm {
    HoldingForm {
        kind: FormKind::Market,
        preset: FormPreset::Plain,
        symbol: String::new(),
        name: String::new(),
        value: String::new(),
        formula: String::new(),
        currency: currency.to_string(),
        asset_type: String::new(),
        subtype: String::new(),
        theme: String::new(),
        notes: String::new(),
        debt: false,
        principal: String::new(),
        opened: String::new(),
        secured_by: String::new(),
        maturity: String::new(),
        coupon: String::new(),
        frequency: String::new(),
        identifier: String::new(),
        rate: String::new(),
        property_date: String::new(),
        property_paid: String::new(),
        income: String::new(),
        pay_yield: String::new(),
        pay_dividend: String::new(),
        pay_months: Vec::new(),
        pays_nothing: false,
        tax_kind: String::new(),
        not_investable: false,
        counts_as: String::new(),
        commitment: String::new(),
        contract: String::new(),
        lots: vec![new_lot()],
        plan_owners: vec![new_lot()],
        fees: Vec::new(),
        payments: Vec::new(),
    }
}

/// A lot with nothing typed. Gold starts in grams.
pub fn new_lot() -> FormLot {
    FormLot {
        unit: "g".to_string(),
        ..FormLot::default()
    }
}

/// Why a form cannot be saved as it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub message: String,
    /// It was refused over the value: the apps outline that box.
    pub value: bool,
}

type Checked<T> = std::result::Result<T, Refusal>;

fn refuse<T>(message: impl Into<String>) -> Checked<T> {
    Err(Refusal {
        message: message.into(),
        value: false,
    })
}

fn refuse_value<T>(message: impl Into<String>) -> Checked<T> {
    Err(Refusal {
        message: message.into(),
        value: true,
    })
}

/// What a save does, as the things the apps already know how to send.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// A new holding with its lots, and the payments typed on the way in.
    Add {
        holding: NewHolding,
        lots: Vec<NewLot>,
        payments: Vec<Distribution>,
    },
    /// A change to a holding. `payments` is set only where they changed.
    Update {
        patch: HoldingPatch,
        edits: Vec<(String, LotPatch)>,
        added: Vec<NewLot>,
        removed: Vec<String>,
        payments: Option<Vec<Distribution>>,
    },
}

// MARK: Numbers and dates, as fields hold them

/// A number typed by the user. Accepts thousands separators.
pub fn parse_number(text: &str) -> Option<f64> {
    let bare = text.trim().replace(',', "");
    if bare.is_empty() {
        return None;
    }
    bare.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A number as a field shows it: thousands grouped, as many decimals as it
/// has, up to eight. `parse_number` reads it back.
pub fn plain(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let fixed = format!("{:.8}", value.abs());
    let (whole, decimals) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let decimals = decimals.trim_end_matches('0');
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let nothing = whole.chars().all(|c| c == '0') && decimals.is_empty();
    let sign = if value < 0.0 && !nothing { "-" } else { "" };
    if decimals.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{decimals}")
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl FormDates {
    /// Reads a date as typed. Year-month-day is always understood, and so is
    /// a month written as a word. Figures with strokes or dots are read in
    /// the order of the chosen format; where that format spells the month,
    /// in the order of the device's region.
    pub fn parse(&self, text: &str) -> Option<i64> {
        let typed = text.trim();
        if let Some(day) = dates::parse_iso(typed) {
            return Some(day);
        }
        let words: Vec<&str> = typed
            .split([' ', ',', '.', '/', '-'])
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() != 3 {
            return None;
        }
        let month = |word: &str| -> Option<i64> {
            if word.chars().count() < 3 {
                return None;
            }
            let lower = word.to_lowercase();
            MONTHS
                .iter()
                .position(|m| lower.starts_with(&m.to_lowercase()))
                .map(|i| i as i64 + 1)
        };
        let number = |word: &str| word.parse::<i64>().ok();
        let (day, month_number) = if let Some(second) = month(words[1]) {
            (number(words[0]), Some(second))
        } else if let Some(first) = month(words[0]) {
            (number(words[1]), Some(first))
        } else {
            if self.style == DateStyle::Iso || typed.contains(' ') {
                return None;
            }
            let month_first = self.style == DateStyle::Us
                || (self.style == DateStyle::Words && self.month_first_region);
            (
                number(words[if month_first { 1 } else { 0 }]),
                number(words[if month_first { 0 } else { 1 }]),
            )
        };
        let mut year = number(words[2])?;
        let (day, month_number) = (day?, month_number?);
        // Two digits: 69 and under is this century.
        if (0..100).contains(&year) {
            year += if year < 70 { 2000 } else { 1900 };
        }
        if !(1000..=9999).contains(&year)
            || !(1..=12).contains(&month_number)
            || !(1..=31).contains(&day)
        {
            return None;
        }
        let serial = dates::serial_from_ymd(year, month_number, day);
        (dates::ymd(serial) == (year, month_number, day)).then_some(serial)
    }

    /// A date as typed, as the spreadsheet holds it.
    pub fn normal(&self, text: &str) -> Option<String> {
        self.parse(text).map(dates::iso)
    }

    /// A year-month-day date in the chosen format.
    pub fn show(&self, text: &str) -> String {
        let Some(serial) = dates::parse_iso(text) else {
            return text.to_string();
        };
        let (year, month, day) = dates::ymd(serial);
        match self.style {
            DateStyle::Iso => text.to_string(),
            DateStyle::Us => format!("{month}/{day}/{year}"),
            DateStyle::DayFirst => format!("{day}/{month}/{year}"),
            DateStyle::Words => format!("{day} {} {year}", MONTHS[(month - 1) as usize]),
        }
    }

    /// How to write a date, with an example, for a message.
    pub fn hint(&self, example: &str) -> String {
        let order = match self.style {
            DateStyle::Iso => "year-month-day",
            DateStyle::Us => "month/day/year",
            DateStyle::DayFirst => "day/month/year",
            DateStyle::Words => "day, month and year",
        };
        format!("{order}, like {}", self.show(example))
    }
}

/// Rounds as the apps always did: a half goes up.
fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn cents(value: f64) -> f64 {
    round(value * 100.0) / 100.0
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn some(text: &str) -> Option<String> {
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

// MARK: What the form is

impl HoldingForm {
    fn manual(&self, presets: &[FormPreset]) -> bool {
        self.kind == FormKind::Manual && presets.contains(&self.preset)
    }
    /// Physical gold: the holding on the gold price's symbol.
    pub fn is_gold(&self) -> bool {
        self.kind == FormKind::Market && same(self.symbol.trim(), GOLD_SYMBOL)
    }
    /// What a sale of this holding asks for. Anything held in units can be
    /// sold in part, lot by lot; a property, an account and the like go whole.
    pub fn sale_ask(&self) -> SaleAsk {
        if self.kind != FormKind::Manual {
            return if self.is_gold() {
                SaleAsk::Whole
            } else {
                SaleAsk::Units
            };
        }
        match self.preset {
            // Units of something with a price of its own; one of it is the
            // thing itself, and goes whole.
            FormPreset::Plain
                if self
                    .lots
                    .iter()
                    .any(|lot| parse_number(&lot.quantity).is_some_and(|held| held != 1.0)) =>
            {
                SaleAsk::Units
            }
            FormPreset::Fund => SaleAsk::Shares,
            FormPreset::Bond => SaleAsk::Face,
            _ => SaleAsk::Whole,
        }
    }
    pub fn is_bond(&self) -> bool {
        self.manual(&[FormPreset::Bond])
    }
    pub fn is_deposit(&self) -> bool {
        self.manual(&[FormPreset::Deposit])
    }
    pub fn is_debt(&self) -> bool {
        self.manual(&[FormPreset::Debt, FormPreset::Mortgage])
    }
    pub fn is_mortgage(&self) -> bool {
        self.manual(&[FormPreset::Mortgage])
    }
    pub fn is_property(&self) -> bool {
        self.manual(&[FormPreset::Property, FormPreset::Personal])
    }
    pub fn is_bank(&self) -> bool {
        self.manual(&[FormPreset::Bank])
    }
    /// Notes and coins. Entered as a bank account is, with no rate.
    pub fn is_cash(&self) -> bool {
        self.manual(&[FormPreset::Cash])
    }
    pub fn is_fund(&self) -> bool {
        self.manual(&[FormPreset::Fund])
    }
    pub fn is_private(&self) -> bool {
        self.manual(&[FormPreset::PrivateFund])
    }
    pub fn is_off_plan(&self) -> bool {
        self.manual(&[FormPreset::OffPlan])
    }
    /// A property that is a home lived in: left out of target plans, and it
    /// pays nothing.
    pub fn lived_in(&self) -> bool {
        self.preset == FormPreset::Property && self.not_investable && self.pays_nothing
    }

    /// Whether the lots that came from the spreadsheet were all bought on one day.
    fn bought_at_once(&self, existing: Option<&HoldingView>) -> bool {
        let mut days: Vec<String> = self
            .lots
            .iter()
            .filter_map(|lot| original(existing, &lot.original))
            .map(|lot| lot.purchase_date.clone().unwrap_or_default())
            .collect();
        days.sort();
        days.dedup();
        days.len() <= 1
    }
    /// A deposit is kept as a bond with one purchase.
    pub fn simple_deposit(&self) -> bool {
        self.is_deposit() && self.lots.len() == 1
    }
    /// A debt taken out in one go, with one entry per owner whose quantity is
    /// that owner's share of it.
    pub fn simple_debt(&self, existing: Option<&HoldingView>) -> bool {
        self.is_debt() && !self.lots.is_empty() && self.bought_at_once(existing)
    }
    /// A property bought in one go. Purchases on different dates are lots.
    pub fn simple_property(&self, existing: Option<&HoldingView>) -> bool {
        self.is_property() && !self.lots.is_empty() && self.bought_at_once(existing)
    }
    /// A bank account entered the usual way: one entry, a balance, no quantity.
    pub fn simple_bank(&self) -> bool {
        (self.is_bank() || self.is_cash())
            && self.lots.len() == 1
            && (self.lots[0].quantity.trim().is_empty()
                || parse_number(&self.lots[0].quantity) == Some(1.0))
    }
    pub fn simple_entry(&self, existing: Option<&HoldingView>) -> bool {
        self.simple_debt(existing)
            || self.simple_property(existing)
            || self.simple_bank()
            || self.simple_deposit()
    }

    /// Holdings that can pay a dividend or a yield: anything priced by a
    /// symbol or a formula, and a plain value. The presets say what they pay
    /// in their own fields, gold pays nothing, and a debt is not income.
    pub fn pays_income(&self) -> bool {
        !self.debt
            && !self.is_gold()
            && (self.kind != FormKind::Manual
                || self.preset == FormPreset::Plain
                || self.preset == FormPreset::PrivateFund)
    }

    /// What the holding is kept under: its symbol, or its name.
    pub fn key(&self) -> String {
        if self.kind == FormKind::Market {
            self.symbol.trim()
        } else {
            self.name.trim()
        }
        .to_string()
    }

    /// Whether this kind of holding has anything under "More options":
    /// every kind has its notes there.
    pub fn has_more(&self) -> bool {
        true
    }
    /// The debt preset says so already, and a property is never one.
    fn asks_debt(&self) -> bool {
        !self.is_debt()
            && !self.is_property()
            && !self.is_bank()
            && !self.is_cash()
            && !self.is_deposit()
            && !self.is_fund()
    }
    /// What is set under "More options", said beside it while it is folded,
    /// so that nothing set is out of sight.
    pub fn more_set(&self) -> String {
        let owed = self.debt || self.is_debt();
        let mut said = Vec::new();
        if self.debt && self.asks_debt() {
            said.push("counts as a debt");
        }
        if self.not_investable && !owed {
            said.push("left out of target plans");
        }
        if !self.counts_as.trim().is_empty() {
            said.push("counts as several types");
        }
        if !self.tax_kind.is_empty() {
            said.push("taxed its own way");
        }
        if !self.notes.trim().is_empty() {
            said.push("has notes");
        }
        said.join(", ")
    }

    /// What a payment typed for this holding is, unless the sheet says.
    pub fn payment_kind(&self) -> &'static str {
        if self.is_private() {
            "distribution"
        } else if self.is_bond() || self.is_deposit() || self.is_bank() || self.is_fund() {
            "interest"
        } else if self.is_property() {
            "rent"
        } else {
            "dividend"
        }
    }

    /// The payments of a property under construction, added up.
    pub fn schedule_total(&self) -> f64 {
        self.lots
            .iter()
            .filter_map(|lot| parse_number(&lot.cost))
            .sum()
    }
    pub fn schedule_too_much(&self) -> bool {
        parse_number(&self.contract)
            .filter(|p| *p > 0.0)
            .is_some_and(|price| self.schedule_total() > price * 1.000_001)
    }
}

fn original<'a>(existing: Option<&'a HoldingView>, id: &str) -> Option<&'a LotView> {
    if id.is_empty() {
        return None;
    }
    let holding = existing?;
    holding
        .lots
        .iter()
        .chain(holding.scheduled.iter())
        .find(|lot| lot.id == id)
}

// MARK: Choosing what it is

/// The form after another kind of own value is chosen: what the old kind had
/// set by itself is taken back, and the new kind sets its own where nothing
/// is typed.
pub fn choose(form: &HoldingForm, next: FormPreset) -> HoldingForm {
    use FormPreset::*;
    let mut form = form.clone();
    let before = form.preset;
    form.preset = next;
    let owed = |p: FormPreset| p == Debt || p == Mortgage;
    if owed(before) && !owed(next) {
        form.debt = false;
        if form.asset_type == "Debt" {
            form.asset_type.clear();
        }
    }
    if before == Mortgage && next != Mortgage {
        form.secured_by.clear();
        if form.subtype == "Mortgage" {
            form.subtype.clear();
        }
    }
    if before == Property && next != Property && next != OffPlan && form.asset_type == "Real estate"
    {
        form.asset_type.clear();
    }
    if before == Property && next != Property && form.subtype == "Primary home" {
        form.subtype.clear();
        form.not_investable = false;
        form.pays_nothing = false;
    }
    if before == Personal && next != Personal {
        if form.asset_type == "Personal" {
            form.asset_type.clear();
        }
        form.not_investable = false;
        form.pays_nothing = false;
    }
    if before == OffPlan && next != OffPlan {
        if form.asset_type == "Real estate" && next != Property {
            form.asset_type.clear();
        }
        if form.subtype == "Under construction" {
            form.subtype.clear();
        }
    }
    if before == Bank && next != Bank {
        if form.asset_type == "Cash" {
            form.asset_type.clear();
        }
        if BANK_KINDS.contains(&form.subtype.as_str()) {
            form.subtype.clear();
        }
    }
    if before == Cash && next != Cash {
        if form.asset_type == "Cash" {
            form.asset_type.clear();
        }
        if form.subtype == PHYSICAL_CASH {
            form.subtype.clear();
        }
    }
    if before == Fund && next != Fund {
        if form.asset_type == "Cash" {
            form.asset_type.clear();
        }
        if form.subtype == "Money market" {
            form.subtype.clear();
        }
    }
    if before == Deposit && next != Deposit {
        if form.asset_type == "Cash" {
            form.asset_type.clear();
        }
        if form.subtype == "CDs" {
            form.subtype.clear();
        }
    }
    let mut start = |asset_type: &str, subtype: &str| {
        if form.asset_type.is_empty() {
            form.asset_type = asset_type.to_string();
        }
        if !subtype.is_empty() && form.subtype.is_empty() {
            form.subtype = subtype.to_string();
        }
    };
    match next {
        Deposit => start("Cash", "CDs"),
        Fund => start("Cash", "Money market"),
        Bank => start("Cash", ""),
        Cash => start("Cash", PHYSICAL_CASH),
        Debt => start("Debt", ""),
        Mortgage => start("Debt", "Mortgage"),
        Property => start("Real estate", ""),
        Personal => start("Personal", ""),
        PrivateFund => start("Private equity", "Funds"),
        OffPlan => start("Real estate", "Under construction"),
        Plain | Bond => {}
    }
    if owed(next) {
        form.debt = true;
    }
    if next == Personal {
        form.not_investable = true;
        form.pays_nothing = true;
    }
    // Notes and coins earn nothing: a rate typed for an account does not come along.
    if next == Cash {
        form.rate.clear();
    }
    if form.lots.is_empty() {
        form.lots.push(new_lot());
    }
    form
}

/// A property said to be the home lived in, or an investment again.
pub fn set_lived_in(form: &HoldingForm, home: bool) -> HoldingForm {
    let mut form = form.clone();
    if form.subtype == VACATION_HOME {
        form.subtype.clear();
    }
    form.not_investable = home;
    form.pays_nothing = home;
    if home {
        form.income.clear();
        if form.subtype.is_empty() {
            form.subtype = "Primary home".to_string();
        }
    } else if form.subtype == "Primary home" {
        form.subtype.clear();
    }
    form
}

/// The subtype of a property kept for holidays.
pub const VACATION_HOME: &str = "Vacation home";

/// A property said to be a vacation home: counted like an investment (it stays in target plans and may pay
/// rent), under its own subtype.
pub fn set_vacation(form: &HoldingForm) -> HoldingForm {
    let mut form = set_lived_in(form, false);
    form.subtype = VACATION_HOME.to_string();
    form
}

// MARK: Reading a holding into the form

fn lot_draft(lot: &LotView, dates: &FormDates) -> FormLot {
    let cost = lot.cost_basis.map(plain).unwrap_or_default();
    FormLot {
        original: lot.id.clone(),
        quantity: lot.quantity.map(plain).unwrap_or_default(),
        date: lot
            .purchase_date
            .as_deref()
            .map(|d| dates.show(d))
            .unwrap_or_default(),
        cost: cost.clone(),
        account: lot.account.clone(),
        owner: if lot.account.is_empty() {
            lot.owner.clone()
        } else {
            String::new()
        },
        share: String::new(),
        note: lot.note.clone(),
        count: lot
            .pieces
            .as_ref()
            .map(|p| plain(p.count))
            .unwrap_or_default(),
        weight: lot
            .pieces
            .as_ref()
            .map(|p| plain(p.weight))
            .unwrap_or_default(),
        unit: lot
            .pieces
            .as_ref()
            .map(|p| {
                let lower = p.unit.to_lowercase();
                GOLD_UNITS
                    .iter()
                    .find(|(unit, _)| *unit == lower)
                    .map(|(unit, _)| unit.to_string())
                    .unwrap_or(p.unit.clone())
            })
            .unwrap_or_else(|| "g".to_string()),
        karat: lot
            .pieces
            .as_ref()
            .map(|p| plain(p.karat))
            .unwrap_or_default(),
        planned: lot.planned,
        planned_as: format!("{}|{}", lot.purchase_date.clone().unwrap_or_default(), cost),
    }
}

/// The form filled in from a holding. `holdings` are the portfolio's, for
/// the name of the property a mortgage is secured by.
pub fn fill(holding: &HoldingView, holdings: &[HoldingView], dates: &FormDates) -> HoldingForm {
    use FormPreset::*;
    let mut form = blank(&holding.currency);
    let source = holding.price_source.as_deref().unwrap_or("");
    form.kind = match source {
        "ticker" => FormKind::Market,
        "formula" => FormKind::Formula,
        _ => FormKind::Manual,
    };
    form.symbol = holding.key.clone();
    form.name = holding.key.clone();
    form.value = holding.price.map(plain).unwrap_or_default();
    let costs: Vec<f64> = holding
        .lots
        .iter()
        .filter_map(|lot| lot.cost_basis)
        .collect();
    let paid_in_all = if !costs.is_empty() && costs.len() == holding.lots.len() {
        plain(costs.iter().sum())
    } else {
        String::new()
    };
    let first = holding.lots.first();
    let bought = first
        .and_then(|lot| lot.purchase_date.as_deref())
        .map(|d| dates.show(d))
        .unwrap_or_default();
    let is = |what: &str, text: &str| same(what, text);
    let manual = source == "manual";
    if let Some(bond) = &holding.bond {
        form.preset = Bond;
        form.maturity = bond
            .maturity_date
            .as_deref()
            .map(|d| dates.show(d))
            .unwrap_or_default();
        form.coupon = bond.coupon_pct.map(plain).unwrap_or_default();
        form.frequency = bond.coupon_frequency.map(plain).unwrap_or_default();
        form.identifier = bond.identifier.clone();
        // A bond's price is per 1 of face inside the app and per 100 on
        // screen. An estimated price is an empty field.
        form.value = if source == "estimated" {
            String::new()
        } else {
            holding
                .price
                .map(|p| plain(round(p * 100.0 * 1e6) / 1e6))
                .unwrap_or_default()
        };
        // A deposit: one purchase, a yearly rate and no coupon.
        if let (true, None, 1, Some(yearly), Some(lot)) = (
            source == "estimated",
            bond.coupon_pct,
            holding.lots.len(),
            holding.yield_pct,
            first,
        ) {
            if let (Some(cost), Some(day)) = (lot.cost_basis, lot.purchase_date.as_deref()) {
                form.preset = Deposit;
                form.rate = plain(yearly);
                form.principal = plain(cost);
                form.opened = dates.show(day);
            }
        }
    } else if manual && !holding.debt && holding.off_plan.is_some() {
        form.preset = OffPlan;
    } else if let (true, false, Some(commitment)) = (manual, holding.debt, holding.commitment) {
        form.preset = PrivateFund;
        form.commitment = plain(commitment);
    } else if holding.debt && manual {
        form.preset = if holding.secured_by.is_some() || is(&holding.subtype, "Mortgage") {
            Mortgage
        } else {
            Debt
        };
        form.rate = holding.yield_pct.map(plain).unwrap_or_default();
        form.secured_by = holdings
            .iter()
            .find(|h| Some(&h.id) == holding.secured_by.as_ref())
            .map(|h| h.key.clone())
            .unwrap_or_default();
        form.property_date = bought.clone();
        form.property_paid = paid_in_all.clone();
    } else if manual
        && !holding.debt
        && holding.price == Some(1.0)
        && is(&holding.subtype, "Money market")
    {
        form.preset = Fund;
        form.rate = holding.yield_pct.map(plain).unwrap_or_default();
    } else if manual
        && !holding.debt
        && is(&holding.asset_type, "Cash")
        && is(&holding.subtype, PHYSICAL_CASH)
        && holding.lots.len() == 1
        && first.and_then(|lot| lot.quantity) == Some(1.0)
    {
        form.preset = Cash;
    } else if manual
        && !holding.debt
        && is(&holding.asset_type, "Cash")
        && holding.lots.len() == 1
        && first.and_then(|lot| lot.quantity) == Some(1.0)
    {
        form.preset = Bank;
        form.rate = holding.yield_pct.map(plain).unwrap_or_default();
    } else if manual && is(&holding.asset_type, "Real estate") {
        form.preset = Property;
        form.pays_nothing = holding.income_monthly == Some(0.0);
        form.income = if form.pays_nothing {
            String::new()
        } else {
            holding.income_monthly.map(plain).unwrap_or_default()
        };
        form.property_date = bought.clone();
        form.property_paid = paid_in_all.clone();
    } else if manual && !holding.debt && is(&holding.asset_type, "Personal") {
        form.preset = Personal;
        form.pays_nothing = true;
        form.property_date = bought.clone();
        form.property_paid = paid_in_all.clone();
    }
    form.currency = holding.currency.clone();
    form.asset_type = holding.asset_type.clone();
    form.subtype = holding.subtype.clone();
    form.theme = holding.theme.clone();
    form.notes = holding.notes.clone();
    form.debt = holding.debt;
    form.tax_kind = holding.tax_kind.clone();
    form.not_investable = holding.not_investable;
    form.counts_as = holding
        .counts_as
        .iter()
        .map(|part| format!("{} {}%", part.label, plain(part.pct)))
        .collect::<Vec<_>>()
        .join("; ");
    form.payments = holding
        .distributions
        .iter()
        .map(|paid| FormPayment {
            date: dates.show(&paid.date),
            amount: plain(paid.amount),
            note: paid.note.clone(),
            kind: paid.kind.clone(),
        })
        .collect();
    if form.preset == Plain || form.preset == PrivateFund {
        form.pays_nothing = holding.yield_pct == Some(0.0) && holding.dividend.is_none();
        form.pay_yield = if form.pays_nothing {
            String::new()
        } else {
            holding.yield_pct.map(plain).unwrap_or_default()
        };
        form.pay_dividend = holding.dividend.map(plain).unwrap_or_default();
        form.pay_months = holding.pay_months.clone();
        form.pay_months.sort_unstable();
        form.pay_months.dedup();
    }
    // With them, for a private fund, the calls entered ahead of their date.
    form.lots = holding
        .lots
        .iter()
        .chain(holding.scheduled.iter())
        .map(|lot| lot_draft(lot, dates))
        .collect();
    if let (Some(plan), OffPlan) = (&holding.off_plan, form.preset) {
        fill_schedule(&mut form, holding, plan, dates);
    }
    if matches!(form.preset, Property | Personal | Debt | Mortgage) {
        // Each entry is an owner; its quantity is the share owned.
        let alone = holding.lots.len() == 1 && first.and_then(|lot| lot.quantity) == Some(1.0);
        if !alone {
            for (index, lot) in holding.lots.iter().enumerate() {
                if let Some(entry) = form.lots.get_mut(index) {
                    entry.share = lot
                        .quantity
                        .map(|q| plain(round(q * 100.0 * 1e6) / 1e6))
                        .unwrap_or_default();
                }
            }
        }
    }
    form
}

/// Reads the rows of a property under construction back into a schedule and
/// its owners.
fn fill_schedule(
    form: &mut HoldingForm,
    holding: &HoldingView,
    plan: &OffPlanView,
    dates: &FormDates,
) {
    let everything: Vec<&LotView> = holding
        .lots
        .iter()
        .chain(holding.scheduled.iter())
        .collect();
    let rows: Vec<&LotView> = everything
        .iter()
        .copied()
        .filter(|lot| !lot.fee && lot.quantity.unwrap_or(0.0) > 0.0)
        .collect();
    let whole: f64 = rows.iter().map(|lot| lot.quantity.unwrap_or(0.0)).sum();
    // Owners, in the order they first appear, each with their part of the whole.
    let mut owners: Vec<((String, String), f64)> = Vec::new();
    for row in &rows {
        let who = (
            row.account.clone(),
            if row.account.is_empty() {
                row.owner.clone()
            } else {
                String::new()
            },
        );
        match owners.iter_mut().find(|(known, _)| *known == who) {
            Some((_, part)) => *part += row.quantity.unwrap_or(0.0),
            None => owners.push((who, row.quantity.unwrap_or(0.0))),
        }
    }
    let alone = owners.len() == 1;
    form.plan_owners = owners
        .into_iter()
        .map(|((account, owner), part)| FormLot {
            account,
            owner,
            share: if alone {
                String::new()
            } else {
                plain(round(part / whole.max(1e-12) * 100.0 * 1e4) / 1e4)
            },
            ..new_lot()
        })
        .collect();
    if form.plan_owners.is_empty() {
        form.plan_owners.push(new_lot());
    }
    form.lots = schedule_drafts(&rows, plan.contract_price, dates);
    if form.lots.is_empty() {
        form.lots.push(new_lot());
    }
    let fees: Vec<&LotView> = everything.iter().copied().filter(|lot| lot.fee).collect();
    form.fees = schedule_drafts(&fees, plan.contract_price, dates);
    form.contract = plain(plan.contract_price);
    form.value = plan.full_value.map(plain).unwrap_or_default();
}

/// Rows gathered by day and what they are for: a payment split between
/// owners is one payment.
fn schedule_drafts(rows: &[&LotView], price: f64, dates: &FormDates) -> Vec<FormLot> {
    let mut sorted: Vec<&LotView> = rows.to_vec();
    sorted.sort_by(|a, b| {
        a.purchase_date
            .clone()
            .unwrap_or_default()
            .cmp(&b.purchase_date.clone().unwrap_or_default())
    });
    let mut payments: Vec<FormLot> = Vec::new();
    let mut sums: Vec<f64> = Vec::new();
    for row in sorted {
        let day = row
            .purchase_date
            .as_deref()
            .map(|d| dates.show(d))
            .unwrap_or_default();
        let amount = row
            .cost_basis
            .unwrap_or(row.quantity.unwrap_or(0.0) * price);
        match payments
            .iter()
            .position(|p| p.date == day && p.note == row.note)
        {
            Some(index) => {
                sums[index] += amount;
                payments[index].planned = payments[index].planned || row.planned;
            }
            None => {
                payments.push(FormLot {
                    date: day,
                    note: row.note.clone(),
                    planned: row.planned,
                    ..new_lot()
                });
                sums.push(amount);
            }
        }
    }
    for (payment, sum) in payments.iter_mut().zip(sums) {
        let amount = cents(sum);
        payment.cost = plain(amount);
        payment.planned_as = format!(
            "{}|{}",
            dates.normal(&payment.date).unwrap_or_default(),
            plain(amount)
        );
    }
    payments
}

// MARK: What is typed, as figures

/// A lot with the figures it is saved with, where the holding's kind puts
/// its own in place of the typed ones.
struct Saved<'a> {
    lot: &'a FormLot,
    quantity: String,
    date: String,
    cost: String,
    gold: bool,
    plans_ahead: bool,
}

impl<'a> Saved<'a> {
    fn of(lot: &'a FormLot) -> Self {
        Saved {
            lot,
            quantity: lot.quantity.clone(),
            date: lot.date.clone(),
            cost: lot.cost.clone(),
            gold: false,
            plans_ahead: false,
        }
    }
}

impl FormLot {
    fn own_owner(&self) -> String {
        if self.account.is_empty() {
            self.owner.trim().to_string()
        } else {
            String::new()
        }
    }

    /// Entered by weight: a gold lot, unless it came from the sheet as a
    /// plain quantity.
    pub fn weighed(&self, gold: bool, existing: Option<&HoldingView>) -> bool {
        gold && (self.original.is_empty()
            || original(existing, &self.original).is_none_or(|lot| lot.pieces.is_some()))
    }

    /// The pieces as typed.
    fn typed_pieces(&self) -> Checked<Pieces> {
        let number = if self.count.trim().is_empty() {
            Some(1.0)
        } else {
            parse_number(&self.count)
        };
        let Some(count) = number.filter(|n| *n > 0.0) else {
            return refuse(format!("“{}” is not a number of pieces.", self.count));
        };
        let Some(weight) = parse_number(&self.weight).filter(|n| *n > 0.0) else {
            return refuse("Enter what one piece weighs.");
        };
        let Some(karat) = parse_number(&self.karat.to_lowercase().replace('k', ""))
            .filter(|n| *n > 0.0 && *n <= 24.0)
        else {
            return refuse("Enter the karat, a number up to 24.");
        };
        Ok(Pieces {
            count,
            weight,
            unit: self.unit.clone(),
            karat,
        })
    }

    /// The pure gold in troy ounces, when enough is typed to tell.
    pub fn fine_ounces(&self) -> Option<f64> {
        let pieces = self.typed_pieces().ok()?;
        let grams = GOLD_UNITS.iter().find(|(unit, _)| *unit == pieces.unit)?.1;
        Some(pieces.count * pieces.weight * grams * pieces.karat / 24.0 / OUNCE_GRAMS)
    }

    /// Whether the row, as typed, is still a plan: dated ahead, or in the
    /// past, never confirmed and left as it was.
    fn stays_planned(
        &self,
        plans_ahead: bool,
        day: Option<&str>,
        amount: Option<f64>,
        dates: &FormDates,
    ) -> bool {
        let (true, Some(day)) = (plans_ahead, day) else {
            return false;
        };
        if day > dates.today.as_str() {
            return true;
        }
        self.planned
            && self.planned_as == format!("{day}|{}", amount.map(plain).unwrap_or_default())
    }
}

impl Saved<'_> {
    /// The lot as a new row.
    fn as_new(&self, existing: Option<&HoldingView>, dates: &FormDates) -> Checked<NewLot> {
        let lot = self.lot;
        let pieces = if lot.weighed(self.gold, existing) {
            Some(lot.typed_pieces()?)
        } else {
            None
        };
        // By weight, the quantity is the pure gold in troy ounces.
        let amount = if pieces.is_none() {
            parse_number(&self.quantity)
        } else {
            lot.fine_ounces()
        };
        let Some(quantity) = amount else {
            return refuse("Each lot needs a quantity.");
        };
        if !self.cost.trim().is_empty() && parse_number(&self.cost).is_none() {
            return refuse(format!("“{}” is not a number.", self.cost));
        }
        let day = self.date.trim();
        if !day.is_empty() && dates.parse(day).is_none() {
            return refuse(format!(
                "Write the purchase date as {}.",
                dates.hint("2024-03-15")
            ));
        }
        let dated = if day.is_empty() {
            None
        } else {
            dates.normal(day)
        };
        let cost = parse_number(&self.cost);
        Ok(NewLot {
            quantity,
            purchase_date: dated.clone(),
            cost_basis: cost,
            account: some(&lot.account),
            owner: some(&lot.own_owner()),
            pieces,
            note: some(lot.note.trim()),
            planned: lot.stays_planned(self.plans_ahead, dated.as_deref(), cost, dates),
            fee: false,
        })
    }
}

/// What changed against the lot in the sheet, if anything.
fn lot_changes(lot: &FormLot, new: &NewLot, original: &LotView) -> Option<LotPatch> {
    let mut patch = LotPatch::default();
    let mut changed = false;
    if new.pieces != original.pieces {
        patch.pieces = Some(new.pieces.clone());
        changed = true;
    } else if new.pieces.is_none() && Some(new.quantity) != original.quantity {
        patch.quantity = Some(new.quantity);
        changed = true;
    }
    let note = new.note.clone().unwrap_or_default();
    if note != original.note {
        patch.note = Some(note);
        changed = true;
    }
    if new.planned != original.planned {
        patch.planned = Some(new.planned);
        changed = true;
    }
    if new.purchase_date != original.purchase_date {
        patch.purchase_date = Some(new.purchase_date.clone());
        changed = true;
    }
    if new.cost_basis != original.cost_basis {
        patch.cost_basis = Some(new.cost_basis);
        changed = true;
    }
    if lot.account != original.account {
        patch.account = Some(lot.account.clone());
        changed = true;
    }
    let before = if original.account.is_empty() {
        original.owner.as_str()
    } else {
        ""
    };
    if lot.own_owner() != before || (lot.account.is_empty() && !original.account.is_empty()) {
        patch.owner = Some(lot.own_owner());
        changed = true;
    }
    changed.then_some(patch)
}

fn optional(text: &str, what: &str) -> Checked<Option<f64>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    match parse_number(text) {
        Some(number) => Ok(Some(number)),
        None => refuse(format!("“{text}” is not a number for {what}.")),
    }
}

fn pay_number(text: &str, what: &str) -> Checked<Option<f64>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    match parse_number(text).filter(|n| *n >= 0.0) {
        Some(number) => Ok(Some(number)),
        None => refuse(format!("“{text}” is not a number for the {what}.")),
    }
}

impl HoldingForm {
    fn interest(&self) -> Checked<Option<f64>> {
        optional(&self.rate, "the interest rate")
    }

    /// The monthly income as typed. A property that pays nothing is kept as
    /// an income of zero.
    fn monthly_income(&self) -> Checked<Option<f64>> {
        if self.pays_nothing {
            Ok(Some(0.0))
        } else {
            optional(&self.income, "the monthly income")
        }
    }

    /// What the Income section says: a holding that pays nothing has a yield
    /// of zero and nothing else.
    fn paid(&self) -> Checked<(Option<f64>, Option<f64>, Vec<u32>)> {
        if self.pays_nothing {
            return Ok((Some(0.0), None, Vec::new()));
        }
        let mut months = self.pay_months.clone();
        months.sort_unstable();
        months.dedup();
        Ok((
            pay_number(&self.pay_yield, "yield")?,
            pay_number(&self.pay_dividend, "dividend")?,
            months,
        ))
    }

    fn committed(&self) -> Checked<f64> {
        match parse_number(&self.commitment).filter(|n| *n > 0.0) {
            Some(number) => Ok(number),
            None => refuse("Enter what you committed to the fund in all, as a number."),
        }
    }

    fn contract_price(&self) -> Checked<f64> {
        match parse_number(&self.contract).filter(|n| *n > 0.0) {
            Some(number) => Ok(number),
            None => refuse("Enter the contract price of the whole property, as a number."),
        }
    }

    /// What the holding counts as in target plans, as typed. Empty for a
    /// debt or gold.
    fn counted_parts(&self) -> Checked<Vec<CountsAs>> {
        let typed = self.counts_as.trim();
        if typed.is_empty() || self.debt || self.is_debt() || self.is_gold() {
            return Ok(Vec::new());
        }
        let parts = parse_counts(typed);
        // Every piece typed must have been understood.
        let pieces = typed
            .split([';', ',', '\n'])
            .filter(|piece| !piece.trim().is_empty())
            .count();
        if parts.is_empty() || parts.len() != pieces {
            return refuse(
                "Write what it counts as like this: US stocks 55%; Developed markets stocks 30%.",
            );
        }
        if parts.iter().map(|part| part.pct).sum::<f64>() > 100.0001 {
            return refuse("The parts it counts as add up to more than 100%.");
        }
        Ok(parts)
    }

    /// What a deposit pays at maturity, with the amount put in and the day
    /// it was opened.
    fn deposit_terms(&self, dates: &FormDates) -> Checked<(f64, f64, String)> {
        let Some(paid) = parse_number(&self.principal).filter(|n| *n > 0.0) else {
            return refuse("Enter the amount deposited as a number.");
        };
        let Some(yearly) = self.interest()? else {
            return refuse("Enter the interest rate, as a percent a year.");
        };
        let Some(from) = dates.parse(&self.opened) else {
            return refuse(format!(
                "Write the day it was opened as {}.",
                dates.hint("2026-05-20")
            ));
        };
        let Some(to) = dates.parse(&self.maturity) else {
            return refuse(format!(
                "Write the maturity date as {}.",
                dates.hint("2027-05-20")
            ));
        };
        let years = (to - from) as f64 / 365.25;
        if years <= 0.0 {
            return refuse("The maturity date must be after the day it was opened.");
        }
        Ok((
            cents(paid * (1.0 + yearly / 100.0).powf(years)),
            paid,
            self.opened.trim().to_string(),
        ))
    }

    /// The notes as they are kept: trimmed, and no longer than a cell of
    /// them is allowed to be.
    fn notes(&self) -> Checked<String> {
        match crate::edits::clean_notes(&self.notes) {
            Ok(notes) => Ok(notes),
            Err(_) => refuse(format!(
                "Notes can be up to 5,000 characters. These are {}.",
                plain(self.notes.trim().chars().count() as f64)
            )),
        }
    }

    fn bond_terms(&self, dates: &FormDates) -> Checked<BondTerms> {
        let Some(day) = dates.normal(&self.maturity) else {
            return refuse(format!(
                "Write the maturity date as {}.",
                dates.hint("2027-05-20")
            ));
        };
        if self.is_deposit() {
            return Ok(BondTerms {
                maturity_date: day,
                coupon_pct: None,
                coupon_frequency: None,
                identifier: String::new(),
            });
        }
        let coupon = optional(&self.coupon, "the coupon")?;
        // A bill pays no coupon: none a year is how that is written, and
        // nothing is kept for it. A coupon that is paid needs its times.
        let frequency = match optional(&self.frequency, "coupons per year")? {
            Some(0.0) => {
                if coupon.is_some_and(|c| c > 0.0) {
                    return refuse("Enter how many times a year the coupon is paid.");
                }
                None
            }
            other => other,
        };
        Ok(BondTerms {
            maturity_date: day,
            coupon_pct: coupon,
            coupon_frequency: frequency,
            identifier: self.identifier.trim().to_string(),
        })
    }

    /// Each owner's share of a property or a debt as a fraction. A single
    /// owner with nothing typed has all of it.
    fn owned_shares(&self) -> Checked<Vec<f64>> {
        let mut shares = Vec::new();
        for lot in &self.lots {
            let typed = lot.share.replace('%', "");
            let typed = typed.trim();
            if typed.is_empty() {
                if self.lots.len() != 1 {
                    return refuse("Enter each owner's share.");
                }
                shares.push(1.0);
            } else {
                match parse_number(typed).filter(|n| *n > 0.0 && *n <= 100.0) {
                    Some(number) => shares.push(number / 100.0),
                    None => return refuse("A share is a percent between 0 and 100."),
                }
            }
        }
        if shares.iter().sum::<f64>() > 1.000_001 {
            return refuse("The shares add up to more than 100%.");
        }
        Ok(shares)
    }

    /// Lots as they are saved, with what the holding's kind works out for them.
    fn saved_lots(
        &self,
        existing: Option<&HoldingView>,
        dates: &FormDates,
    ) -> Checked<Vec<Saved<'_>>> {
        if self.is_private() {
            // The fund is one thing worth its latest value; each call owns
            // the part of it that it paid for.
            let paid: Vec<f64> = self
                .lots
                .iter()
                .map(|lot| parse_number(&lot.cost).unwrap_or(0.0))
                .collect();
            let total: f64 = paid.iter().sum();
            if total <= 0.0 || paid.iter().any(|p| *p <= 0.0) {
                return refuse(
                    "Enter what was paid for each capital call. A fund with nothing called yet can wait until its first call.",
                );
            }
            return Ok(self
                .lots
                .iter()
                .zip(paid)
                .map(|(lot, paid)| Saved {
                    quantity: plain(paid / total),
                    plans_ahead: true,
                    ..Saved::of(lot)
                })
                .collect());
        }
        // A share of a money market fund costs 1, so what was put in is the
        // number of shares.
        if self.is_fund() {
            return Ok(self
                .lots
                .iter()
                .map(|lot| Saved {
                    cost: parse_number(&lot.quantity).map(plain).unwrap_or_default(),
                    ..Saved::of(lot)
                })
                .collect());
        }
        if self.simple_deposit() {
            let (face, paid, start) = self.deposit_terms(dates)?;
            return Ok(vec![Saved {
                quantity: plain(face),
                date: start,
                cost: plain(paid),
                ..Saved::of(&self.lots[0])
            }]);
        }
        if self.simple_bank() {
            return Ok(vec![Saved {
                quantity: "1".to_string(),
                ..Saved::of(&self.lots[0])
            }]);
        }
        if self.is_gold() {
            return Ok(self
                .lots
                .iter()
                .map(|lot| Saved {
                    gold: true,
                    ..Saved::of(lot)
                })
                .collect());
        }
        if !self.simple_property(existing) && !self.simple_debt(existing) {
            return Ok(self.lots.iter().map(Saved::of).collect());
        }
        let shares = self.owned_shares()?;
        let total: f64 = shares.iter().sum();
        let paid = if self.property_paid.trim().is_empty() {
            None
        } else {
            match parse_number(&self.property_paid) {
                Some(number) => Some(number),
                None => {
                    return refuse(format!(
                        "“{}” is not a number for what you paid.",
                        self.property_paid
                    ))
                }
            }
        };
        Ok(self
            .lots
            .iter()
            .zip(shares)
            .map(|(lot, share)| Saved {
                quantity: plain(share),
                date: self.property_date.trim().to_string(),
                cost: paid
                    .map(|p| plain(cents(p * share / total)))
                    .unwrap_or_default(),
                ..Saved::of(lot)
            })
            .collect())
    }

    /// The price input for the form as it stands, or none when it is unchanged.
    fn price_input(&self, was: Option<&HoldingView>) -> Checked<Option<PriceInput>> {
        let source = was.and_then(|h| h.price_source.as_deref());
        match self.kind {
            FormKind::Market => Ok(if source == Some("ticker") {
                None
            } else {
                Some(PriceInput::Ticker)
            }),
            FormKind::Formula => {
                let text = self.formula.trim();
                if text.is_empty() {
                    if source == Some("formula") {
                        return Ok(None);
                    }
                    return refuse("Enter the formula, starting with =.");
                }
                Ok(Some(PriceInput::Formula(text.to_string())))
            }
            FormKind::Manual => {
                // Turning a holding into a bond or back changes what the
                // price cell means, so it is always written then.
                let was_bond = was.is_some_and(|h| h.bond.is_some());
                let estimated = if was_bond && source == Some("estimated") {
                    None
                } else {
                    Some(PriceInput::Estimated)
                };
                if self.preset == FormPreset::Deposit {
                    return Ok(estimated);
                }
                if self.preset == FormPreset::Bond {
                    if self.value.trim().is_empty() {
                        return Ok(estimated);
                    }
                    let Some(number) = parse_number(&self.value) else {
                        return refuse_value(
                            "Enter the price per 100 as a number, or leave it empty.",
                        );
                    };
                    if let (true, Some("manual"), Some(price)) =
                        (was_bond, source, was.and_then(|h| h.price))
                    {
                        if (price * 100.0 - number).abs() < 1e-6 {
                            return Ok(None);
                        }
                    }
                    return Ok(Some(PriceInput::Manual(number)));
                }
                if self.preset == FormPreset::OffPlan {
                    // What the whole property is worth: its price, unless a
                    // better figure is typed.
                    let number = if self.value.trim().is_empty() {
                        self.contract_price()?
                    } else {
                        match parse_number(&self.value) {
                            Some(number) => number,
                            None => {
                                return refuse_value("Enter what the property is worth now as a number, or leave it empty.")
                            }
                        }
                    };
                    let before = was
                        .and_then(|h| h.off_plan.as_ref())
                        .and_then(|plan| plan.full_value);
                    return Ok(if before == Some(number) {
                        None
                    } else {
                        Some(PriceInput::Manual(number))
                    });
                }
                // A money market fund share is always worth 1.
                let number = if self.preset == FormPreset::Fund {
                    1.0
                } else {
                    match parse_number(&self.value) {
                        Some(number) => number,
                        None => return refuse_value("Enter a number in the box outlined in red."),
                    }
                };
                if !was_bond
                    && source == Some("manual")
                    && was.and_then(|h| h.price) == Some(number)
                {
                    return Ok(None);
                }
                Ok(Some(PriceInput::Manual(number)))
            }
        }
    }

    /// The rows a property under construction is saved as: one for each
    /// payment and owner.
    fn instalments(&self, dates: &FormDates) -> Checked<Vec<NewLot>> {
        let price = self.contract_price()?;
        let mut owners: Vec<(String, String, f64)> = Vec::new();
        for entry in &self.plan_owners {
            let typed = entry.share.replace('%', "");
            let typed = typed.trim();
            let share = if typed.is_empty() {
                if self.plan_owners.len() != 1 {
                    return refuse("Enter each owner's share of the property.");
                }
                100.0
            } else {
                match parse_number(typed).filter(|n| *n > 0.0 && *n <= 100.0) {
                    Some(number) => number,
                    None => return refuse("An owner's share is a percent between 0 and 100."),
                }
            };
            owners.push((entry.account.clone(), entry.own_owner(), share));
        }
        let owned: f64 = owners.iter().map(|(_, _, share)| share).sum();
        if self.plan_owners.len() != 1 && (owned - 100.0).abs() >= 0.01 {
            return refuse(format!(
                "The owners' shares add up to {}%, not 100%. For a part you own with someone outside, enter your part of the price as the contract price.",
                plain(owned)
            ));
        }
        let mut rows = Vec::new();
        // A fee left wholly empty is dropped.
        let extra = self.fees.iter().filter(|fee| {
            !format!("{}{}{}", fee.cost, fee.date, fee.note)
                .trim()
                .is_empty()
        });
        for (index, payment) in self.lots.iter().chain(extra).enumerate() {
            let fee = index >= self.lots.len();
            let what = if fee {
                format!("Fee {}", index - self.lots.len() + 1)
            } else {
                format!("Payment {}", index + 1)
            };
            let Some(amount) = parse_number(&payment.cost).filter(|n| *n > 0.0) else {
                return refuse(format!("{what}: enter its amount as a number."));
            };
            let Some(day) = dates.normal(&payment.date) else {
                return refuse(format!(
                    "{what}: write its date as {}.",
                    dates.hint("2027-06-01")
                ));
            };
            let planned = payment.stays_planned(true, Some(&day), Some(amount), dates);
            for (account, owner, share) in &owners {
                let part = cents(amount * share / owned);
                rows.push(NewLot {
                    // A fee pays off none of the price: it holds no share of it.
                    quantity: if fee {
                        0.0
                    } else {
                        round(part / price * 1e10) / 1e10
                    },
                    purchase_date: Some(day.clone()),
                    cost_basis: Some(part),
                    account: some(account),
                    owner: some(owner),
                    pieces: None,
                    note: some(payment.note.trim()),
                    planned,
                    fee,
                });
            }
        }
        if self.schedule_too_much() {
            return refuse("The payments add up to more than the contract price.");
        }
        Ok(rows)
    }

    /// The payments as typed, oldest first. A row left wholly empty is dropped.
    fn recorded_payments(&self, dates: &FormDates) -> Checked<Vec<Distribution>> {
        let filled: Vec<&FormPayment> = self
            .payments
            .iter()
            .filter(|p| {
                !format!("{}{}{}", p.date, p.amount, p.note)
                    .trim()
                    .is_empty()
            })
            .collect();
        let mut recorded = Vec::new();
        for (index, payment) in filled.iter().enumerate() {
            let label = if filled.len() > 1 {
                format!("Payment {}: ", index + 1)
            } else {
                String::new()
            };
            let Some(date) = dates.normal(&payment.date) else {
                return refuse(format!(
                    "{label}write the date it was paid as {}.",
                    dates.hint("2026-09-15")
                ));
            };
            let Some(amount) = parse_number(&payment.amount).filter(|n| *n != 0.0) else {
                return refuse(format!("{label}enter the amount received as a number."));
            };
            let kind = if payment.kind.is_empty() {
                self.payment_kind().to_string()
            } else {
                payment.kind.clone()
            };
            recorded.push(Distribution {
                date,
                amount,
                kind,
                note: payment.note.trim().to_string(),
            });
        }
        recorded.sort_by(|a, b| a.date.cmp(&b.date));
        Ok(recorded)
    }

    /// Runs a check on one entry and, when there are several, says which one
    /// a problem is in.
    fn numbered<T>(
        &self,
        index: usize,
        count: usize,
        existing: Option<&HoldingView>,
        checked: Checked<T>,
    ) -> Checked<T> {
        checked.map_err(|refusal| {
            if count <= 1 {
                return refusal;
            }
            let what = if self.is_gold() {
                "Item"
            } else if self.simple_entry(existing) {
                "Owner"
            } else {
                "Lot"
            };
            Refusal {
                message: format!("{what} {}: {}", index + 1, refusal.message),
                ..refusal
            }
        })
    }
}

/// Whether the rows in the sheet already say what the form says.
fn same_instalments(rows: &[NewLot], held: &[&LotView]) -> bool {
    let mut wanted: Vec<String> = rows
        .iter()
        .map(|row| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                row.purchase_date.clone().unwrap_or_default(),
                plain(row.cost_basis.unwrap_or(0.0)),
                row.account.clone().unwrap_or_default(),
                row.owner.clone().unwrap_or_default(),
                row.note.clone().unwrap_or_default(),
                row.planned,
                row.fee
            )
        })
        .collect();
    let mut found: Vec<String> = held
        .iter()
        .map(|lot| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                lot.purchase_date.clone().unwrap_or_default(),
                plain(lot.cost_basis.unwrap_or(0.0)),
                lot.account,
                if lot.account.is_empty() {
                    lot.owner.as_str()
                } else {
                    ""
                },
                lot.note,
                lot.planned,
                lot.fee
            )
        })
        .collect();
    wanted.sort();
    found.sort();
    wanted == found
}

// MARK: Saving

/// The payments received as typed, oldest first, as they would be saved: for
/// The total that follows from the amounts typed for the lots, as the total's
/// field shows it: a fund's shares are worth 1 each, and units at a typed
/// price fetch that price each. Nothing where it does not follow.
pub fn sale_total(form: &HoldingForm, typed: &[SaleLot], price: &str) -> Option<String> {
    let sold: f64 = typed
        .iter()
        .filter_map(|entry| parse_number(&entry.sold))
        .filter(|sold| *sold > 0.0)
        .sum();
    if sold <= 0.0 {
        return None;
    }
    let total = match form.sale_ask() {
        SaleAsk::Shares => sold,
        SaleAsk::Units => parse_number(price).filter(|price| *price >= 0.0)? * sold,
        _ => return None,
    };
    Some(plain((total * 100.0).round() / 100.0))
}

/// A money market fund's total, shared out between its lots as their fields
/// show it: the oldest first, a lot with no date before those with one,
/// each in full until the total is used up. A share is worth 1, so the total
/// is how many went, and which lots they came from changes no gain. The
/// fields stay there to change. Nothing for any other holding, where the
/// lots sold decide the gain and are asked.
pub fn sale_spread(form: &HoldingForm, holding: &HoldingView, total: &str) -> Option<Vec<SaleLot>> {
    if form.sale_ask() != SaleAsk::Shares {
        return None;
    }
    let mut left = parse_number(total).filter(|total| *total > 0.0)?;
    let mut order: Vec<&LotView> = holding.lots.iter().filter(|lot| !lot.planned).collect();
    order.sort_by_key(|lot| lot.purchase_date.as_deref().and_then(dates::parse_iso));
    let mut sold: std::collections::HashMap<&str, f64> = Default::default();
    for lot in order {
        let take = lot.quantity.unwrap_or(0.0).max(0.0).min(left);
        if take > 0.0 {
            sold.insert(&lot.id, take);
            left -= take;
        }
    }
    Some(
        holding
            .lots
            .iter()
            .map(|lot| SaleLot {
                lot_id: lot.id.clone(),
                sold: sold
                    .get(lot.id.as_str())
                    .map(|sold| plain((sold * 1e6).round() / 1e6))
                    .unwrap_or_default(),
            })
            .collect(),
    )
}

/// The lots a sale takes, with how much of each and what each fetched, from
/// what was typed: an amount for each lot, a price per unit and a total.
/// Nothing is assumed about which lots were sold: where a holding is sold by
/// the lot, a lot left empty is kept.
pub fn sale(
    form: &HoldingForm,
    holding: &HoldingView,
    typed: &[SaleLot],
    price: &str,
    total: &str,
) -> Checked<Vec<crate::closed::Sale>> {
    let ask = form.sale_ask();
    let what = match ask {
        SaleAsk::Shares => "shares",
        SaleAsk::Face => "face",
        _ => "quantity",
    };
    let total = match total.trim() {
        "" => None,
        text => match parse_number(text) {
            Some(number) => Some(number),
            None => return refuse(format!("“{text}” is not a number for the proceeds.")),
        },
    };
    let lots: Vec<&LotView> = holding.lots.iter().filter(|lot| !lot.planned).collect();
    let mut parts: Vec<(&str, f64)> = Vec::new();
    for lot in &lots {
        let whole = lot.quantity.unwrap_or(0.0);
        if ask == SaleAsk::Whole {
            parts.push((&lot.id, whole));
            continue;
        }
        let text = typed
            .iter()
            .find(|entry| entry.lot_id == lot.id)
            .map_or("", |entry| entry.sold.trim());
        if text.is_empty() {
            continue;
        }
        let Some(sold) = parse_number(text).filter(|sold| *sold >= 0.0) else {
            return refuse(format!("“{text}” is not a number for the {what} sold."));
        };
        if sold > whole * 1.000000001 {
            return refuse(format!(
                "A lot holds {}; {} is more than that.",
                plain(whole),
                plain(sold)
            ));
        }
        if sold > 0.0 {
            parts.push((&lot.id, sold));
        }
    }
    // A fund's total says how many shares went. With one lot that is the
    // whole answer; with several, which of them is not ours to guess.
    if ask == SaleAsk::Shares && parts.is_empty() {
        if let Some(total) = total.filter(|total| *total > 0.0) {
            match lots.as_slice() {
                [only] if total <= only.quantity.unwrap_or(0.0) * 1.000000001 => {
                    parts.push((&only.id, total.min(only.quantity.unwrap_or(0.0))));
                }
                [only] => {
                    return refuse(format!(
                        "It holds {}; {} is more than that.",
                        plain(only.quantity.unwrap_or(0.0)),
                        plain(total)
                    ));
                }
                _ => {
                    return refuse(format!(
                        "Enter the shares sold from each lot: together they should come to {}.",
                        plain(total)
                    ));
                }
            }
        }
    }
    let sold: f64 = parts.iter().map(|(_, quantity)| quantity).sum();
    if sold <= 0.0 {
        return refuse(if ask == SaleAsk::Whole {
            "There is nothing here to sell."
        } else {
            "Enter how much was sold."
        });
    }
    // The total wins when both are typed.
    let fetched = match (total, ask) {
        (Some(total), SaleAsk::Shares) => {
            if (total - sold).abs() > 0.005 {
                return refuse(format!(
                    "A share is worth 1, so {} shares fetch {}, not {}. Change the shares sold, or the total.",
                    plain(sold),
                    plain(sold),
                    plain(total)
                ));
            }
            total
        }
        (Some(total), _) => total,
        (None, SaleAsk::Shares) => sold,
        (None, SaleAsk::Units) => match price.trim() {
            "" => return refuse("Enter the price per unit or the total proceeds."),
            text => match parse_number(text) {
                Some(price) => price * sold,
                None => return refuse(format!("“{text}” is not a number for the price.")),
            },
        },
        (None, _) => return refuse("Enter what the sale fetched in total."),
    };
    if fetched < 0.0 {
        return refuse("The proceeds cannot be below zero.");
    }
    Ok(parts
        .into_iter()
        .map(|(lot_id, quantity)| crate::closed::Sale {
            lot_id: lot_id.to_string(),
            quantity,
            proceeds: fetched * quantity / sold,
        })
        .collect())
}

/// a sale, which takes its share of them with it.
pub fn payments(
    form: &HoldingForm,
    dates: &FormDates,
) -> std::result::Result<Vec<Distribution>, Refusal> {
    form.recorded_payments(dates)
}

/// The holding's payments with one more, typed on its page: the whole list
/// to save, oldest first. `account` is the account that was paid, or empty.
/// The payment is what the holding usually pays, as one typed on its form.
pub fn with_payment(
    holding: &HoldingView,
    holdings: &[HoldingView],
    date: &str,
    amount: &str,
    account: &str,
    dates: &FormDates,
) -> std::result::Result<Vec<Distribution>, Refusal> {
    if format!("{date}{amount}").trim().is_empty() {
        return refuse("Enter the date it was paid and the amount received.");
    }
    let mut form = fill(holding, holdings, dates);
    form.payments = vec![FormPayment {
        date: date.to_string(),
        amount: amount.to_string(),
        note: account.to_string(),
        kind: String::new(),
    }];
    // Only the new one is read as typed: what is already recorded is kept
    // as it is, whatever its row holds.
    let mut all = holding.distributions.clone();
    all.extend(form.recorded_payments(dates)?);
    all.sort_by(|a, b| a.date.cmp(&b.date));
    Ok(all)
}

/// What a lot added on the holding's page asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum LotAsk {
    /// Nothing: its form has no lots to add to (an account, a property, a
    /// debt), or asks for more than a row holds (gold, a fund's calls, a
    /// schedule).
    None,
    /// A quantity, the day bought and the total cost.
    Units,
    /// A bond: a face amount, the day bought and the total cost.
    Face,
}

/// Whether a lot can be added on the holding's page, and what it asks for:
/// where its form says "Add a lot".
pub fn lot_ask(holding: &HoldingView, holdings: &[HoldingView], dates: &FormDates) -> LotAsk {
    let form = fill(holding, holdings, dates);
    if form.simple_entry(Some(holding))
        || form.is_gold()
        || form.is_fund()
        || form.is_private()
        || form.is_off_plan()
        || form.is_debt()
        || form.debt
    {
        LotAsk::None
    } else if form.is_bond() {
        LotAsk::Face
    } else {
        LotAsk::Units
    }
}

/// The changes that add one lot, typed on the holding's page, to those it
/// has. It goes where the others are: in `account` (empty for none) with
/// that account's owner, as a lot added on the form after one of them.
pub fn with_lot(
    holding: &HoldingView,
    holdings: &[HoldingView],
    quantity: &str,
    date: &str,
    cost: &str,
    account: &str,
    dates: &FormDates,
) -> std::result::Result<Plan, Refusal> {
    if lot_ask(holding, holdings, dates) == LotAsk::None {
        return refuse("Open Edit to change what this holds.");
    }
    if !parse_number(quantity).is_some_and(|q| q > 0.0) {
        return refuse("Enter how much was bought.");
    }
    let mut form = fill(holding, holdings, dates);
    let like = form
        .lots
        .iter()
        .rev()
        .find(|lot| lot.account.trim().eq_ignore_ascii_case(account.trim()))
        .or(form.lots.last());
    let lot = FormLot {
        quantity: quantity.to_string(),
        date: date.to_string(),
        cost: cost.to_string(),
        account: account.trim().to_string(),
        owner: like.map(|lot| lot.owner.clone()).unwrap_or_default(),
        ..Default::default()
    };
    form.lots.push(lot);
    update(&form, holding, holdings, dates)
}

/// What saving the form does: a new holding, or the changes to `existing`.
/// `holdings` are the portfolio's, for the property a mortgage is secured by.
pub fn save(
    form: &HoldingForm,
    existing: Option<&HoldingView>,
    holdings: &[HoldingView],
    dates: &FormDates,
) -> std::result::Result<Plan, Refusal> {
    match existing {
        Some(holding) => update(form, holding, holdings, dates),
        None => add(form, dates),
    }
}

fn add(form: &HoldingForm, dates: &FormDates) -> Checked<Plan> {
    let Some(price) = form.price_input(None)? else {
        return refuse("Nothing to add.");
    };
    let owed = form.debt || form.is_debt();
    let income = if form.pays_income() {
        Some(form.paid()?)
    } else {
        None
    };
    let holding = NewHolding {
        key: form.key(),
        name: None,
        asset_type: form.asset_type.clone(),
        subtype: form.subtype.clone(),
        theme: form.theme.clone(),
        notes: form.notes()?,
        debt: owed,
        // A ticker takes the currency Google quotes it in.
        currency: if form.kind == FormKind::Market {
            None
        } else {
            Some(form.currency.clone())
        },
        price,
        yield_pct: if form.is_debt() || form.is_bank() || form.is_deposit() || form.is_fund() {
            form.interest()?
        } else {
            income.as_ref().and_then(|paid| paid.0)
        },
        // Nothing is rented out while it is being built: the Income view
        // need not ask.
        income_monthly: if form.is_property() {
            form.monthly_income()?
        } else if form.is_off_plan() {
            Some(0.0)
        } else {
            None
        },
        dividend: income.as_ref().and_then(|paid| paid.1),
        pay_months: income
            .as_ref()
            .map(|paid| paid.2.clone())
            .unwrap_or_default(),
        tax_kind: some(&form.tax_kind),
        not_investable: form.not_investable && !owed,
        commitment: if form.is_private() {
            Some(form.committed()?)
        } else {
            None
        },
        contract_price: if form.is_off_plan() {
            Some(form.contract_price()?)
        } else {
            None
        },
        counts_as: form.counted_parts()?,
        bond: if form.is_bond() || form.is_deposit() {
            Some(form.bond_terms(dates)?)
        } else {
            None
        },
        secured_by: if form.is_mortgage() {
            some(&form.secured_by)
        } else {
            None
        },
    };
    // Read before anything is saved, so a slip here stops the whole save.
    let payments = if owed {
        Vec::new()
    } else {
        form.recorded_payments(dates)?
    };
    let lots = if form.is_off_plan() {
        form.instalments(dates)?
    } else {
        let entries = form.saved_lots(None, dates)?;
        let count = entries.len();
        let mut rows = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            rows.push(form.numbered(index, count, None, entry.as_new(None, dates))?);
        }
        rows
    };
    Ok(Plan::Add {
        holding,
        lots,
        payments,
    })
}

fn update(
    form: &HoldingForm,
    holding: &HoldingView,
    holdings: &[HoldingView],
    dates: &FormDates,
) -> Checked<Plan> {
    let existing = Some(holding);
    let owed = form.debt || form.is_debt();
    let mut patch = HoldingPatch::default();
    let key = form.key();
    if key != holding.key {
        patch.key = Some(key);
    }
    if form.asset_type != holding.asset_type {
        patch.asset_type = Some(form.asset_type.clone());
    }
    if form.subtype != holding.subtype {
        patch.subtype = Some(form.subtype.clone());
    }
    if form.theme != holding.theme {
        patch.theme = Some(form.theme.clone());
    }
    let notes = form.notes()?;
    if notes != holding.notes {
        patch.notes = Some(notes);
    }
    if owed != holding.debt {
        patch.debt = Some(owed);
    }
    if form.tax_kind != holding.tax_kind {
        patch.tax_kind = Some(form.tax_kind.clone());
    }
    if form.not_investable != holding.not_investable {
        patch.not_investable = Some(form.not_investable);
    }
    let pledged = if form.is_private() {
        Some(form.committed()?)
    } else {
        None
    };
    if pledged != holding.commitment {
        patch.commitment = Some(pledged);
    }
    let agreed = if form.is_off_plan() {
        Some(form.contract_price()?)
    } else {
        None
    };
    if agreed != holding.off_plan.as_ref().map(|plan| plan.contract_price) {
        patch.contract_price = Some(agreed);
    }
    let parts = form.counted_parts()?;
    if parts != holding.counts_as {
        patch.counts_as = Some(parts);
    }
    if form.kind != FormKind::Market && form.currency.to_uppercase() != holding.currency {
        patch.currency = Some(form.currency.clone());
    }
    patch.price = form.price_input(existing)?;
    if form.is_bond() || form.is_deposit() {
        let terms = form.bond_terms(dates)?;
        let unchanged = holding.bond.as_ref().is_some_and(|before| {
            before.maturity_date.as_deref() == Some(terms.maturity_date.as_str())
                && before.coupon_pct == terms.coupon_pct
                && before.coupon_frequency == terms.coupon_frequency
                && before.identifier == terms.identifier
        });
        if !unchanged {
            patch.bond = Some(Some(terms));
        }
    } else if holding.bond.is_some() {
        patch.bond = Some(None);
    }
    // Only a mortgage is secured by a property.
    let secured_before = holdings
        .iter()
        .find(|h| Some(&h.id) == holding.secured_by.as_ref())
        .map(|h| h.key.clone())
        .unwrap_or_default();
    let secured_now = if form.is_mortgage() {
        form.secured_by.clone()
    } else {
        String::new()
    };
    if !same(&secured_now, &secured_before) {
        patch.secured_by = Some(secured_now);
    }
    if form.is_property() {
        let typed = form.monthly_income()?;
        if typed != holding.income_monthly {
            patch.income_monthly = Some(typed);
        }
    }
    if form.is_debt() || form.is_bank() || form.is_deposit() || form.is_fund() {
        let typed = form.interest()?;
        if typed != holding.yield_pct {
            patch.yield_pct = Some(typed);
        }
    }
    // An account turned into notes and coins leaves its rate behind.
    if form.is_cash() && holding.yield_pct.is_some() {
        patch.yield_pct = Some(None);
    }
    if form.pays_income() {
        let (typed, each, months) = form.paid()?;
        if typed != holding.yield_pct {
            patch.yield_pct = Some(typed);
        }
        if each != holding.dividend {
            patch.dividend = Some(each);
        }
        if months != holding.pay_months {
            patch.pay_months = Some(months);
        }
    }

    let held: Vec<&LotView> = holding
        .lots
        .iter()
        .chain(holding.scheduled.iter())
        .collect();
    let payments_if_changed = |received: Vec<Distribution>| {
        (!owed && received != holding.distributions).then_some(received)
    };
    if form.is_off_plan() {
        // The schedule is written as a whole: when it differs from the rows
        // in the sheet, they are replaced.
        let rows = form.instalments(dates)?;
        let same = same_instalments(&rows, &held);
        let received = form.recorded_payments(dates)?;
        return Ok(Plan::Update {
            patch,
            edits: Vec::new(),
            added: if same { Vec::new() } else { rows },
            removed: if same {
                Vec::new()
            } else {
                held.iter().map(|lot| lot.id.clone()).collect()
            },
            payments: payments_if_changed(received),
        });
    }
    let entries = form.saved_lots(existing, dates)?;
    let count = entries.len();
    let mut edits = Vec::new();
    let mut added = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let new = form.numbered(index, count, existing, entry.as_new(existing, dates))?;
        match original(existing, &entry.lot.original) {
            None => added.push(new),
            Some(before) => {
                if let Some(changes) = lot_changes(entry.lot, &new, before) {
                    edits.push((before.id.clone(), changes));
                }
            }
        }
    }
    let kept: Vec<&str> = form
        .lots
        .iter()
        .map(|lot| lot.original.as_str())
        .filter(|id| !id.is_empty())
        .collect();
    // Read before anything is saved, so a slip here stops the whole save.
    let received = form.recorded_payments(dates)?;
    Ok(Plan::Update {
        patch,
        edits,
        added,
        removed: held
            .iter()
            .map(|lot| lot.id.clone())
            .filter(|id| !kept.contains(&id.as_str()))
            .collect(),
        payments: payments_if_changed(received),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(style: DateStyle) -> FormDates {
        FormDates {
            style,
            month_first_region: true,
            today: "2026-12-11".to_string(),
        }
    }

    fn us() -> FormDates {
        dates(DateStyle::Us)
    }

    fn sample() -> Vec<HoldingView> {
        crate::sample::sample(crate::dates::parse_iso("2026-12-11").unwrap())
            .unwrap()
            .0
            .holdings
    }

    fn held<'a>(holdings: &'a [HoldingView], name: &str) -> &'a HoldingView {
        holdings
            .iter()
            .find(|h| h.name == name || h.key == name)
            .unwrap_or_else(|| panic!("no {name} in the sample"))
    }

    fn manual(preset: FormPreset, name: &str) -> HoldingForm {
        let mut form = blank("USD");
        form.kind = FormKind::Manual;
        form.name = name.to_string();
        choose(&form, preset)
    }

    fn added(form: &HoldingForm) -> (NewHolding, Vec<NewLot>, Vec<Distribution>) {
        match save(form, None, &[], &us()) {
            Ok(Plan::Add {
                holding,
                lots,
                payments,
            }) => (holding, lots, payments),
            other => panic!("not added: {other:?}"),
        }
    }

    fn refused(form: &HoldingForm) -> Refusal {
        save(form, None, &[], &us()).expect_err("it should have been refused")
    }

    #[test]
    fn numbers_are_read_and_written_as_fields_hold_them() {
        assert_eq!(parse_number(" 30,000.50 "), Some(30_000.5));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("nan"), None);
        assert_eq!(plain(30_000.0), "30,000");
        assert_eq!(plain(1_234_567.891), "1,234,567.891");
        assert_eq!(plain(0.123_456_789), "0.12345679");
        assert_eq!(plain(-1500.25), "-1,500.25");
        assert_eq!(plain(-0.000_000_001), "0");
        assert_eq!(plain(f64::NAN), "");
        for value in [0.0, 1.0, 999.0, 1000.0, 57.39, 0.5, 123_456.789] {
            assert_eq!(parse_number(&plain(value)), Some(value));
        }
    }

    #[test]
    fn dates_are_read_in_the_chosen_order() {
        let day = |text: &str, style| dates(style).normal(text);
        // Year-month-day and a month in words are read whatever is chosen.
        for style in [
            DateStyle::Iso,
            DateStyle::Us,
            DateStyle::DayFirst,
            DateStyle::Words,
        ] {
            assert_eq!(day("2025-02-01", style).as_deref(), Some("2025-02-01"));
            assert_eq!(day("1 Feb 2025", style).as_deref(), Some("2025-02-01"));
            assert_eq!(
                day("February 1, 2025", style).as_deref(),
                Some("2025-02-01")
            );
        }
        assert_eq!(
            day("1/2/2025", DateStyle::Us).as_deref(),
            Some("2025-01-02")
        );
        assert_eq!(
            day("1/2/2025", DateStyle::DayFirst).as_deref(),
            Some("2025-02-01")
        );
        assert_eq!(
            day("1.2.25", DateStyle::DayFirst).as_deref(),
            Some("2025-02-01")
        );
        assert_eq!(day("1/2/85", DateStyle::Us).as_deref(), Some("1985-01-02"));
        assert_eq!(day("1/2/2025", DateStyle::Iso), None);
        // Where the month is spelled, figures alone go by the region.
        assert_eq!(
            day("1/2/2025", DateStyle::Words).as_deref(),
            Some("2025-01-02")
        );
        let abroad = FormDates {
            month_first_region: false,
            ..dates(DateStyle::Words)
        };
        assert_eq!(abroad.normal("1/2/2025").as_deref(), Some("2025-02-01"));
        // No such day.
        assert_eq!(day("2/30/2025", DateStyle::Us), None);
        assert_eq!(day("13/13/2025", DateStyle::DayFirst), None);
        assert_eq!(day("soon", DateStyle::Us), None);
        assert_eq!(dates(DateStyle::Us).show("2019-10-16"), "10/16/2019");
        assert_eq!(dates(DateStyle::DayFirst).show("2019-10-16"), "16/10/2019");
        assert_eq!(dates(DateStyle::Words).show("2019-10-16"), "16 Oct 2019");
        assert_eq!(dates(DateStyle::Iso).show("2019-10-16"), "2019-10-16");
        assert_eq!(
            dates(DateStyle::Us).hint("2024-03-15"),
            "month/day/year, like 3/15/2024"
        );
    }

    #[test]
    fn each_kind_sets_its_own_labels_and_takes_them_back() {
        use FormPreset::*;
        let labels = |preset| {
            let form = manual(preset, "Something");
            (
                form.asset_type,
                form.subtype,
                form.debt,
                form.not_investable,
                form.pays_nothing,
            )
        };
        let s = |a: &str, b: &str, debt, out, nothing| {
            (a.to_string(), b.to_string(), debt, out, nothing)
        };
        assert_eq!(labels(Plain), s("", "", false, false, false));
        assert_eq!(labels(Bank), s("Cash", "", false, false, false));
        assert_eq!(
            labels(Cash),
            s("Cash", "Physical cash", false, false, false)
        );
        assert_eq!(labels(Deposit), s("Cash", "CDs", false, false, false));
        assert_eq!(labels(Fund), s("Cash", "Money market", false, false, false));
        assert_eq!(labels(Bond), s("", "", false, false, false));
        assert_eq!(labels(Property), s("Real estate", "", false, false, false));
        assert_eq!(
            labels(OffPlan),
            s("Real estate", "Under construction", false, false, false)
        );
        assert_eq!(labels(Personal), s("Personal", "", false, true, true));
        assert_eq!(
            labels(PrivateFund),
            s("Private equity", "Funds", false, false, false)
        );
        assert_eq!(labels(Mortgage), s("Debt", "Mortgage", true, false, false));
        assert_eq!(labels(Debt), s("Debt", "", true, false, false));
        // Going back to a plain value takes back what the kind had set.
        for preset in [
            Bank,
            Deposit,
            Fund,
            Bond,
            Property,
            OffPlan,
            Personal,
            PrivateFund,
            Mortgage,
            Debt,
        ] {
            let back = choose(&manual(preset, "Something"), Plain);
            let kept = if preset == PrivateFund {
                s("Private equity", "Funds", false, false, false)
            } else {
                s("", "", false, false, false)
            };
            assert_eq!(
                (
                    back.asset_type,
                    back.subtype,
                    back.debt,
                    back.not_investable,
                    back.pays_nothing
                ),
                kept,
                "{preset:?}"
            );
        }
        // What the user typed is not written over, and not taken back.
        let mut typed = manual(Plain, "Something");
        typed.asset_type = "Collectibles".to_string();
        let typed = choose(&typed, Bank);
        assert_eq!(typed.asset_type, "Collectibles");
        assert_eq!(choose(&typed, Plain).asset_type, "Collectibles");
        // A property under construction that is finished stays real estate.
        assert_eq!(
            choose(&manual(OffPlan, "Flat"), Property).asset_type,
            "Real estate"
        );
    }

    #[test]
    fn a_home_lived_in_pays_nothing_and_is_left_out() {
        let mut form = manual(FormPreset::Property, "Home");
        form.income = "1,200".to_string();
        let home = set_lived_in(&form, true);
        assert!(home.lived_in());
        assert_eq!(
            (home.subtype.as_str(), home.income.as_str()),
            ("Primary home", "")
        );
        let back = set_lived_in(&home, false);
        assert!(!back.lived_in());
        assert_eq!(back.subtype, "");
    }

    #[test]
    fn every_sample_holding_fills_a_form_that_saves_as_no_change() {
        let holdings = sample();
        assert!(holdings.len() > 10);
        for style in [
            DateStyle::Iso,
            DateStyle::Us,
            DateStyle::DayFirst,
            DateStyle::Words,
        ] {
            let dates = dates(style);
            for holding in &holdings {
                let form = fill(holding, &holdings, &dates);
                match save(&form, Some(holding), &holdings, &dates) {
                    Ok(Plan::Update {
                        patch,
                        edits,
                        added,
                        removed,
                        payments,
                    }) => {
                        assert_eq!(patch, HoldingPatch::default(), "{}", holding.name);
                        assert!(edits.is_empty(), "{}: {edits:?}", holding.name);
                        assert!(added.is_empty() && removed.is_empty(), "{}", holding.name);
                        assert_eq!(payments, None, "{}", holding.name);
                    }
                    other => panic!("{}: {other:?}", holding.name),
                }
            }
        }
    }

    #[test]
    fn the_sample_holdings_are_recognised_for_what_they_are() {
        let holdings = sample();
        let kind = |name: &str| {
            let form = fill(held(&holdings, name), &holdings, &us());
            (form.kind, form.preset)
        };
        assert_eq!(kind("VTI").0, FormKind::Market);
        assert_eq!(
            kind("Rental duplex"),
            (FormKind::Manual, FormPreset::Property)
        );
        assert_eq!(kind("Home"), (FormKind::Manual, FormPreset::Property));
        assert_eq!(
            kind("Home mortgage"),
            (FormKind::Manual, FormPreset::Mortgage)
        );
        assert_eq!(
            kind("Money market fund"),
            (FormKind::Manual, FormPreset::Fund)
        );
        let mortgage = fill(held(&holdings, "Rental mortgage"), &holdings, &us());
        assert_eq!(mortgage.secured_by, "Rental duplex");
        assert!(mortgage.debt && mortgage.is_mortgage() && !mortgage.pays_income());
        let rental = fill(held(&holdings, "Rental duplex"), &holdings, &us());
        assert_eq!(
            (rental.income.as_str(), rental.payment_kind()),
            ("1,450", "rent")
        );
        assert!(!rental.payments.is_empty());
    }

    #[test]
    fn a_new_stock_is_a_ticker_with_its_lots() {
        let mut form = blank("USD");
        form.symbol = " VTI ".to_string();
        form.asset_type = "Stocks".to_string();
        form.pay_dividend = "3.5".to_string();
        form.pay_months = vec![12, 3, 6, 9, 3];
        form.lots = vec![
            FormLot {
                quantity: "10".into(),
                date: "1/2/2020".into(),
                cost: "1,500".into(),
                account: "Brokerage".into(),
                owner: "Sam".into(),
                ..new_lot()
            },
            FormLot {
                quantity: "5".into(),
                owner: " Riley ".into(),
                note: " gift ".into(),
                ..new_lot()
            },
        ];
        form.payments = vec![
            FormPayment {
                date: "6/1/2026".into(),
                amount: "12.50".into(),
                ..FormPayment::default()
            },
            FormPayment::default(),
            FormPayment {
                date: "3/1/2026".into(),
                amount: "11".into(),
                note: "first".into(),
                kind: "special".into(),
            },
        ];
        let (holding, lots, payments) = added(&form);
        assert_eq!(holding.key, "VTI");
        assert_eq!(holding.price, PriceInput::Ticker);
        assert_eq!(holding.currency, None);
        assert_eq!((holding.yield_pct, holding.dividend), (None, Some(3.5)));
        assert_eq!(holding.pay_months, vec![3, 6, 9, 12]);
        assert!(!holding.debt && holding.bond.is_none() && holding.income_monthly.is_none());
        assert_eq!(lots.len(), 2);
        assert_eq!(
            (
                lots[0].quantity,
                lots[0].purchase_date.as_deref(),
                lots[0].cost_basis
            ),
            (10.0, Some("2020-01-02"), Some(1500.0))
        );
        // In an account the owner is the account's.
        assert_eq!(
            (lots[0].account.as_deref(), lots[0].owner.as_deref()),
            (Some("Brokerage"), None)
        );
        assert_eq!(
            (
                lots[1].owner.as_deref(),
                lots[1].note.as_deref(),
                lots[1].purchase_date.as_deref()
            ),
            (Some("Riley"), Some("gift"), None)
        );
        // Oldest first, the empty row dropped, a kind from the sheet kept.
        assert_eq!(payments.len(), 2);
        assert_eq!(
            (payments[0].date.as_str(), payments[0].kind.as_str()),
            ("2026-03-01", "special")
        );
        assert_eq!(
            (
                payments[1].date.as_str(),
                payments[1].kind.as_str(),
                payments[1].amount
            ),
            ("2026-06-01", "dividend", 12.5)
        );
    }

    #[test]
    fn a_payment_typed_on_the_page_joins_those_recorded() {
        let holdings = sample();
        let mut stock = held(&holdings, "VTI").clone();
        stock.distributions = vec![Distribution {
            date: "2026-06-01".into(),
            amount: 12.5,
            kind: "special".into(),
            note: String::new(),
        }];
        let all = with_payment(
            &stock,
            &holdings,
            "3/1/2026",
            "1,100.50",
            "Brokerage",
            &us(),
        )
        .unwrap();
        // Oldest first; what was recorded is untouched; the new one is a dividend, for a stock.
        assert_eq!(all.len(), 2);
        assert_eq!(
            (
                all[0].date.as_str(),
                all[0].amount,
                all[0].kind.as_str(),
                all[0].note.as_str()
            ),
            ("2026-03-01", 1100.5, "dividend", "Brokerage")
        );
        assert_eq!(all[1], stock.distributions[0]);
        // Nothing typed, no date, or no amount: said in words, and nothing to save.
        for (date, amount) in [("", ""), ("", "5"), ("3/1/2026", ""), ("3/1/2026", "0")] {
            assert!(with_payment(&stock, &holdings, date, amount, "", &us()).is_err());
        }
    }

    #[test]
    fn a_lot_typed_on_the_page_is_added_to_those_held() {
        let holdings = sample();
        let stock = held(&holdings, "VTI");
        assert_eq!(lot_ask(stock, &holdings, &us()), LotAsk::Units);
        let account = stock.lots[0].account.clone();
        let Plan::Update {
            patch,
            edits,
            added,
            removed,
            payments,
        } = with_lot(
            stock,
            &holdings,
            "2.5",
            "3/1/2026",
            "1,100.50",
            &account,
            &us(),
        )
        .unwrap()
        else {
            panic!("an update");
        };
        // Only the new lot: nothing else of the holding changes.
        assert_eq!(patch, HoldingPatch::default());
        assert!(edits.is_empty() && removed.is_empty() && payments.is_none());
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].quantity, 2.5);
        assert_eq!(added[0].purchase_date.as_deref(), Some("2026-03-01"));
        assert_eq!(added[0].cost_basis, Some(1100.5));
        assert_eq!(added[0].account.as_deref(), Some(account.as_str()));
        // The cost and the date can be left out; the quantity cannot.
        assert!(with_lot(stock, &holdings, "1", "", "", &account, &us()).is_ok());
        for quantity in ["", "0", "some"] {
            assert!(
                with_lot(stock, &holdings, quantity, "3/1/2026", "5", &account, &us()).is_err()
            );
        }
        // An account, a property and a debt have no lots to add to here.
        for other in holdings.iter().filter(|h| {
            let form = fill(h, &holdings, &us());
            form.simple_entry(Some(h)) || form.debt
        }) {
            assert_eq!(
                lot_ask(other, &holdings, &us()),
                LotAsk::None,
                "{}",
                other.key
            );
            assert!(with_lot(other, &holdings, "1", "", "", "", &us()).is_err());
        }
    }

    #[test]
    fn what_cannot_be_read_is_refused_in_words() {
        let mut form = blank("USD");
        form.symbol = "VTI".to_string();
        assert_eq!(refused(&form).message, "Each lot needs a quantity.");
        form.lots = vec![
            FormLot {
                quantity: "10".into(),
                ..new_lot()
            },
            FormLot {
                quantity: "5".into(),
                date: "soon".into(),
                ..new_lot()
            },
        ];
        assert_eq!(
            refused(&form).message,
            "Lot 2: Write the purchase date as month/day/year, like 3/15/2024."
        );
        form.lots[1].date.clear();
        form.lots[1].cost = "lots".to_string();
        assert_eq!(refused(&form).message, "Lot 2: “lots” is not a number.");
        form.lots[1].cost.clear();
        form.pay_yield = "-2".to_string();
        assert_eq!(
            refused(&form).message,
            "“-2” is not a number for the yield."
        );
        form.pay_yield.clear();
        form.counts_as = "US stocks 55%; nonsense".to_string();
        assert!(refused(&form)
            .message
            .starts_with("Write what it counts as like this"));
        form.counts_as = "US stocks 80%; Bonds 30%".to_string();
        assert_eq!(
            refused(&form).message,
            "The parts it counts as add up to more than 100%."
        );
        form.counts_as.clear();
        form.payments = vec![FormPayment {
            date: "1/5/2026".into(),
            ..FormPayment::default()
        }];
        assert_eq!(
            refused(&form).message,
            "enter the amount received as a number."
        );

        // A value that is not a number is refused over its box.
        let mut plain_value = manual(FormPreset::Plain, "Watch fund");
        plain_value.lots[0].quantity = "1".to_string();
        let refusal = refused(&plain_value);
        assert!(refusal.value);
        assert_eq!(
            refusal.message,
            "Enter a number in the box outlined in red."
        );
        let mut formula = blank("USD");
        formula.kind = FormKind::Formula;
        formula.name = "Fund".to_string();
        assert_eq!(
            refused(&formula).message,
            "Enter the formula, starting with =."
        );
    }

    #[test]
    fn a_pays_nothing_holding_has_a_yield_of_zero_and_nothing_else() {
        let mut form = blank("USD");
        form.symbol = "BRK.B".to_string();
        form.lots[0].quantity = "3".to_string();
        form.pay_yield = "2".to_string();
        form.pays_nothing = true;
        let (holding, _, _) = added(&form);
        assert_eq!(
            (
                holding.yield_pct,
                holding.dividend,
                holding.pay_months.len()
            ),
            (Some(0.0), None, 0)
        );
    }

    #[test]
    fn a_bank_account_is_one_unit_worth_its_balance() {
        let mut form = manual(FormPreset::Bank, "Checking");
        form.value = "12,400.55".to_string();
        form.rate = "0.5".to_string();
        form.subtype = "Checking".to_string();
        assert!(form.simple_bank() && form.simple_entry(None));
        let (holding, lots, _) = added(&form);
        assert_eq!(holding.price, PriceInput::Manual(12_400.55));
        assert_eq!(
            (
                holding.asset_type.as_str(),
                holding.yield_pct,
                holding.currency.as_deref()
            ),
            ("Cash", Some(0.5), Some("USD"))
        );
        assert_eq!((lots.len(), lots[0].quantity), (1, 1.0));
        assert_eq!(form.payment_kind(), "interest");
    }

    #[test]
    fn physical_cash_is_an_amount_in_a_currency_that_pays_nothing() {
        let mut form = manual(FormPreset::Cash, "Euros in the safe");
        form.value = "2,500".to_string();
        form.currency = "EUR".to_string();
        assert!(form.simple_bank() && form.simple_entry(None));
        assert!(!form.pays_income());
        let (holding, lots, _) = added(&form);
        assert_eq!(holding.price, PriceInput::Manual(2500.0));
        assert_eq!(
            (
                holding.asset_type.as_str(),
                holding.subtype.as_str(),
                holding.yield_pct,
                holding.currency.as_deref()
            ),
            ("Cash", "Physical cash", None, Some("EUR"))
        );
        assert_eq!((lots.len(), lots[0].quantity), (1, 1.0));

        // An account with a rate that turns out to be notes: read back as cash, the rate goes.
        let holdings = sample();
        let mut account = holdings
            .iter()
            .find(|h| {
                h.price_source.as_deref() == Some("manual")
                    && !h.debt
                    && h.asset_type == "Cash"
                    && h.bond.is_none()
                    && h.lots.len() == 1
                    && h.lots[0].quantity == Some(1.0)
            })
            .expect("the sample has a bank account")
            .clone();
        account.yield_pct = Some(1.5);
        let as_account = fill(&account, &holdings, &us());
        assert_eq!(as_account.preset, FormPreset::Bank);
        let as_cash = choose(&as_account, FormPreset::Cash);
        assert_eq!(as_cash.rate, "");
        match save(&as_cash, Some(&account), &holdings, &us()) {
            Ok(Plan::Update { patch, .. }) => {
                assert_eq!(patch.yield_pct, Some(None));
                assert_eq!(patch.subtype.as_deref(), Some("Physical cash"));
            }
            other => panic!("not a change: {other:?}"),
        }
        account.subtype = "Physical cash".to_string();
        account.yield_pct = None;
        let read = fill(&account, &holdings, &us());
        assert_eq!(read.preset, FormPreset::Cash);
        // And back to an account: the subtype is let go.
        assert_eq!(choose(&read, FormPreset::Bank).subtype, "");
    }

    #[test]
    fn a_money_market_fund_share_is_worth_one_and_costs_one() {
        let mut form = manual(FormPreset::Fund, "Sweep fund");
        form.lots[0].quantity = "8,000".to_string();
        form.rate = "4.1".to_string();
        let (holding, lots, _) = added(&form);
        assert_eq!(holding.price, PriceInput::Manual(1.0));
        assert_eq!(
            (lots[0].quantity, lots[0].cost_basis),
            (8000.0, Some(8000.0))
        );
        assert_eq!(holding.yield_pct, Some(4.1));
    }

    #[test]
    fn a_deposit_is_a_bond_of_one_purchase_at_what_it_pays_in_the_end() {
        let mut form = manual(FormPreset::Deposit, "One-year CD");
        form.principal = "10,000".to_string();
        form.rate = "5".to_string();
        form.opened = "6/1/2026".to_string();
        form.maturity = "6/1/2027".to_string();
        let (holding, lots, _) = added(&form);
        assert_eq!(holding.price, PriceInput::Estimated);
        let terms = holding.bond.expect("a deposit has terms");
        assert_eq!(
            (
                terms.maturity_date.as_str(),
                terms.coupon_pct,
                terms.identifier.as_str()
            ),
            ("2027-06-01", None, "")
        );
        assert_eq!(holding.yield_pct, Some(5.0));
        assert_eq!(
            (lots[0].purchase_date.as_deref(), lots[0].cost_basis),
            (Some("2026-06-01"), Some(10_000.0))
        );
        // A year at five percent, by days over 365.25.
        assert_eq!(lots[0].quantity, 10_499.65);
        form.maturity = "5/1/2026".to_string();
        assert_eq!(
            refused(&form).message,
            "The maturity date must be after the day it was opened."
        );
        form.rate.clear();
        assert_eq!(
            refused(&form).message,
            "Enter the interest rate, as a percent a year."
        );
    }

    #[test]
    fn a_bill_with_no_coupon_has_none_a_year() {
        let mut form = manual(FormPreset::Bond, "Bill 2027");
        form.maturity = "2027-05-15".to_string();
        form.coupon = "0".to_string();
        form.frequency = "0".to_string();
        form.lots[0] = FormLot {
            quantity: "10,000".into(),
            date: "5/20/2026".into(),
            cost: "9,600".into(),
            ..new_lot()
        };
        let terms = added(&form).0.bond.unwrap();
        assert_eq!(
            (terms.coupon_pct, terms.coupon_frequency),
            (Some(0.0), None)
        );
        form.coupon.clear();
        let terms = added(&form).0.bond.unwrap();
        assert_eq!((terms.coupon_pct, terms.coupon_frequency), (None, None));
        form.coupon = "4".to_string();
        assert_eq!(
            refused(&form).message,
            "Enter how many times a year the coupon is paid."
        );
    }

    #[test]
    fn a_bond_has_terms_and_a_price_for_a_hundred_or_an_estimate() {
        let mut form = manual(FormPreset::Bond, "Note 2030");
        form.maturity = "2030-05-15".to_string();
        form.coupon = "4.25".to_string();
        form.frequency = "2".to_string();
        form.identifier = " XX0000000001 ".to_string();
        form.asset_type = "Bonds".to_string();
        form.lots[0] = FormLot {
            quantity: "10,000".into(),
            date: "5/20/2025".into(),
            cost: "9,800".into(),
            ..new_lot()
        };
        let (holding, lots, _) = added(&form);
        assert_eq!(holding.price, PriceInput::Estimated);
        let terms = holding.bond.unwrap();
        assert_eq!(
            (
                terms.coupon_pct,
                terms.coupon_frequency,
                terms.identifier.as_str()
            ),
            (Some(4.25), Some(2.0), "XX0000000001")
        );
        assert_eq!(lots[0].quantity, 10_000.0);
        form.value = "98.5".to_string();
        assert_eq!(added(&form).0.price, PriceInput::Manual(98.5));
        form.value = "about par".to_string();
        assert!(refused(&form).value);
        form.value.clear();
        form.maturity.clear();
        assert_eq!(
            refused(&form).message,
            "Write the maturity date as month/day/year, like 5/20/2027."
        );
    }

    #[test]
    fn a_property_between_two_owners_is_a_row_for_each_share() {
        let mut form = manual(FormPreset::Property, "Beach house");
        form.value = "500,000".to_string();
        form.income = "2,000".to_string();
        form.property_date = "8/2/2020".to_string();
        form.property_paid = "400,000".to_string();
        form.lots = vec![
            FormLot {
                owner: "Sam".into(),
                share: "60".into(),
                ..new_lot()
            },
            FormLot {
                owner: "Riley".into(),
                share: "40%".into(),
                ..new_lot()
            },
        ];
        let (holding, lots, _) = added(&form);
        assert_eq!(
            (holding.price.clone(), holding.income_monthly),
            (PriceInput::Manual(500_000.0), Some(2000.0))
        );
        assert_eq!(
            (
                lots[0].quantity,
                lots[0].cost_basis,
                lots[0].owner.as_deref()
            ),
            (0.6, Some(240_000.0), Some("Sam"))
        );
        assert_eq!(
            (
                lots[1].quantity,
                lots[1].cost_basis,
                lots[1].purchase_date.as_deref()
            ),
            (0.4, Some(160_000.0), Some("2020-08-02"))
        );
        form.lots[1].share.clear();
        assert_eq!(refused(&form).message, "Enter each owner's share.");
        form.lots[1].share = "50".to_string();
        assert_eq!(
            refused(&form).message,
            "The shares add up to more than 100%."
        );
        // One owner with nothing typed has all of it.
        form.lots.truncate(1);
        form.lots[0].share.clear();
        assert_eq!(added(&form).1[0].quantity, 1.0);
        // A home pays nothing, which is kept as an income of zero.
        let home = set_lived_in(&form, true);
        let (holding, _, _) = added(&home);
        assert_eq!(
            (
                holding.income_monthly,
                holding.not_investable,
                holding.subtype.as_str()
            ),
            (Some(0.0), true, "Primary home")
        );
    }

    #[test]
    fn a_mortgage_is_a_debt_secured_by_a_property() {
        let mut form = manual(FormPreset::Mortgage, "Beach mortgage");
        form.value = "300,000".to_string();
        form.rate = "6.5".to_string();
        form.secured_by = "Beach house".to_string();
        form.not_investable = true;
        form.counts_as = "Stocks 50%".to_string();
        form.payments = vec![FormPayment {
            date: "nonsense".into(),
            ..FormPayment::default()
        }];
        let (holding, lots, payments) = added(&form);
        assert!(holding.debt);
        assert_eq!(
            (holding.asset_type.as_str(), holding.subtype.as_str()),
            ("Debt", "Mortgage")
        );
        assert_eq!(
            (holding.secured_by.as_deref(), holding.yield_pct),
            (Some("Beach house"), Some(6.5))
        );
        // A debt is not left out of plans, counts as nothing and records no payments.
        assert!(!holding.not_investable && holding.counts_as.is_empty() && payments.is_empty());
        assert_eq!(lots[0].quantity, 1.0);
        let debt = choose(&form, FormPreset::Debt);
        assert_eq!((debt.secured_by.as_str(), debt.subtype.as_str()), ("", ""));
        assert_eq!(added(&debt).0.secured_by, None);
    }

    #[test]
    fn a_private_fund_is_its_commitment_and_each_call_owns_what_it_paid_for() {
        let mut form = manual(FormPreset::PrivateFund, "Growth fund IV");
        form.value = "130,000".to_string();
        form.commitment = "200,000".to_string();
        form.lots = vec![
            FormLot {
                cost: "75,000".into(),
                date: "3/1/2024".into(),
                ..new_lot()
            },
            FormLot {
                cost: "25,000".into(),
                date: "3/1/2027".into(),
                ..new_lot()
            },
        ];
        let (holding, lots, _) = added(&form);
        assert_eq!(
            (holding.commitment, holding.price.clone()),
            (Some(200_000.0), PriceInput::Manual(130_000.0))
        );
        assert_eq!((lots[0].quantity, lots[1].quantity), (0.75, 0.25));
        // A call dated ahead waits as planned.
        assert_eq!((lots[0].planned, lots[1].planned), (false, true));
        assert_eq!(form.payment_kind(), "distribution");
        form.lots[1].cost.clear();
        assert!(refused(&form)
            .message
            .starts_with("Enter what was paid for each capital call."));
        form.lots.truncate(1);
        form.commitment.clear();
        assert_eq!(
            refused(&form).message,
            "Enter what you committed to the fund in all, as a number."
        );
    }

    #[test]
    fn a_property_under_construction_is_a_row_for_each_payment_and_owner() {
        let mut form = manual(FormPreset::OffPlan, "Tower flat");
        form.contract = "1,000,000".to_string();
        form.plan_owners = vec![
            FormLot {
                owner: "Sam".into(),
                share: "75".into(),
                ..new_lot()
            },
            FormLot {
                account: "Trust".into(),
                owner: "ignored".into(),
                share: "25".into(),
                ..new_lot()
            },
        ];
        form.lots = vec![
            FormLot {
                cost: "100,000".into(),
                date: "3/1/2026".into(),
                note: "Deposit".into(),
                ..new_lot()
            },
            FormLot {
                cost: "400,000".into(),
                date: "9/1/2027".into(),
                ..new_lot()
            },
        ];
        form.fees = vec![
            FormLot {
                cost: "4,000".into(),
                date: "3/1/2026".into(),
                note: "Registration".into(),
                ..new_lot()
            },
            new_lot(),
        ];
        let (holding, lots, _) = added(&form);
        assert_eq!(
            (holding.contract_price, holding.income_monthly),
            (Some(1_000_000.0), Some(0.0))
        );
        // With nothing typed for its worth, the whole property is worth its price.
        assert_eq!(holding.price, PriceInput::Manual(1_000_000.0));
        assert_eq!(lots.len(), 6);
        assert_eq!(
            (
                lots[0].quantity,
                lots[0].cost_basis,
                lots[0].owner.as_deref(),
                lots[0].planned
            ),
            (0.075, Some(75_000.0), Some("Sam"), false)
        );
        assert_eq!(
            (
                lots[1].quantity,
                lots[1].account.as_deref(),
                lots[1].owner.as_deref()
            ),
            (0.025, Some("Trust"), None)
        );
        assert_eq!(
            (
                lots[2].quantity,
                lots[2].planned,
                lots[2].purchase_date.as_deref()
            ),
            (0.3, true, Some("2027-09-01"))
        );
        // A fee is money in that pays off none of the price.
        assert_eq!(
            (
                lots[4].quantity,
                lots[4].cost_basis,
                lots[4].fee,
                lots[4].note.as_deref()
            ),
            (0.0, Some(3000.0), true, Some("Registration"))
        );
        form.plan_owners[1].share = "20".to_string();
        assert!(refused(&form)
            .message
            .starts_with("The owners' shares add up to 95%, not 100%."));
        form.plan_owners[1].share = "25".to_string();
        form.lots[1].cost = "950,000".to_string();
        assert_eq!(
            refused(&form).message,
            "The payments add up to more than the contract price."
        );
        form.lots[1].cost.clear();
        assert_eq!(
            refused(&form).message,
            "Payment 2: enter its amount as a number."
        );
        form.contract.clear();
        assert_eq!(
            refused(&form).message,
            "Enter the contract price of the whole property, as a number."
        );
    }

    #[test]
    fn gold_by_weight_is_its_pure_ounces() {
        let mut form = blank("USD");
        form.symbol = GOLD_SYMBOL.to_lowercase();
        assert!(form.is_gold() && !form.pays_income());
        form.lots = vec![
            FormLot {
                count: "2".into(),
                weight: "1".into(),
                unit: "oz".into(),
                karat: "24".into(),
                ..new_lot()
            },
            FormLot {
                weight: "31.1034768".into(),
                unit: "g".into(),
                karat: "18k".into(),
                note: "Bracelet".into(),
                ..new_lot()
            },
        ];
        let (_, lots, _) = added(&form);
        assert!((lots[0].quantity - 2.0).abs() < 1e-9);
        assert!((lots[1].quantity - 0.75).abs() < 1e-9);
        assert_eq!(
            lots[1].pieces,
            Some(Pieces {
                count: 1.0,
                weight: 31.103_476_8,
                unit: "g".to_string(),
                karat: 18.0
            })
        );
        form.lots[1].karat = "30".to_string();
        assert_eq!(
            refused(&form).message,
            "Item 2: Enter the karat, a number up to 24."
        );
        form.lots[1].karat = "18".to_string();
        form.lots[0].weight.clear();
        assert_eq!(
            refused(&form).message,
            "Item 1: Enter what one piece weighs."
        );
    }

    #[test]
    fn a_change_writes_only_what_changed() {
        let holdings = sample();
        let fund = held(&holdings, "VTI");
        assert!(fund.lots.len() >= 3);
        let mut form = fill(fund, &holdings, &us());
        form.theme = "Retirement".to_string();
        form.pay_dividend = "9.99".to_string();
        form.lots[0].cost = "1".to_string();
        form.lots[1].date.clear();
        let gone = form.lots.remove(2).original;
        form.lots.push(FormLot {
            quantity: "7".into(),
            date: "12/1/2026".into(),
            ..new_lot()
        });
        form.payments.push(FormPayment {
            date: "12/10/2026".into(),
            amount: "40".into(),
            ..FormPayment::default()
        });
        let Ok(Plan::Update {
            patch,
            edits,
            added,
            removed,
            payments,
        }) = save(&form, Some(fund), &holdings, &us())
        else {
            panic!("not a change");
        };
        let wanted = HoldingPatch {
            theme: Some("Retirement".to_string()),
            dividend: Some(Some(9.99)),
            ..HoldingPatch::default()
        };
        assert_eq!(patch, wanted);
        assert_eq!(edits.len(), 2);
        assert_eq!(
            edits[0],
            (
                fund.lots[0].id.clone(),
                LotPatch {
                    cost_basis: Some(Some(1.0)),
                    ..LotPatch::default()
                }
            )
        );
        assert_eq!(
            edits[1],
            (
                fund.lots[1].id.clone(),
                LotPatch {
                    purchase_date: Some(None),
                    ..LotPatch::default()
                }
            )
        );
        assert_eq!(
            (
                added.len(),
                added[0].quantity,
                added[0].purchase_date.as_deref()
            ),
            (1, 7.0, Some("2026-12-01"))
        );
        assert_eq!(removed, vec![gone]);
        let payments = payments.expect("the payments changed");
        assert_eq!(payments.len(), fund.distributions.len() + 1);
        assert_eq!(
            payments.last().map(|p| (p.amount, p.kind.as_str())),
            Some((40.0, "dividend"))
        );
    }

    #[test]
    fn a_lot_moved_to_an_account_gives_up_its_own_owner() {
        let holdings = sample();
        let property = held(&holdings, "Rental duplex");
        let mut form = fill(property, &holdings, &us());
        assert_eq!(form.lots[0].owner, "Sam and Riley");
        form.lots[0].account = "Joint brokerage".to_string();
        let Ok(Plan::Update { edits, .. }) = save(&form, Some(property), &holdings, &us()) else {
            panic!("not a change")
        };
        assert_eq!(
            edits[0].1,
            LotPatch {
                account: Some("Joint brokerage".to_string()),
                owner: Some(String::new()),
                ..LotPatch::default()
            }
        );
    }

    #[test]
    fn a_plain_value_made_a_bond_and_back_always_writes_its_price() {
        let holdings = sample();
        let bonds = held(&holdings, "Series I savings bonds");
        let mut form = fill(bonds, &holdings, &us());
        assert_eq!(form.preset, FormPreset::Plain);
        form = choose(&form, FormPreset::Bond);
        form.maturity = "1/1/2050".to_string();
        form.value.clear();
        let Ok(Plan::Update { patch, .. }) = save(&form, Some(bonds), &holdings, &us()) else {
            panic!("not a change")
        };
        assert_eq!(patch.price, Some(PriceInput::Estimated));
        assert_eq!(
            patch.bond.flatten().map(|terms| terms.maturity_date),
            Some("2050-01-01".to_string())
        );
    }

    #[test]
    fn more_options_says_what_is_set_while_folded() {
        let mut form = blank("USD");
        assert!(form.has_more());
        assert_eq!(form.more_set(), "");
        form.not_investable = true;
        form.tax_kind = "exempt".to_string();
        form.counts_as = "Stocks 60%".to_string();
        assert_eq!(
            form.more_set(),
            "left out of target plans, counts as several types, taxed its own way"
        );
        form.debt = true;
        assert_eq!(
            form.more_set(),
            "counts as a debt, counts as several types, taxed its own way"
        );
        form.notes = " \n ".to_string();
        assert!(!form.more_set().contains("notes"));
        form.notes = "Statement comes by post".to_string();
        assert_eq!(
            form.more_set(),
            "counts as a debt, counts as several types, taxed its own way, has notes"
        );
        // A loan has nothing else there, and still has its notes.
        assert!(manual(FormPreset::Mortgage, "Loan").has_more());
        assert!(manual(FormPreset::Bank, "Checking").has_more());
    }

    #[test]
    fn notes_are_kept_as_typed_and_cleared_when_emptied() {
        let mut form = manual(FormPreset::Plain, "Art");
        form.value = "5,000".to_string();
        form.lots[0].quantity = "1".to_string();
        form.notes = "  Valued by the gallery.\r\nhttps://example.com/valuation \n".to_string();
        let (holding, _, _) = added(&form);
        assert_eq!(
            holding.notes,
            "Valued by the gallery.\nhttps://example.com/valuation"
        );

        let holdings = sample();
        let mut kept = held(&holdings, "VTI").clone();
        kept.notes = holding.notes.clone();
        let patch = |form: &HoldingForm| match save(form, Some(&kept), &holdings, &us()) {
            Ok(Plan::Update { patch, .. }) => patch,
            other => panic!("not a change: {other:?}"),
        };
        let mut form = fill(&kept, &holdings, &us());
        assert_eq!(form.notes, kept.notes);
        assert_eq!(patch(&form).notes, None);
        form.notes = "Ask Sam before selling.".to_string();
        assert_eq!(
            patch(&form),
            HoldingPatch {
                notes: Some("Ask Sam before selling.".to_string()),
                ..HoldingPatch::default()
            }
        );
        form.notes = "  ".to_string();
        assert_eq!(patch(&form).notes, Some(String::new()));

        form.notes = "x".repeat(5_001);
        assert_eq!(
            save(&form, Some(&kept), &holdings, &us())
                .expect_err("too long")
                .message,
            "Notes can be up to 5,000 characters. These are 5,001."
        );
    }

    #[test]
    fn a_vacation_home_is_its_own_subtype_and_gives_way_to_the_other_two() {
        let property = choose(&blank("USD"), FormPreset::Property);
        let vacation = set_vacation(&set_lived_in(&property, true));
        assert_eq!(vacation.subtype, VACATION_HOME);
        assert!(!vacation.not_investable && !vacation.pays_nothing);
        let home = set_lived_in(&vacation, true);
        assert_eq!(home.subtype, "Primary home");
        assert!(home.not_investable && home.pays_nothing);
        let rental = set_lived_in(&vacation, false);
        assert_eq!(rental.subtype, "");
    }
    fn sold(lot: &LotView, amount: &str) -> SaleLot {
        SaleLot {
            lot_id: lot.id.clone(),
            sold: amount.to_string(),
        }
    }

    #[test]
    fn a_sale_asks_for_what_the_holding_is_held_in() {
        let holdings = sample();
        let ask = |name: &str| fill(held(&holdings, name), &holdings, &us()).sale_ask();
        assert_eq!(ask("Apple Inc"), SaleAsk::Units);
        assert_eq!(ask("Euro savings"), SaleAsk::Units);
        assert_eq!(ask("Money market fund"), SaleAsk::Shares);
        // One of something with a value of its own goes whole, as a home does.
        assert_eq!(ask("Series I savings bonds"), SaleAsk::Whole);
        assert_eq!(ask("Home"), SaleAsk::Whole);
        assert_eq!(ask("Emergency fund"), SaleAsk::Whole);
        assert_eq!(manual(FormPreset::Bond, "A bill").sale_ask(), SaleAsk::Face);
    }

    #[test]
    fn part_of_a_money_market_fund_is_sold_not_all_of_it() {
        let holdings = sample();
        let fund = held(&holdings, "Money market fund");
        let form = fill(fund, &holdings, &us());
        let lot = &fund.lots[0];

        // The total alone says how many shares went from the one lot.
        let sales = sale(&form, fund, &[], "", "5,000").unwrap();
        assert_eq!(sales.len(), 1);
        assert_eq!((sales[0].quantity, sales[0].proceeds), (5_000.0, 5_000.0));
        // So do the shares alone.
        let sales = sale(&form, fund, &[sold(lot, "3,000")], "", "").unwrap();
        assert_eq!((sales[0].quantity, sales[0].proceeds), (3_000.0, 3_000.0));
        // The two have to agree, and neither can be more than is held.
        let problem = sale(&form, fund, &[sold(lot, "12,000")], "", "5,000").unwrap_err();
        assert!(problem
            .message
            .starts_with("A share is worth 1, so 12,000 shares fetch 12,000, not 5,000."));
        assert!(sale(&form, fund, &[], "", "20,000").is_err());
        assert!(sale(&form, fund, &[sold(lot, "20,000")], "", "").is_err());
        assert_eq!(
            sale(&form, fund, &[], "", "").unwrap_err().message,
            "Enter how much was sold."
        );

        // With several lots the total does not say which: it is asked.
        let mut two = fund.clone();
        let mut second = lot.clone();
        second.id = "l_second".to_string();
        second.quantity = Some(4_000.0);
        two.lots.push(second);
        assert_eq!(
            sale(&form, &two, &[], "", "5,000").unwrap_err().message,
            "Enter the shares sold from each lot: together they should come to 5,000."
        );
        // Its fields are filled from the total, the oldest lot first, for the user to change.
        two.lots[0].purchase_date = Some("2024-05-01".into());
        two.lots[1].purchase_date = Some("2023-02-01".into());
        let spread = sale_spread(&form, &two, "5,000").unwrap();
        assert_eq!(
            spread
                .iter()
                .map(|l| (l.lot_id.as_str(), l.sold.as_str()))
                .collect::<Vec<_>>(),
            vec![(two.lots[0].id.as_str(), "1,000"), ("l_second", "4,000")]
        );
        assert_eq!(sale_total(&form, &spread, "").as_deref(), Some("5,000"));
        assert_eq!(sale(&form, &two, &spread, "", "5,000").unwrap().len(), 2);
        // Less than the oldest holds leaves the other alone; more than all is held fills both.
        let part = sale_spread(&form, &two, "2,500.5").unwrap();
        assert_eq!(
            (part[0].sold.as_str(), part[1].sold.as_str()),
            ("", "2,500.5")
        );
        let over = sale_spread(&form, &two, "99,000").unwrap();
        assert_eq!(sale_total(&form, &over, "").as_deref(), Some("16,000"));
        assert!(sale_spread(&form, &two, "").is_none());
        assert!(sale_spread(&form, &two, "0").is_none());
        let typed = [sold(&two.lots[0], "1,000"), sold(&two.lots[1], "4,000")];
        let sales = sale(&form, &two, &typed, "", "5,000").unwrap();
        assert_eq!(
            sales
                .iter()
                .map(|s| (s.lot_id.as_str(), s.quantity))
                .collect::<Vec<_>>(),
            vec![(two.lots[0].id.as_str(), 1_000.0), ("l_second", 4_000.0)]
        );
    }

    #[test]
    fn a_sale_takes_only_the_lots_given_an_amount() {
        let holdings = sample();
        let apple = held(&holdings, "Apple Inc");
        let form = fill(apple, &holdings, &us());
        let typed = [sold(&apple.lots[0], ""), sold(&apple.lots[1], "10")];
        let sales = sale(&form, apple, &typed, "200", "").unwrap();
        assert_eq!(sales.len(), 1);
        assert_eq!(sales[0].lot_id, apple.lots[1].id);
        assert_eq!((sales[0].quantity, sales[0].proceeds), (10.0, 2_000.0));
        // The total wins over the price, and is split by what each lot gave.
        let typed = [sold(&apple.lots[0], "30"), sold(&apple.lots[1], "10")];
        let sales = sale(&form, apple, &typed, "200", "4,000").unwrap();
        assert_eq!((sales[0].proceeds, sales[1].proceeds), (3_000.0, 1_000.0));
        assert_eq!(
            sale(&form, apple, &[], "200", "").unwrap_err().message,
            "Enter how much was sold."
        );
        assert_eq!(
            sale(&form, apple, &typed, "", "").unwrap_err().message,
            "Enter the price per unit or the total proceeds."
        );

        // The lots typed say the total where a price is known.
        assert_eq!(
            sale_total(&form, &typed, "200.105"),
            Some("8,004.2".to_string())
        );
        assert_eq!(sale_total(&form, &typed, ""), None);
        assert_eq!(sale_total(&form, &[], "200"), None);
        let fund = held(&holdings, "Money market fund");
        let shares = [sold(&fund.lots[0], "1,500.5")];
        assert_eq!(
            sale_total(&fill(fund, &holdings, &us()), &shares, ""),
            Some("1,500.5".to_string())
        );

        // What is sold whole takes every lot for the one total.
        let home = held(&holdings, "Home");
        let form = fill(home, &holdings, &us());
        let sales = sale(&form, home, &[], "", "900,000").unwrap();
        assert_eq!(sales.len(), home.lots.len());
        assert_eq!(sales.iter().map(|s| s.proceeds).sum::<f64>(), 900_000.0);
        assert!(sale(&form, home, &[], "", "").is_err());
    }
}
