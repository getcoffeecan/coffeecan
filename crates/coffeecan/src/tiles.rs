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
    let words: Vec<String> = format!("{subtype} {name}")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    // A word of the name is one of these, or begins with one of four letters
    // or more ("vehicles", "watches", "paintings").
    let says = |wanted: &[&str]| {
        words.iter().any(|word| {
            wanted
                .iter()
                .any(|w| word == w || (w.len() >= 4 && word.starts_with(w)))
        })
    };
    let item = || {
        if says(&[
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
        } else if says(&["watch", "rolex", "omega", "timepiece", "clock"]) {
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
            "tag"
        }
    };
    let glyph = if debt {
        "card"
    } else if kind.contains("real estate") {
        "house"
    } else if kind.contains("personal") {
        item()
    } else if kind.contains("cash") {
        "bank"
    } else if kind.contains("gold") {
        "gold"
    } else if kind.contains("bond") {
        "paper"
    } else if kind.contains("private") {
        "case"
    } else if kind.contains("crypto") {
        "coin"
    } else {
        "grid"
    };
    glyph.to_string()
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
        // The subtype counts too.
        assert_eq!(glyph("Personal", "Vehicle", "The blue one", false), "car");
    }

    #[test]
    fn other_kinds_go_by_their_asset_type() {
        assert_eq!(glyph("Real estate", "", "Car park", false), "house");
        assert_eq!(
            glyph("Cash", "Savings", "Ring-fenced savings", false),
            "bank"
        );
        assert_eq!(glyph("Gold", "", "Coins", false), "gold");
        assert_eq!(glyph("Bonds", "", "Note 2030", false), "paper");
        assert_eq!(glyph("Private equity", "", "Fund II", false), "case");
        assert_eq!(glyph("Crypto", "", "Cold wallet", false), "coin");
        assert_eq!(glyph("Real estate", "", "Mortgage", true), "card");
        assert_eq!(glyph("Stocks", "", "Something unlisted", false), "grid");
    }
}
