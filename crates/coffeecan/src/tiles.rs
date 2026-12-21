//! What stands on a holding's tile where it has no symbol to show: a glyph
//! for what it is. Worked out here so that every device draws the same one.

/// The glyph for a holding with no symbol, by a short name the apps draw
/// from: `house`, `bank`, `gold`, `paper`, `case`, `card`, `coin`, and for
/// things owned and used `car`, `watch`, `gem`, `bag`, `art`, `boat`,
/// `sofa`, `wine`, `music`, `camera`, `computer`, `bike`, else `tag`; `grid`
/// for anything else.
///
/// A personal item is told apart by the words of its name and subtype ("My
/// car", "Wedding ring"): there is nothing else to go by.
pub fn glyph(asset_type: &str, subtype: &str, name: &str, debt: bool) -> String {
    let kind = asset_type.to_lowercase();
    // What a text says a thing is, if it says: a word of it is one of these,
    // or begins with one of four letters or more ("vehicles", "watches").
    // A watch is looked for before a boat: a maker's name for one may have
    // "yacht" in it.
    let item = |text: &str| -> Option<&'static str> {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let says = |wanted: &[&str]| {
            words.iter().any(|word| {
                wanted
                    .iter()
                    .any(|w| word == w || (w.len() >= 4 && word.starts_with(w)))
            })
        };
        Some(
            if says(&[
                "watch",
                "rolex",
                "omega",
                "patek",
                "cartier",
                "breitling",
                "tudor",
                "seiko",
                "timepiece",
                "chronograph",
                "clock",
            ]) {
                "watch"
            } else if says(&[
                "jewelry",
                "jewellery",
                "jewel",
                "ring",
                "rings",
                "necklace",
                "bracelet",
                "earring",
                "diamond",
                "gem",
                "gems",
                "gemstone",
                "pearl",
                "pendant",
                "brooch",
            ]) {
                "gem"
            } else if says(&[
                "bag", "bags", "handbag", "purse", "clutch", "tote", "luggage", "suitcase",
            ]) {
                "bag"
            } else if says(&[
                "car",
                "cars",
                "vehicle",
                "truck",
                "suv",
                "van",
                "jeep",
                "sedan",
                "auto",
                "automobile",
                "tesla",
                "pickup",
                "rv",
                "camper",
            ]) {
                "car"
            } else if says(&[
                "motorcycle",
                "motorbike",
                "bike",
                "bicycle",
                "scooter",
                "moped",
            ]) {
                "bike"
            } else if says(&["boat", "yacht", "sailboat", "jetski", "dinghy", "kayak"]) {
                "boat"
            } else if says(&[
                "art",
                "artwork",
                "painting",
                "sculpture",
                "print",
                "prints",
                "photograph",
                "drawing",
                "antique",
                "collectible",
                "collection",
            ]) {
                "art"
            } else if says(&[
                "computer",
                "laptop",
                "macbook",
                "phone",
                "iphone",
                "ipad",
                "tablet",
                "electronics",
            ]) {
                "computer"
            } else if says(&[
                "furniture",
                "sofa",
                "couch",
                "table",
                "chair",
                "bed",
                "rug",
                "carpet",
            ]) {
                "sofa"
            } else if says(&[
                "wine",
                "whisky",
                "whiskey",
                "cellar",
                "spirits",
                "champagne",
            ]) {
                "wine"
            } else if says(&[
                "guitar",
                "piano",
                "violin",
                "instrument",
                "drum",
                "cello",
                "saxophone",
            ]) {
                "music"
            } else if says(&["camera", "lens", "lenses"]) {
                "camera"
            } else {
                return None;
            },
        )
    };
    // The asset type and the subtype are what the user chose to call the
    // thing, and say more than a name does: they are asked first, each alone.
    let owned = || item(asset_type).or_else(|| item(subtype));
    let glyph = if debt {
        "card"
    } else if kind.contains("real estate") {
        "house"
    } else if kind.contains("personal") {
        owned().or_else(|| item(name)).unwrap_or("tag")
    } else if kind.contains("cash") {
        // Notes and coins are in no bank.
        if subtype
            .trim()
            .eq_ignore_ascii_case(crate::form::PHYSICAL_CASH)
        {
            "note"
        } else {
            "bank"
        }
    } else if kind.contains("gold") {
        "gold"
    } else if kind.contains("bond") {
        "paper"
    } else if kind.contains("private") {
        "case"
    } else if kind.contains("crypto") {
        "coin"
    } else if kind.contains("stock") || kind.contains("fund") || kind.contains("equit") {
        "grid"
    } else {
        // An asset type of the user's own ("Watches", "Vehicles"), or a
        // subtype that says what it is.
        owned().unwrap_or("grid")
    };
    glyph.to_string()
}

