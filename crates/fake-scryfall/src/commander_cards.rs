//! Invented cards for Commander tests and multiplayer formats.
//! Includes partner commanders, partner-with pairs, background commanders and enchantments,
//! planeswalker commanders, companions, 3-color commanders, and basic lands.

fn commander_card(
    base_url: &str,
    number: u32,
    name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    extra: serde_json::Value,
) -> serde_json::Value {
    let h = format!("{number:02x}");
    let id = format!("{h}{h}{h}{h}-{h}{h}-{h}{h}-{h}{h}-{h}{h}{h}{h}{h}{h}");
    let image = |size: &str| format!("{base_url}/images/{id}/0/{size}.png?t=1700000000");
    let mut card = serde_json::json!({
        "id": id,
        "oracle_id": format!("00000000-0000-0000-0000-{number:012}"),
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "cmc": 0.0,
        "type_line": type_line,
        "oracle_text": oracle_text,
        "colors": [],
        "color_identity": [],
        "keywords": [],
        "legalities": {
            "standard": "legal",
            "pioneer": "legal",
            "modern": "legal",
            "legacy": "legal",
            "vintage": "legal",
            "pauper": "legal",
            "commander": "legal",
            "brawl": "legal"
        },
        "games": ["paper"],
        "set": "syn",
        "collector_number": format!("{number}"),
        "lang": "en",
        "released_at": "2026-01-01",
        "image_status": "highres_scan",
        "image_uris": {
            "grid": image("grid"),
            "display": image("display"),
            "normal": image("normal"),
            "large": image("large"),
            "art_crop": image("art_crop")
        },
        "artist": format!("Synthetic Artist {number}")
    });
    if let (Some(card), Some(extra)) = (card.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            card.insert(key.clone(), value.clone());
        }
    }
    card
}

