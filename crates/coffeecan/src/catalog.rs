//! What the app ships with: asset types and subtypes to pick from, and the
//! symbols people commonly hold whose Google Finance spelling is not obvious.
//! Users can type anything else; these are only suggestions.

use crate::model::Book;

pub struct AssetType {
    pub name: &'static str,
    /// Holdings of this type are liabilities by default.
    pub debt: bool,
    pub subtypes: &'static [&'static str],
}

pub const ASSET_TYPES: &[AssetType] = &[
    AssetType {
        name: "Stocks",
        debt: false,
        subtypes: &[
            "US stocks",
            "International markets stocks",
            "Developed markets stocks",
            "Emerging markets stocks",
        ],
    },
    AssetType {
        name: "Bonds",
        debt: false,
        subtypes: &[
            "T-bills",
            "T-notes",
            "Treasury bonds",
            "TIPS",
            "Corporate bonds",
            "Emerging market bonds",
        ],
    },
    AssetType {
        name: "Cash",
        debt: false,
        subtypes: &[
            "Checking",
            "Savings",
            "Business checking",
            "Money market",
            "CDs",
            "T-bills",
        ],
    },
    AssetType {
        name: "Real estate",
        debt: false,
        subtypes: &[
            "Primary home",
            "Vacation home",
            "Rental property",
            "Land",
            "Private real estate",
            "Public REIT real estate",
        ],
    },
    AssetType {
        name: "Gold",
        debt: false,
        subtypes: &["Physical gold", "Gold funds"],
    },
    AssetType {
        name: "Crypto",
        debt: false,
        subtypes: &["Bitcoin", "Ether"],
    },
    AssetType {
        name: "Private equity",
        debt: false,
        subtypes: &["Funds", "Direct investments"],
    },
    AssetType {
        name: "Business ownership",
        debt: false,
        subtypes: &[],
    },
    AssetType {
        name: "Personal",
        debt: false,
        subtypes: &["Vehicles", "Watches and jewellery", "Art"],
    },
    AssetType {
        name: "Other",
        debt: false,
        subtypes: &["Vehicles", "Collectibles"],
    },
    AssetType {
        name: "Debt",
        debt: true,
        subtypes: &[
            "Mortgage",
            "Personal loan",
            "Pledged asset line",
            "Margin",
            "Car loan",
            "Credit card",
        ],
    },
];

pub struct Symbol {
    /// As GOOGLEFINANCE wants it in a sheet.
    pub symbol: &'static str,
    pub label: &'static str,
    pub asset_type: &'static str,
    pub subtype: &'static str,
    /// Something the user should know before relying on the price.
    pub note: &'static str,
}

pub const SYMBOLS: &[Symbol] = &[
    Symbol {
        symbol: "BTCUSD",
        label: "Bitcoin",
        asset_type: "Crypto",
        subtype: "Bitcoin",
        note: "",
    },
    Symbol {
        symbol: "ETHUSD",
        label: "Ether",
        asset_type: "Crypto",
        subtype: "Ether",
        note: "",
    },
    // The largest coins that Google has a price for, as Google spells them (asked on 2026-12-11: most need
    // "CURRENCY:" before them; Dogecoin, Chainlink, Avalanche and Tron have no price either way).
    Symbol {
        symbol: "CURRENCY:USDTUSD",
        label: "Tether",
        asset_type: "Crypto",
        subtype: "Tether",
        note: "",
    },
    Symbol {
        symbol: "CURRENCY:XRPUSD",
        label: "XRP",
        asset_type: "Crypto",
        subtype: "XRP",
        note: "",
    },
    Symbol {
        symbol: "CURRENCY:BNBUSD",
        label: "BNB",
        asset_type: "Crypto",
        subtype: "BNB",
        note: "",
    },
    Symbol {
        symbol: "CURRENCY:SOLUSD",
        label: "Solana",
        asset_type: "Crypto",
        subtype: "Solana",
        note: "",
    },
    Symbol {
        symbol: "CURRENCY:ADAUSD",
        label: "Cardano",
        asset_type: "Crypto",
        subtype: "Cardano",
        note: "",
    },
    Symbol {
        symbol: "BCHUSD",
        label: "Bitcoin Cash",
        asset_type: "Crypto",
        subtype: "Bitcoin Cash",
        note: "",
    },
    Symbol {
        symbol: "CURRENCY:LTCUSD",
        label: "Litecoin",
        asset_type: "Crypto",
        subtype: "Litecoin",
        note: "",
    },
    Symbol {
        symbol: "COMEX:GCW00",
        label: "Physical gold",
        asset_type: "Gold",
        subtype: "Physical gold",
        note: "A futures price, close to spot but not the same. Google sometimes withholds it.",
    },
    Symbol {
        symbol: "COMEX:SIW00",
        label: "Silver, per troy ounce",
        asset_type: "Other",
        subtype: "",
        note: "A futures price, close to spot but not the same. Google sometimes withholds it.",
    },
];

