//! Invented cards for the table UI tests: attachments, a Vehicle, a Saga, a battle, modes, X,
//! kicker, flashback, an Adventure, a sacrifice cost, control, per-opponent targets, and a
//! "you may" trigger.
//! Most cost {0}, so a test can cast them without lands.
//! Synthetic Surge has X in its cost, which asks for the value of X, and gains a fixed life.

/// One invented card. `number` makes its ids: 41 gives the card id
/// `ab1e0000-0000-0000-0000-000000000041` and the oracle id `...000000000041`.
fn table_ui_card(
    base_url: &str,
    number: u32,
    name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    extra: serde_json::Value,
) -> serde_json::Value {
    let id = format!("ab1e0000-0000-0000-0000-{number:012}");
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
            "commander": "legal"
        },
        "games": ["paper"],
        "set": "syn",
        "collector_number": number.to_string(),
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

pub(crate) fn build_table_ui_cards(base_url: &str) -> Vec<serde_json::Value> {
    let card = |number, name, mana_cost, type_line, text, extra| {
        table_ui_card(base_url, number, name, mana_cost, type_line, text, extra)
    };
    vec![
        card(
            41,
            "Synthetic Rampart",
            "{0}",
            "Enchantment - Aura",
            "Enchant creature\nEnchanted creature gets +2/+2.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            42,
            "Synthetic Blade",
            "{0}",
            "Artifact - Equipment",
            "Equipped creature gets +1/+1.\nEquip {0}",
            serde_json::json!({}),
        ),
        card(
            43,
            "Synthetic Skiff",
            "{0}",
            "Artifact - Vehicle",
            "Crew 1",
            serde_json::json!({ "power": "3", "toughness": "3" }),
        ),
        card(
            44,
            "Synthetic Chronicle",
            "{0}",
            "Enchantment - Saga",
            "I - Draw a card.\nII - You gain 2 life.\nIII - Draw a card.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            45,
            "Synthetic Bastion",
            "{0}",
            "Battle - Siege",
            "When Synthetic Bastion is defeated, draw a card.",
            serde_json::json!({ "defense": "4", "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            46,
            "Synthetic Charm",
            "{0}",
            "Sorcery",
            "Choose one -\n* Draw a card.\n* You gain 3 life.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            47,
            "Synthetic Duet",
            "{0}",
            "Sorcery",
            "Choose two -\n* Draw a card.\n* You gain 3 life.\n* Synthetic Duet deals 1 damage to any target.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        card(
            48,
            "Synthetic Surge",
            "{X}{G}",
            "Sorcery",
            "You gain 3 life.",
            serde_json::json!({ "colors": ["G"], "color_identity": ["G"] }),
        ),
        // Damage divided among two targets, to divide it while casting (rule 601.2d).
        card(
            408,
            "Synthetic Splitting Flare",
            "{R}",
            "Instant",
            "Synthetic Splitting Flare deals 4 damage divided as you choose among two target creatures.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            49,
            "Synthetic Flare",
            "{R}",
            "Instant",
            "Flashback {1}{R}\nSynthetic Flare deals 2 damage to any target.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            50,
            "Synthetic Altar",
            "{0}",
            "Sorcery",
            "As an additional cost to cast Synthetic Altar, sacrifice a creature.\nDraw two cards.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        card(
            51,
            "Synthetic Seizure",
            "{0}",
            "Sorcery",
            "Gain control of target creature with mana value 7 or less until end of turn.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            52,
            "Synthetic Purge",
            "{0}",
            "Sorcery",
            "For each opponent, destroy target creature that player controls.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        card(
            53,
            "Synthetic Squire",
            "{0}",
            "Creature - Human Soldier",
            "",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        card(
            54,
            "Synthetic Dominion",
            "{0}",
            "Enchantment - Aura",
            "Enchant creature\nYou control enchanted creature.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            55,
            "Synthetic Mirror Mage",
            "{0}",
            "Creature - Human Wizard",
            "{T}: Create a token that's a copy of another target nonlegendary creature you control, except it has haste.",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["U"],
                "color_identity": ["U"]
            }),
        ),
        card(
            56,
            "Synthetic Restorer",
            "{0}",
            "Creature - Elf",
            "When this creature enters, untap target permanent.",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["G"],
                "color_identity": ["G"]
            }),
        ),
        card(
            57,
            "Synthetic Inscription",
            "{0}",
            "Sorcery",
            "Kicker {0}
Choose one. If Synthetic Inscription was kicked, choose any number instead.
* Draw a card.
* You gain 3 life.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        card(
            58,
            "Synthetic Clone",
            "{0}",
            "Creature - Shapeshifter",
            "You may have this creature enter as a copy of a creature with power 2 or less.",
            serde_json::json!({
                "power": "0",
                "toughness": "0",
                "colors": ["U"],
                "color_identity": ["U"]
            }),
        ),
        card(
            70,
            "Synthetic Recall",
            "{0}",
            "Sorcery",
            "Choose one or both -\n* Return target land card from your graveyard to your hand.\n* Return target enchantment card from your graveyard to your hand.",
            serde_json::json!({ "colors": ["G"], "color_identity": ["G"] }),
        ),
        card(
            71,
            "Synthetic Twin",
            "{0}",
            "Instant",
            "Copy target instant or sorcery spell. You may choose new targets for the copy.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            72,
            "Synthetic Halo",
            "{0}",
            "Enchantment",
            "",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            59,
            "Synthetic Duplicator",
            "{0}",
            "Sorcery",
            "Create a token that's a copy of target creature with power 3 or less.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            60,
            "Synthetic Swift Duplicator",
            "{0}",
            "Sorcery",
            "Create a token that's a copy of target creature, except it has haste.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            61,
            "Synthetic Swarm Duplicator",
            "{0}",
            "Sorcery",
            "Create three tokens that are copies of target creature.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            62,
            "Synthetic Goblin Maker",
            "{0}",
            "Sorcery",
            "Create a 1/1 red Goblin creature token with haste.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        // Two triggered abilities on one event, for the dialog that orders triggers.
        card(
            80,
            "Synthetic Twinflame",
            "{0}",
            "Creature - Elemental",
            "When Synthetic Twinflame enters, you gain 2 life.\nWhen Synthetic Twinflame enters, draw a card and you gain 3 life.",
            serde_json::json!({ "power": "1", "toughness": "1", "colors": ["R"], "color_identity": ["R"] }),
        ),
        // A loyalty ability with two targets of one kind, to target two objects of one pile.
        card(
            81,
            "Synthetic Groundskeeper",
            "{0}",
            "Legendary Planeswalker - Groundskeeper",
            "+1: Untap two target lands. You gain 1 life.",
            serde_json::json!({ "loyalty": "3", "colors": ["G"], "color_identity": ["G"] }),
        ),
        // An Adventure card, to cast its creature from exile after the adventure.
        card(
            82,
            "Synthetic Wanderer // Synthetic Detour",
            "{0}",
            "Creature - Human Scout // Sorcery - Adventure",
            "Vigilance\n//\nYou gain 4 life.",
            serde_json::json!({
                "layout": "adventure",
                "colors": ["G"],
                "color_identity": ["G"],
                "keywords": ["Vigilance"],
                "card_faces": [
                    {
                        "object": "card_face",
                        "name": "Synthetic Wanderer",
                        "mana_cost": "{0}",
                        "type_line": "Creature - Human Scout",
                        "oracle_text": "Vigilance",
                        "power": "2",
                        "toughness": "2"
                    },
                    {
                        "object": "card_face",
                        "name": "Synthetic Detour",
                        "mana_cost": "{0}",
                        "type_line": "Sorcery - Adventure",
                        "oracle_text": "You gain 4 life."
                    }
                ]
            }),
        ),
        // A "you may" trigger, for the question that shows the text of the ability.
        card(
            83,
            "Synthetic Spiritcaller",
            "{0}",
            "Creature - Human Monk",
            "Whenever you cast an Aura spell, you may gain 2 life.",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        // A land that enters tapped, for the flight of a played land onto a tapped tile.
        card(
            84,
            "Synthetic Slow Marsh",
            "",
            "Land",
            "This land enters tapped.
{T}: Add {B}.",
            serde_json::json!({ "color_identity": ["B"] }),
        ),
        // A venture, and a dungeon card with a fork, to choose the next room on the dungeon card.
        card(
            85,
            "Synthetic Delver",
            "{0}",
            "Instant",
            "Venture into the dungeon.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            86,
            "Synthetic Warren",
            "",
            "Dungeon",
            "Synthetic Entry -> Synthetic Left Wing, Synthetic Right Wing: You gain 1 life.
Synthetic Left Wing -> Synthetic Depths: You gain 2 life.
Synthetic Right Wing -> Synthetic Depths: You gain 3 life.
Synthetic Depths: You gain 4 life.",
            serde_json::json!({}),
        ),
        card(
            604,
            "Synthetic Burrow",
            "",
            "Dungeon",
            "Synthetic Mouth: You gain 5 life.
Synthetic Pool: You gain 6 life.",
            serde_json::json!({}),
        ),
        // Choices that are typed or searched as a permanent enters (rules 201.4, 205.3e).
        card(
            470,
            "Synthetic Censor",
            "{0}",
            "Artifact",
            "As Synthetic Censor enters, choose a creature card name.
Activated abilities of permanents with the chosen name can't be activated.",
            serde_json::json!({ "color_identity": [] }),
        ),
        card(
            471,
            "Synthetic Kinship",
            "{0}",
            "Artifact",
            "As Synthetic Kinship enters, choose a creature type.
Creatures you control of the chosen type get +3/+2.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // Takes the initiative, which moves into the dungeon of that type (rule 727.2).
        card(
            472,
            "Synthetic Pathfinder",
            "{0}",
            "Creature - Human Scout",
            "When this creature enters, you gain 1 life and you take the initiative.",
            serde_json::json!({ "power": "1", "toughness": "1", "color_identity": [] }),
        ),
        card(
            473,
            "Synthetic Undercroft",
            "",
            "Dungeon - Undercity",
            "Synthetic Stair -> Synthetic Cellar, Synthetic Vault: You gain 1 life.
Synthetic Cellar -> Synthetic Sump: You gain 2 life.
Synthetic Vault -> Synthetic Sump: You gain 3 life.
Synthetic Sump: You gain 4 life.",
            serde_json::json!({}),
        ),
        card(
            474,
            "Synthetic Shapeling",
            "{0}",
            "Creature - Shapeshifter",
            "As Synthetic Shapeling enters, choose 3/3 or 1/5.",
            serde_json::json!({ "power": "0", "toughness": "0", "color_identity": [] }),
        ),
        // Puts a creature onto the battlefield attacking, which its controller aims (rule 508.4).
        card(
            122,
            "Synthetic Ambusher",
            "{0}",
            "Instant",
            "Create a 2/2 red Goblin creature token that's tapped and attacking.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        // Makes every blocker cost mana, which the blocking player pays as blockers are declared
        // (rules 509.1d to 509.1f).
        card(
            550,
            "Synthetic Toll Gate",
            "{0}",
            "Enchantment",
            "Creatures can't block unless their controller pays {1} for each creature they control that's blocking.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        // Puts two cards on top of a library at once, so the owner arranges them (rule 401.4).
        card(
            120,
            "Synthetic Reshelf",
            "{0}",
            "Sorcery",
            "Put two target cards from your graveyard on top of your library.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        // Shows the top card of its player's library to everyone (rule 401.5).
        card(
            121,
            "Synthetic Crystal",
            "{0}",
            "Artifact",
            "The top card of your library is revealed.
You may cast spells from the top of your library.",
            serde_json::json!({}),
        ),
        // An artifact that chooses a color as it enters, for the dialog that asks for it.
        card(
            185,
            "Synthetic Prism",
            "{0}",
            "Artifact",
            "As Synthetic Prism enters, choose a color.\n{T}: Add one mana of the chosen color.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // An enchantment that chooses between two words as it enters (rule 607.2f).
        card(
            186,
            "Synthetic Banner",
            "{0}",
            "Enchantment",
            "As Synthetic Banner enters, choose Sun or Moon.
Whenever you cast a spell, if you chose Sun, you gain 2 life.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // A creature that exiles creature cards of its controller's graveyard as it enters
        // (rule 614.13a), and a plain creature card for it to exile.
        card(
            404,
            "Synthetic Ghoul",
            "{0}",
            "Creature - Zombie",
            "As Synthetic Ghoul enters, exile any number of creature cards from your graveyard.",
            serde_json::json!({ "color_identity": [], "power": "1", "toughness": "1" }),
        ),
        card(
            405,
            "Synthetic Cub",
            "{0}",
            "Creature - Bear",
            "",
            serde_json::json!({ "color_identity": [], "power": "2", "toughness": "2" }),
        ),
        // A land that may be paid for with life as it enters (rule 607.2g).
        card(
            400,
            "Synthetic Grotto",
            "",
            "Land",
            "As Synthetic Grotto enters, you may pay 2 life. If you don't, it enters tapped.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // A creature as large as the life paid as it enters (rule 607.2g).
        card(
            401,
            "Synthetic Mass",
            "{0}",
            "Creature - Golem",
            "As Synthetic Mass enters, pay any amount of life.
Synthetic Mass's power and toughness are each equal to the life paid as it entered.",
            serde_json::json!({ "color_identity": [], "power": "0", "toughness": "0" }),
        ),
        // An instant that shields its controller from a source of damage they choose, which
        // they click on the table (rule 609.7a).
        card(
            402,
            "Synthetic Screen",
            "{0}",
            "Instant",
            "Prevent the next 2 damage that a source of your choice would deal to you this turn.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // A sorcery that changes the text of a permanent: the player picks the word to replace
        // and then the word to put in its place (rule 612.2).
        card(
            403,
            "Synthetic Dye",
            "{0}",
            "Sorcery",
            "Change the text of target permanent by replacing all instances of one color word with another.",
            serde_json::json!({ "color_identity": [] }),
        ),
        // Opening-hand action cards (rules 103.5b, 103.6a, 103.6b) and player counter cards.
        card(
            460,
            "Synthetic Leyline",
            "{2}{G}{G}",
            "Enchantment",
            "If Synthetic Leyline is in your opening hand, you may begin the game with it on the battlefield.",
            serde_json::json!({ "colors": ["G"], "color_identity": ["G"] }),
        ),
        card(
            461,
            "Synthetic Powder",
            "{3}",
            "Artifact",
            "Any time you could mulligan, you may exile your hand and draw that many cards.",
            serde_json::json!({}),
        ),
        card(
            87,
            "Synthetic Herald",
            "{3}{W}{W}",
            "Creature - Angel",
            "You may reveal Synthetic Herald from your opening hand. If you do, at the beginning of the first upkeep, you gain 3 life.",
            serde_json::json!({ "power": "4", "toughness": "4", "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            88,
            "Synthetic Venom",
            "{0}",
            "Sorcery",
            "Target player gets 5 poison counters.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        card(
            89,
            "Synthetic Beacon",
            "{0}",
            "Sorcery",
            "You get 3 energy counters. You get 2 experience counters.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            450,
            "Synthetic Pledge",
            "{0}",
            "Sorcery",
            "You get an emblem with \"Creatures you control get +1/+1.\"",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            451,
            "Synthetic Wish",
            "{0}",
            "Sorcery",
            "Reveal a creature card you own from outside the game and put it into your hand.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            452,
            "Synthetic Mourner",
            "{0}",
            "Creature - Spirit",
            "Sacrifice this creature: You gain 1 life.
Exile this card from your graveyard: You gain 3 life.",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        card(
            453,
            "Synthetic Whelp",
            "{1}{G}",
            "Creature - Bear",
            "",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["G"],
                "color_identity": ["G"]
            }),
        ),
        card(
            454,
            "Synthetic Ogre",
            "{2}{R}",
            "Creature - Ogre",
            "",
            serde_json::json!({
                "power": "3",
                "toughness": "3",
                "colors": ["R"],
                "color_identity": ["R"]
            }),
        ),
        card(
            455,
            "Synthetic Seer",
            "{0}",
            "Creature - Human",
            "You may reveal the first card you draw in each turn as you draw it.\nWhenever you reveal a creature card this way, you gain 2 life.",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["U"],
                "color_identity": ["U"]
            }),
        ),
        card(
            456,
            "Synthetic Study",
            "{0}",
            "Sorcery",
            "Draw a card.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            457,
            "Synthetic Stamper",
            "{0}",
            "Sorcery",
            "Put a name sticker on a creature you own.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            458,
            "Synthetic Mutt",
            "{0}",
            "Creature - Dog",
            "",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        card(
            459,
            "Synthetic Spires",
            "",
            "Land",
            "{T}: Add one mana of either circled color.",
            serde_json::json!({
                "colors": [],
                "color_identity": []
            }),
        ),
        // The token that Synthetic Goblin Maker makes, which has art of its own.
        card(
            63,
            "Goblin",
            "",
            "Token Creature - Goblin",
            "Haste",
            serde_json::json!({
                "layout": "token",
                "power": "1",
                "toughness": "1",
                "colors": ["R"],
                "color_identity": ["R"],
                "keywords": ["Haste"]
            }),
        ),
        // M1 table UI cards: piles, party, pawprints, opponent-chosen modes, and sectors.
        card(
            301,
            "Synthetic Fork Rite",
            "{0}",
            "Sorcery",
            "Reveal the top three cards of your library. An opponent splits them into two piles. The picked pile goes to your hand and the rest go to your graveyard.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            302,
            "Synthetic Roll Call",
            "{0}",
            "Sorcery",
            "Each player keeps a party of creatures they control and sacrifices the others.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            303,
            "Synthetic Cleric",
            "{0}",
            "Creature - Human Cleric",
            "",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        card(
            304,
            "Synthetic Rogue",
            "{0}",
            "Creature - Human Rogue",
            "",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["B"],
                "color_identity": ["B"]
            }),
        ),
        card(
            305,
            "Synthetic Bard",
            "{0}",
            "Creature - Human Bard",
            "",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["G"],
                "color_identity": ["G"]
            }),
        ),
        card(
            306,
            "Synthetic Season",
            "{0}",
            "Sorcery",
            "Choose up to three {P} worth of modes. You may choose the same mode more than once.\n{P} - You gain 2 life.\n{P}{P} - Each opponent loses 3 life.",
            serde_json::json!({ "colors": ["G"], "color_identity": ["G"] }),
        ),
        card(
            307,
            "Synthetic Verdict Lamp",
            "{0}",
            "Artifact",
            "When Synthetic Verdict Lamp enters, an opponent chooses one -\n* You gain 3 life.\n* Each opponent loses 2 life.",
            serde_json::json!({}),
        ),
        card(
            308,
            "Synthetic Surveyor",
            "{0}",
            "Creature - Human",
            "Space sculptor",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["W"],
                "color_identity": ["W"],
                "keywords": ["Space sculptor"]
            }),
        ),
        // M2 table UI cards: coin flips and dice.
        card(
            309,
            "Synthetic Coin Call",
            "{0}",
            "Sorcery",
            "Flip a coin. If you win the flip, you gain 4 life. If you lose the flip, you lose 2 life.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            310,
            "Synthetic Die Cast",
            "{0}",
            "Sorcery",
            "Roll a d20. You gain life equal to the result.",
            serde_json::json!({ "colors": ["R"], "color_identity": ["R"] }),
        ),
        card(
            311,
            "Synthetic Roll Booster",
            "{0}",
            "Artifact",
            "You may pay {1} to add 3 to the result of a die you roll.",
            serde_json::json!({}),
        ),
        // M3 table UI cards: face-down creatures and levelers.
        card(
            500,
            "Synthetic Maskling",
            "{0}",
            "Creature - Beast",
            "Morph {1}",
            serde_json::json!({
                "power": "3",
                "toughness": "3",
                "colors": ["G"],
                "color_identity": ["G"],
                "keywords": ["Morph"]
            }),
        ),
        card(
            501,
            "Synthetic Trainee",
            "{0}",
            "Creature - Human",
            "Level up {0}
LEVEL 1+
2/3
Flying",
            serde_json::json!({
                "power": "0",
                "toughness": "1",
                "colors": ["W"],
                "color_identity": ["W"],
                "keywords": ["Level up"]
            }),
        ),
        // M4 table UI cards: a Class, a Saga with read ahead and a meld pair.
        card(
            502,
            "Synthetic Pennant",
            "{0}",
            "Enchantment - Class",
            "Creatures you control get +1/+1.
{1}: Level 2
When this Class becomes level 2, you gain 3 life.
{2}: Level 3
Creatures you control get +2/+2.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            503,
            "Synthetic Epic",
            "{0}",
            "Enchantment - Saga",
            "Read ahead
I - You gain 1 life.
II - You gain 10 life.
III - You gain 100 life.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"], "keywords": ["Read ahead"] }),
        ),
        card(
            504,
            "Synthetic Hound",
            "{0}",
            "Creature - Dog",
            "{0}: Exile Synthetic Hound and Synthetic Hunter, then meld them into Synthetic Chimera.",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["R"],
                "color_identity": ["R"]
            }),
        ),
        card(
            505,
            "Synthetic Hunter",
            "{0}",
            "Creature - Human",
            "",
            serde_json::json!({
                "power": "3",
                "toughness": "3",
                "colors": ["R"],
                "color_identity": ["R"]
            }),
        ),
        card(
            506,
            "Synthetic Chimera",
            "",
            "Creature - Dog Human",
            "Trample",
            serde_json::json!({
                "power": "6",
                "toughness": "6",
                "colors": ["R"],
                "color_identity": ["R"],
                "keywords": ["Trample"]
            }),
        ),
        // M5 table UI cards: a Case, a Spacecraft with station and a plain creature.
        card(
            507,
            "Synthetic Casebook",
            "{0}",
            "Enchantment - Case",
            "To solve - You control a creature.
Solved - Creatures you control get +1/+1.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            508,
            "Synthetic Gunboat",
            "{0}",
            "Artifact - Spacecraft",
            "Station
2+ | Flying",
            serde_json::json!({ "power": "2", "toughness": "2" }),
        ),
        card(
            509,
            "Synthetic Scout",
            "{0}",
            "Creature - Human",
            "",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["W"],
                "color_identity": ["W"]
            }),
        ),
        // M6 table UI cards: the monarch and day and night.
        card(
            510,
            "Synthetic Crown",
            "{0}",
            "Sorcery",
            "You become the monarch.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            511,
            "Synthetic Dayfall",
            "{0}",
            "Sorcery",
            "It becomes day.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            513,
            "Synthetic Reset",
            "{0}",
            "Sorcery",
            "Restart the game.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        // M6 table UI cards: mutate.
        card(
            514,
            "Synthetic Gnawer",
            "{0}",
            "Creature - Beast",
            "",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["G"],
                "color_identity": ["G"]
            }),
        ),
        card(
            515,
            "Synthetic Mutant",
            "{0}",
            "Creature - Beast",
            "Mutate {0}
Whenever this creature mutates, you gain 2 life.",
            serde_json::json!({
                "power": "5",
                "toughness": "5",
                "colors": ["G"],
                "color_identity": ["G"],
                "keywords": ["Mutate"]
            }),
        ),
        card(
            516,
            "Synthetic Vanishing",
            "{0}",
            "Instant",
            "Exile target creature you control, then return it to the battlefield under your control.",
            serde_json::json!({ "colors": ["U"], "color_identity": ["U"] }),
        ),
        card(
            512,
            "Synthetic Nightfall",
            "{0}",
            "Sorcery",
            "It becomes night.",
            serde_json::json!({ "colors": ["B"], "color_identity": ["B"] }),
        ),
        // An Aura that may attach as it is turned face up (rule 303.4k).
        card(
            560,
            "Synthetic Veil",
            "{0}",
            "Enchantment - Aura",
            "Enchant creature
Enchanted creature gets +2/+2.
Morph {0}
As this Aura is turned face up, you may attach it to a creature you control.",
            serde_json::json!({
                "colors": ["B"],
                "color_identity": ["B"],
                "keywords": ["Enchant", "Morph"]
            }),
        ),
        // Exiles a card face down that its controller may look at and cast (rule 601.3f).
        card(
            561,
            "Synthetic Spyglass",
            "{0}",
            "Artifact",
            "You may cast spells from among face-down cards you exiled.
{0}: Exile the top card of your library face down and look at it.",
            serde_json::json!({}),
        ),
        // A cost that exiles graveyard cards, which the permanent then finds (rule 607.2q).
        card(
            562,
            "Synthetic Ghast",
            "{0}",
            "Creature - Zombie",
            "As an additional cost to cast this spell, you may exile a creature card from your graveyard.
{0}: Return each card exiled with this creature to its owner's hand.",
            serde_json::json!({
                "power": "2",
                "toughness": "2",
                "colors": ["B"],
                "color_identity": ["B"]
            }),
        ),
        // A draw step its controller may skip, with an action after (rule 614.10b).
        card(
            563,
            "Synthetic Abstinence",
            "{0}",
            "Enchantment",
            "If you would begin your draw step, you may skip that draw step instead. If you do, you gain 3 life.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        // Face-down exile piles that nobody may look at, and an effect that chooses one
        // (rule 406.4).
        card(
            564,
            "Synthetic Strongbox",
            "{0}",
            "Artifact",
            "When this artifact enters, exile the top two cards of target player's library face down.",
            serde_json::json!({}),
        ),
        card(
            565,
            "Synthetic Recycler",
            "{0}",
            "Creature - Construct",
            "When this creature enters, put a card an opponent owns from exile into that player's graveyard.",
            serde_json::json!({ "power": "3", "toughness": "3", "color_identity": [] }),
        ),
        // An Aura that chooses a permanent as it enters (rule 707.2c).
        card(
            566,
            "Synthetic Likeness",
            "{0}",
            "Enchantment - Aura",
            "Enchant creature
As this Aura enters, choose a creature you control.
Enchanted creature is a copy of the chosen permanent.",
            serde_json::json!({
                "colors": ["U"],
                "color_identity": ["U"],
                "keywords": ["Enchant"]
            }),
        ),
        // Special actions: a card its owner may discard (rule 116.2e), a static ability any
        // player may pay to ignore (rule 116.2d) and an effect its controller may pay to end
        // (rule 116.2c).
        card(
            600,
            "Synthetic Vulture",
            "{0}",
            "Creature - Bird",
            "You may discard this card at any time you could cast an instant.",
            serde_json::json!({
                "power": "1", "toughness": "1", "colors": ["B"], "color_identity": ["B"]
            }),
        ),
        card(
            601,
            "Synthetic Barrier",
            "{0}",
            "Enchantment",
            "Creatures can't enter the battlefield. Any player may pay {1} for that player to ignore this effect until end of turn.",
            serde_json::json!({ "colors": ["W"], "color_identity": ["W"] }),
        ),
        card(
            602,
            "Synthetic Clinger",
            "{0}",
            "Creature - Spirit",
            "Haste\n{T}: Synthetic Clinger loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay {1} to end this effect.\nEnchanted creature gets +2/+2.",
            serde_json::json!({
                "power": "1",
                "toughness": "1",
                "colors": ["W"],
                "color_identity": ["W"],
                "keywords": ["Haste"]
            }),
        ),
        // A creature with a prepare spell (rule 723.3a).
        card(
            603,
            "Synthetic Page // Synthetic Boon",
            "{0}",
            "Creature - Human // Sorcery",
            "This creature enters prepared.\n//\nYou gain 3 life.",
            serde_json::json!({
                "layout": "prepare",
                "colors": ["W"],
                "color_identity": ["W"],
                "card_faces": [
                    {
                        "object": "card_face",
                        "name": "Synthetic Page",
                        "mana_cost": "{0}",
                        "type_line": "Creature - Human",
                        "oracle_text": "This creature enters prepared.",
                        "power": "2",
                        "toughness": "2"
                    },
                    {
                        "object": "card_face",
                        "name": "Synthetic Boon",
                        "mana_cost": "{0}",
                        "type_line": "Sorcery",
                        "oracle_text": "You gain 3 life."
                    }
                ]
            }),
        ),
        // A Room, for unlocking a door on the battlefield (rules 709.5 and 116.2m).
        card(
            606,
            "Synthetic Parlor // Synthetic Vault",
            "{0} // {0}",
            "Enchantment - Room // Enchantment - Room",
            "When you unlock this door, you gain 2 life.
//
When you unlock this door, you gain 1 life and draw a card.",
            serde_json::json!({
                "layout": "split",
                "card_faces": [
                    {
                        "object": "card_face",
                        "name": "Synthetic Parlor",
                        "mana_cost": "{0}",
                        "type_line": "Enchantment - Room",
                        "oracle_text": "When you unlock this door, you gain 2 life."
                    },
                    {
                        "object": "card_face",
                        "name": "Synthetic Vault",
                        "mana_cost": "{0}",
                        "type_line": "Enchantment - Room",
                        "oracle_text": "When you unlock this door, you gain 1 life and draw a card."
                    }
                ]
            }),
        ),
        // An attack trigger that makes the next spell cheaper, for a spell cast face down after it.
        card(
            605,
            "Synthetic Rager",
            "{0}",
            "Creature - Human Berserker",
            "Haste
Whenever Synthetic Rager attacks, the next spell you cast this turn costs {1} less to cast.",
            serde_json::json!({ "power": "3", "toughness": "2", "colors": ["R"], "color_identity": ["R"] }),
        ),
    ]
}