/// The sign a well-known coin goes by, for its tile, where the holding is
/// one: followed under the coin and a currency run together ("BTCUSD",
/// "CURRENCY:ETHEUR"), or under the coin's code alone where its asset type
/// says crypto. None for any other holding, and for a coin with no sign of
/// its own, which keeps the letters of its code.
pub fn coin_sign(key: &str, asset_type: &str) -> Option<String> {
    const MONEY: &[&str] = &[
        "USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "USDT", "USDC",
    ];
    const SIGNS: &[(&str, &str)] = &[
        ("BTC", "₿"),
        ("XBT", "₿"),
        ("ETH", "Ξ"),
        ("LTC", "Ł"),
        ("DOGE", "Ð"),
        ("SOL", "◎"),
        ("ADA", "₳"),
        ("XRP", "✕"),
        ("BCH", "Ƀ"),
        ("XMR", "ɱ"),
        ("USDT", "₮"),
    ];
    let key = key.trim().to_uppercase();
    let code = key.rsplit(':').next().unwrap_or(&key);
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let sign = |coin: &str| {
        SIGNS
            .iter()
            .find(|(known, _)| *known == coin)
            .map(|(_, sign)| sign.to_string())
    };
    // The coin with the currency it is priced in after it.
    let paired = MONEY
        .iter()
        .filter_map(|money| code.strip_suffix(money))
        .find_map(sign);
    paired.or_else(|| {
        asset_type
            .to_lowercase()
            .contains("crypto")
            .then(|| sign(&code))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::glyph;

    #[test]
    fn a_personal_item_is_told_by_the_words_of_its_name() {
        let personal = |name: &str| glyph("Personal", "", name, false);
        assert_eq!(personal("My car"), "car");
        assert_eq!(personal("Family vehicles"), "car");
        assert_eq!(personal("Wedding ring"), "gem");
        assert_eq!(personal("Jewellery"), "gem");
        assert_eq!(personal("Dive watch"), "watch");
        assert_eq!(personal("Leather handbags"), "bag");
        assert_eq!(personal("Oil painting"), "art");
        assert_eq!(personal("Sailboat"), "boat");
        assert_eq!(personal("Road bike"), "bike");
        assert_eq!(personal("Grand piano"), "music");
        assert_eq!(personal("Tablet"), "computer");
        assert_eq!(personal("Dining table"), "sofa");
        // A word that only has one of these inside it is not that thing.
        assert_eq!(personal("Scarf"), "tag");
        assert_eq!(personal("Startup shares"), "tag");
        assert_eq!(personal("Something else"), "tag");
        // A watch whose model has a boat in its name is a watch.
        assert_eq!(personal("Rolex Yacht-Master"), "watch");
        // The asset type and the subtype say more than the name: they are asked first.
        assert_eq!(glyph("Personal", "Watches", "Yacht-Master", false), "watch");
        assert_eq!(
            glyph("Personal", "Jewellery", "Grandmother's watch chain", false),
            "gem"
        );
        assert_eq!(glyph("Watches", "", "Yacht-Master", false), "watch");
        assert_eq!(glyph("Vehicles", "", "The blue one", false), "car");
        assert_eq!(
            glyph("Collectibles", "Handbags", "Ring-handle tote", false),
            "art"
        );
        // The subtype counts too.
        assert_eq!(glyph("Personal", "Vehicle", "The blue one", false), "car");
    }

    #[test]
    fn a_well_known_coin_goes_by_its_sign() {
        use super::coin_sign;
        assert_eq!(coin_sign("BTCUSD", "Crypto").as_deref(), Some("₿"));
        assert_eq!(coin_sign("CURRENCY:ETHEUR", "").as_deref(), Some("Ξ"));
        assert_eq!(coin_sign("BTC-USDT", "Crypto").as_deref(), Some("₿"));
        // The code alone, where the asset type says what it is.
        assert_eq!(coin_sign("SOL", "Crypto").as_deref(), Some("◎"));
        assert_eq!(coin_sign("SOL", "Stocks"), None);
        // A coin with no sign of its own, and what is no coin, keep their letters.
        assert_eq!(coin_sign("LINKUSD", "Crypto"), None);
        assert_eq!(coin_sign("AAPL", "Stocks"), None);
        assert_eq!(coin_sign("EURUSD", "Cash"), None);
    }

    #[test]
    fn other_kinds_go_by_their_asset_type() {
        assert_eq!(glyph("Real estate", "", "Car park", false), "house");
        assert_eq!(
            glyph("Cash", "Savings", "Ring-fenced savings", false),
            "bank"
        );
        assert_eq!(glyph("Cash", "Physical cash", "Euros", false), "note");
        assert_eq!(glyph("Gold", "", "Coins", false), "gold");
        assert_eq!(glyph("Bonds", "", "Note 2030", false), "paper");
        assert_eq!(glyph("Private equity", "", "Fund II", false), "case");
        assert_eq!(glyph("Crypto", "", "Cold wallet", false), "coin");
        assert_eq!(glyph("Real estate", "", "Mortgage", true), "card");
        assert_eq!(glyph("Stocks", "", "Something unlisted", false), "grid");
    }
}