pub struct TaxTreatment {
    pub name: &'static str,
    /// Local names for it, so people outside the US recognise their own.
    pub examples: &'static str,
}

/// How an account's contents are taxed. Three categories that exist in most
/// countries under local names. It is free text in the sheet: anyone whose
/// system does not fit can type their own.
pub const TAX_TREATMENTS: &[TaxTreatment] = &[
    TaxTreatment {
        name: "Taxable",
        examples: "An ordinary brokerage or bank account",
    },
    TaxTreatment {
        name: "Tax-deferred",
        examples:
            "Taxed on withdrawal: 401(k), traditional IRA, RRSP, most pensions, superannuation",
    },
    TaxTreatment {
        name: "Tax-free",
        examples: "Growth is not taxed: Roth IRA, ISA, TFSA, PEA",
    },
];

pub struct Exchange {
    /// Prefix before the colon, as in `LON:VOD`.
    pub prefix: &'static str,
    pub name: &'static str,
    /// False when Google refuses to serve the exchange in Sheets.
    pub supported: bool,
}

pub const EXCHANGES: &[Exchange] = &[
    Exchange {
        prefix: "NASDAQ",
        name: "Nasdaq",
        supported: true,
    },
    Exchange {
        prefix: "NYSE",
        name: "New York",
        supported: true,
    },
    Exchange {
        prefix: "MUTF",
        name: "US mutual funds",
        supported: true,
    },
    Exchange {
        prefix: "LON",
        name: "London (quoted in pence)",
        supported: true,
    },
    Exchange {
        prefix: "TSE",
        name: "Toronto",
        supported: true,
    },
    Exchange {
        prefix: "ETR",
        name: "Frankfurt (Xetra)",
        supported: true,
    },
    Exchange {
        prefix: "HKG",
        name: "Hong Kong",
        supported: true,
    },
    Exchange {
        prefix: "TYO",
        name: "Tokyo",
        supported: false,
    },
];

/// True when a type of this name is a liability in the shipped list.
pub fn is_debt_type(name: &str) -> bool {
    ASSET_TYPES
        .iter()
        .any(|t| t.debt && t.name.eq_ignore_ascii_case(name.trim()))
}

/// Choices to offer in pickers: the shipped lists first, then whatever else
/// the user's own sheet already uses.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Suggestions {
    pub asset_types: Vec<String>,
    pub subtypes: Vec<String>,
    pub themes: Vec<String>,
}

fn merged<'a>(
    shipped: impl Iterator<Item = &'a str>,
    used: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    let add = |list: &mut Vec<String>, others: &[String], value: &str| {
        let value = value.trim();
        let known = |l: &[String]| l.iter().any(|v| v.eq_ignore_ascii_case(value));
        if !value.is_empty() && !known(list) && !known(others) {
            list.push(value.to_string());
        }
    };
    for value in shipped {
        add(&mut out, &[], value);
    }
    for value in used {
        add(&mut extra, &out, value);
    }
    extra.sort_by_key(|v| v.to_lowercase());
    out.extend(extra);
    out
}

pub fn suggestions(book: &Book) -> Suggestions {
    let holdings = &book.holdings;
    Suggestions {
        asset_types: merged(
            ASSET_TYPES.iter().map(|t| t.name),
            holdings.iter().map(|h| h.asset_type.as_str()),
        ),
        subtypes: merged(
            ASSET_TYPES.iter().flat_map(|t| t.subtypes.iter().copied()),
            holdings.iter().map(|h| h.subtype.as_str()),
        ),
        themes: merged(
            std::iter::empty(),
            holdings.iter().map(|h| h.theme.as_str()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_values_come_first_and_user_values_are_added_once() {
        let out = merged(
            ["Stocks", "Debt"].into_iter(),
            ["debt", "Wine", " Art ", "wine", ""].into_iter(),
        );
        assert_eq!(out, vec!["Stocks", "Debt", "Art", "Wine"]);
    }

    #[test]
    fn debt_types_are_recognised_whatever_the_case() {
        assert!(is_debt_type(" debt "));
        assert!(!is_debt_type("Stocks"));
        assert!(!is_debt_type("Mortgage"));
    }

    #[test]
    fn every_shipped_symbol_names_a_shipped_type() {
        for symbol in SYMBOLS {
            assert!(
                ASSET_TYPES.iter().any(|t| t.name == symbol.asset_type),
                "{}",
                symbol.symbol
            );
        }
    }
}