pub(crate) fn build_commander_cards(base_url: &str) -> Vec<serde_json::Value> {
    let card = |number, name, mana_cost, type_line, text, extra| {
        commander_card(base_url, number, name, mana_cost, type_line, text, extra)
    };
    vec![
        // 101. Synthetic Island (Basic Land)
        card(
            101,
            "Synthetic Island",
            "",
            "Basic Land - Island",
            "({T}: Add {U}.)",
            serde_json::json!({ "color_identity": ["U"] }),
        ),
        // 102. Synthetic Swamp (Basic Land)
        card(
            102,
            "Synthetic Swamp",
            "",
            "Basic Land - Swamp",
            "({T}: Add {B}.)",
            serde_json::json!({ "color_identity": ["B"] }),
        ),
        // 103. Synthetic Wastes (Basic Land)
        card(
            103,
            "Synthetic Wastes",
            "",
            "Basic Land",
            "{T}: Add {C}.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // 104. Synthetic Partner Alpha (Red partner)
        card(
            104,
            "Synthetic Partner Alpha",
            "{2}{R}",
            "Legendary Creature - Human Warrior",
            "Partner",
            serde_json::json!({
                "cmc": 3.0,
                "power": "3",
                "toughness": "2",
                "colors": ["R"],
                "color_identity": ["R"],
                "keywords": ["Partner"]
            }),
        ),
        // 105. Synthetic Partner Beta (Blue partner)
        card(
            105,
            "Synthetic Partner Beta",
            "{2}{U}",
            "Legendary Creature - Human Wizard",
            "Partner",
            serde_json::json!({
                "cmc": 3.0,
                "power": "2",
                "toughness": "3",
                "colors": ["U"],
                "color_identity": ["U"],
                "keywords": ["Partner"]
            }),
        ),
        // 106. Synthetic Bonded Sol (Partner with Synthetic Bonded Luna)
        card(
            106,
            "Synthetic Bonded Sol",
            "{1}{W}",
            "Legendary Creature - Cleric",
            "Partner with Synthetic Bonded Luna",
            serde_json::json!({
                "cmc": 2.0,
                "power": "2",
                "toughness": "2",
                "colors": ["W"],
                "color_identity": ["W"],
                "keywords": ["Partner with"]
            }),
        ),
        // 107. Synthetic Bonded Luna (Partner with Synthetic Bonded Sol)
        card(
            107,
            "Synthetic Bonded Luna",
            "{1}{B}",
            "Legendary Creature - Rogue",
            "Partner with Synthetic Bonded Sol",
            serde_json::json!({
                "cmc": 2.0,
                "power": "2",
                "toughness": "1",
                "colors": ["B"],
                "color_identity": ["B"],
                "keywords": ["Partner with"]
            }),
        ),
        // 108. Synthetic Lantern Warden (Choose a Background commander)
        card(
            108,
            "Synthetic Lantern Warden",
            "{1}{G}",
            "Legendary Creature - Human Peasant",
            "Choose a Background",
            serde_json::json!({
                "cmc": 2.0,
                "power": "2",
                "toughness": "2",
                "colors": ["G"],
                "color_identity": ["G"],
                "keywords": ["Choose a Background"]
            }),
        ),
        // 109. Synthetic Hearth Upbringing (Background enchantment)
        card(
            109,
            "Synthetic Hearth Upbringing",
            "{1}{W}",
            "Legendary Enchantment - Background",
            "Commander creatures you own get +1/+1.",
            serde_json::json!({
                "cmc": 2.0,
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        // 110. Synthetic Mind Weaver (Planeswalker can be your commander)
        card(
            110,
            "Synthetic Mind Weaver",
            "{2}{U}{U}",
            "Legendary Planeswalker - Weaver",
            "Synthetic Mind Weaver can be your commander.",
            serde_json::json!({
                "cmc": 4.0,
                "loyalty": "4",
                "colors": ["U"],
                "color_identity": ["U"]
            }),
        ),
        // 111. Synthetic Companion Lurker (Companion creature)
        card(
            111,
            "Synthetic Companion Lurker",
            "{1}{G}{G}",
            "Creature - Beast",
            "Companion - Each permanent card in your starting deck has mana value 1 or less.",
            serde_json::json!({
                "cmc": 3.0,
                "power": "3",
                "toughness": "3",
                "colors": ["G"],
                "color_identity": ["G"],
                "keywords": ["Companion"]
            }),
        ),
        // 112. Synthetic Triarch Sovereign (3-color commander)
        card(
            112,
            "Synthetic Triarch Sovereign",
            "{1}{G}{W}{U}",
            "Legendary Creature - Noble",
            "Vigilance, haste",
            serde_json::json!({
                "cmc": 4.0,
                "power": "21",
                "toughness": "4",
                "colors": ["G", "W", "U"],
                "color_identity": ["G", "W", "U"],
                "keywords": ["Vigilance", "Haste"]
            }),
        ),
    ]
}

/// Returns four distinct, fully legal 100-card Commander decklists for E2E multiplayer testing.
pub fn four_invented_commander_decks() -> [String; 4] {
    [
        // Deck 1: Solo 3-color Commander (G, W, U)
        concat!(
            "Commander\n",
            "1 Synthetic Triarch Sovereign\n",
            "Deck\n",
            "33 Synthetic Plains\n",
            "33 Synthetic Island\n",
            "33 Synthetic Forest\n"
        )
        .to_string(),
        // Deck 2: Partner Commanders (R, U)
        concat!(
            "Commander\n",
            "1 Synthetic Partner Alpha\n",
            "1 Synthetic Partner Beta\n",
            "Deck\n",
            "49 Synthetic Mountain\n",
            "49 Synthetic Island\n"
        )
        .to_string(),
        // Deck 3: Partner with Commanders (W, B)
        concat!(
            "Commander\n",
            "1 Synthetic Bonded Sol\n",
            "1 Synthetic Bonded Luna\n",
            "Deck\n",
            "49 Synthetic Plains\n",
            "49 Synthetic Swamp\n"
        )
        .to_string(),
        // Deck 4: Choose a Background Commander (G, W)
        concat!(
            "Commander\n",
            "1 Synthetic Lantern Warden\n",
            "1 Synthetic Hearth Upbringing\n",
            "Deck\n",
            "49 Synthetic Forest\n",
            "49 Synthetic Plains\n"
        )
        .to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_commander_cards_and_decks() {
        let cards = build_commander_cards("http://localhost:8080");
        assert_eq!(cards.len(), 12);
        for c in &cards {
            assert!(c.get("name").is_some());
            assert!(c.get("id").is_some());
            assert!(c.get("oracle_id").is_some());
            assert!(c.get("type_line").is_some());
        }

        let decks = four_invented_commander_decks();
        assert_eq!(decks.len(), 4);
        for d in decks {
            assert!(d.starts_with("Commander\n"));
            assert!(d.contains("\nDeck\n"));
        }
    }
}
