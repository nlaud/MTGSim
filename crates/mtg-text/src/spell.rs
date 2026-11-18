use crate::error::ParseError;
use crate::mana::parse_mana_cost;
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, SubtypeBatchKind, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::{Color, ManaColor};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::target::{TargetFilter, TargetSpec};
use regex::Regex;
use std::sync::LazyLock;

static RE_ADDITIONAL_COST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"As\s+an\s+additional\s+cost\s+to\s+cast\s+this\s+spell,\s*sacrifice\s+(?:a|an)\s+([^.]+)(?:\.|\z)").unwrap()
});

static RE_DAMAGE_ANY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^~\s*deals\s*(\d+)\s*damage\s*to\s*(any\s*target|target\s*creature\s*or\s*player)\.?$",
    )
    .unwrap()
});

static RE_DAMAGE_PROP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^~\s*deals\s*damage\s*equal\s*to\s*(?:its|that\s*creature's)\s*([a-zA-Z\s]+)\s*to\s*(any\s*target|target\s*creature\s*or\s*player)\.?$").unwrap()
});

static RE_DAMAGE_CREATURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^~\s*deals\s*(\d+)\s*damage\s*to\s*target\s*creature\.?$").unwrap()
});

static RE_DAMAGE_PLAYER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^~\s*deals\s*(\d+)\s*damage\s*to\s*target\s*player\.?$").unwrap()
});

static RE_DRAW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Draw\s*(?:a|(\d+))\s*cards?\.?$").unwrap());

static RE_DRAW_PROP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Draw\s*cards?\s*equal\s*to\s*(?:its|that\s*creature's)\s*([a-zA-Z\s]+)\.?$")
        .unwrap()
});

static RE_GAIN_LIFE_YOU: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^You\s*gain\s*(\d+)\s*life\.?$").unwrap());

static RE_LOSE_LIFE_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Target\s*player\s*loses\s*(\d+)\s*life\.?$").unwrap());

static RE_DESTROY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Destroy\s+(target|each|all)\s+(.+?)\.?$").unwrap());

static RE_EXILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Exile\s+(target|each|all)\s+(.+?)\.?$").unwrap());

static RE_CREATE_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(Its\s*controller)\s*)?[Cc]reates?\s*(?:a|(\d+))\s*(\d+)/(\d+)\s*([A-Za-z]+)\s*([A-Za-z]+)\s*creature\s*tokens?\.?$").unwrap()
});

static RE_PUT_COUNTERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Put\s*(?:a|(\d+))\s*\+1/\+1\s*counters?\s*on\s*(target\s*creature|this\s*creature)(?:\s*for\s*each\s*permanent\s*destroyed\s*this\s*way)?\.?$").unwrap()
});

static RE_COUNTER_SPELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Counter\s*target\s*spell\.?$").unwrap());

static RE_LKI_LIFE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Its\s*controller\s*gains\s*life\s*equal\s*to\s*its\s*([a-zA-Z\s]+)\.?$").unwrap()
});

static RE_PUMP_GRANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(Target\s*creature|Creatures\s*you\s*control)\s*(?:gets?|gains?)\s*(.+?)\s*until\s*end\s*of\s*turn\.?$").unwrap()
});

static RE_ADD_MANA_FIXED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Add\s*((?:\{[WUBRGC0-9]+\})+)\.?$").unwrap());

static RE_ADD_MANA_ANY_COLOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Add\s*one\s*mana\s*of\s*any\s*color\.?$").unwrap());

static RE_ADD_MANA_ANY_ONE_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Add\s*(?:one|(\d+))\s*mana\s*of\s*any\s*one\s*color\.?$").unwrap()
});

static RE_ADD_MANA_CHOICE_COUNTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Add\s*\{([WUBRGC])\}\s*or\s*\{([WUBRGC])\}\s*for\s*each\s*permanent\s*destroyed\s*this\s*way\.?$").unwrap()
});

static RE_ADD_MANA_CHOICE_SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Add\s*\{([WUBRGC])\}\s*or\s*\{([WUBRGC])\}\.?$").unwrap());

/// Parses a mana color letter W, U, B, R, G, C.
pub fn parse_mana_color_char(c: char) -> Option<ManaColor> {
    match c {
        'W' => Some(ManaColor::White),
        'U' => Some(ManaColor::Blue),
        'B' => Some(ManaColor::Black),
        'R' => Some(ManaColor::Red),
        'G' => Some(ManaColor::Green),
        'C' => Some(ManaColor::Colorless),
        _ => None,
    }
}

/// Parses a color name string.
pub fn parse_color_name(s: &str) -> Option<Color> {
    if s.eq_ignore_ascii_case("white") {
        Some(Color::White)
    } else if s.eq_ignore_ascii_case("blue") {
        Some(Color::Blue)
    } else if s.eq_ignore_ascii_case("black") {
        Some(Color::Black)
    } else if s.eq_ignore_ascii_case("red") {
        Some(Color::Red)
    } else if s.eq_ignore_ascii_case("green") {
        Some(Color::Green)
    } else {
        None
    }
}

/// Parses property names.
pub fn parse_obj_property(s: &str) -> Option<ObjProperty> {
    let clean = s.trim().to_lowercase();
    match clean.as_str() {
        "power" => Some(ObjProperty::Power),
        "toughness" => Some(ObjProperty::Toughness),
        "mana value" | "converted mana cost" => Some(ObjProperty::ManaValue),
        "controller" => Some(ObjProperty::Controller),
        "owner" => Some(ObjProperty::Owner),
        "colors" | "color" => Some(ObjProperty::Colors),
        _ => None,
    }
}

/// Parses a filter expression such as "creature", "nonland permanent with mana value 2 or less", etc.
pub fn parse_filter(phrase: &str) -> Option<Filter> {
    let p = phrase.trim().trim_end_matches('.');

    // Check for property comparison, e.g. "... with mana value N or less"
    let re_mv = Regex::new(r"^(.+?)\s+with\s+mana\s+value\s+(\d+)\s+or\s+less$").unwrap();
    if let Some(caps) = re_mv.captures(p) {
        let base = parse_filter(&caps[1])?;
        let val = caps[2].parse::<i64>().ok()?;
        return Some(Filter::And(vec![
            base,
            Filter::PropertyCompare {
                prop: ObjProperty::ManaValue,
                cmp: Cmp::LessOrEqual,
                value: Box::new(Value::Fixed(Qty::from(val))),
            },
        ]));
    }

    let re_power = Regex::new(r"^(.+?)\s+with\s+power\s+(\d+)\s+or\s+greater$").unwrap();
    if let Some(caps) = re_power.captures(p) {
        let base = parse_filter(&caps[1])?;
        let val = caps[2].parse::<i64>().ok()?;
        return Some(Filter::And(vec![
            base,
            Filter::PropertyCompare {
                prop: ObjProperty::Power,
                cmp: Cmp::GreaterOrEqual,
                value: Box::new(Value::Fixed(Qty::from(val))),
            },
        ]));
    }

    if p.eq_ignore_ascii_case("permanent") || p.eq_ignore_ascii_case("permanents") {
        Some(Filter::And(vec![]))
    } else if p.eq_ignore_ascii_case("creature") || p.eq_ignore_ascii_case("creatures") {
        Some(Filter::HasType(CardType::Creature))
    } else if p.eq_ignore_ascii_case("nonland permanent")
        || p.eq_ignore_ascii_case("nonland permanents")
    {
        Some(Filter::Not(Box::new(Filter::HasType(CardType::Land))))
    } else if p.eq_ignore_ascii_case("non-outlaw creature")
        || p.eq_ignore_ascii_case("nonoutlaw creature")
        || p.eq_ignore_ascii_case("non-outlaw creatures")
    {
        Some(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(Box::new(Filter::SubtypeBatch(SubtypeBatchKind::Outlaw))),
        ]))
    } else if p.eq_ignore_ascii_case("artifact or enchantment")
        || p.eq_ignore_ascii_case("artifacts and enchantments")
        || p.eq_ignore_ascii_case("artifacts or enchantments")
    {
        Some(Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
        ]))
    } else if p.eq_ignore_ascii_case("creature an opponent controls")
        || p.eq_ignore_ascii_case("creatures an opponent controls")
    {
        Some(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Controller(TargetController::Opponent),
        ]))
    } else {
        None
    }
}

/// Parses a comma-separated list of evergreen keywords on a permanent.
pub fn parse_keyword_line(line: &str) -> Option<Vec<KeywordId>> {
    let mut kws = Vec::new();
    for part in line.split([',', '.']) {
        let clean = part.trim();
        if clean.is_empty() {
            continue;
        }
        if let Some(kw) = KeywordId::from_name(clean) {
            kws.push(kw);
        } else {
            return None;
        }
    }
    if kws.is_empty() { None } else { Some(kws) }
}

/// Parses a cost component such as "{T}", "Sacrifice this artifact", "Sacrifice a creature", etc.
pub fn parse_cost(cost_str: &str, card_name: &str) -> Option<Cost> {
    let s = cost_str.trim();
    if s == "{T}" {
        return Some(Cost::Tap);
    }
    if s.eq_ignore_ascii_case("sacrifice this artifact")
        || s.eq_ignore_ascii_case("sacrifice this permanent")
        || s.eq_ignore_ascii_case("sacrifice this creature")
        || s.eq_ignore_ascii_case("sacrifice ~")
        || (!card_name.is_empty() && s.eq_ignore_ascii_case(&format!("sacrifice {card_name}")))
    {
        return Some(Cost::SacrificeSelf);
    }

    let re_sac = Regex::new(r"^[Ss]acrifice\s+(?:a|an)\s+(.+)$").unwrap();
    if let Some(filter) = re_sac.captures(s).and_then(|caps| parse_filter(&caps[1])) {
        return Some(Cost::Sacrifice {
            filter,
            count: Value::Fixed(Qty::ONE),
        });
    }

    let re_life = Regex::new(r"^[Pp]ay\s+(\d+)\s+life$").unwrap();
    if let Some(caps) = re_life.captures(s) {
        let amt = caps[1].parse::<i64>().ok()?;
        return Some(Cost::PayLife(Value::Fixed(Qty::from(amt))));
    }

    if let Ok(Some(mana_cost)) = parse_mana_cost(s) {
        return Some(Cost::Mana(mana_cost));
    }

    None
}

/// Parses a sentence into a spell effect.
pub fn parse_sentence(sentence: &str) -> Result<Option<Effect>, ParseError> {
    let s = sentence.trim();
    if s.is_empty() {
        return Ok(None);
    }

    // 1. Damage
    if let Some(caps) = RE_DAMAGE_ANY.captures(s) {
        let amount = caps[1].parse::<i64>().unwrap();
        return Ok(Some(Effect::DealDamage {
            target: TargetSpec::single(TargetFilter::AnyTarget),
            amount: Value::Fixed(Qty::from(amount)),
        }));
    }

    if let Some(caps) = RE_DAMAGE_PROP.captures(s) {
        let prop =
            parse_obj_property(&caps[1]).ok_or_else(|| ParseError::Unparsed(s.to_string()))?;
        return Ok(Some(Effect::DealDamage {
            target: TargetSpec::single(TargetFilter::AnyTarget),
            amount: Value::Property {
                of: ObjRef::Target(0),
                prop,
            },
        }));
    }

    if let Some(caps) = RE_DAMAGE_CREATURE.captures(s) {
        let amount = caps[1].parse::<i64>().unwrap();
        return Ok(Some(Effect::DealDamage {
            target: TargetSpec::single(TargetFilter::Permanent(Filter::HasType(
                CardType::Creature,
            ))),
            amount: Value::Fixed(Qty::from(amount)),
        }));
    }

    if let Some(caps) = RE_DAMAGE_PLAYER.captures(s) {
        let amount = caps[1].parse::<i64>().unwrap();
        return Ok(Some(Effect::DealDamage {
            target: TargetSpec::single(TargetFilter::Player),
            amount: Value::Fixed(Qty::from(amount)),
        }));
    }

    // 2. Draw
    if let Some(caps) = RE_DRAW.captures(s) {
        let count = caps
            .get(1)
            .map_or(1, |m| m.as_str().parse::<i64>().unwrap_or(1));
        return Ok(Some(Effect::Draw {
            count: Value::Fixed(Qty::from(count)),
            player: PlayerRef::You,
        }));
    }

    if let Some(caps) = RE_DRAW_PROP.captures(s) {
        let prop =
            parse_obj_property(&caps[1]).ok_or_else(|| ParseError::Unparsed(s.to_string()))?;
        return Ok(Some(Effect::Draw {
            count: Value::Property {
                of: ObjRef::Result(0),
                prop,
            },
            player: PlayerRef::You,
        }));
    }

    // 3. Life
    if let Some(caps) = RE_GAIN_LIFE_YOU.captures(s) {
        let amount = caps[1].parse::<i64>().unwrap();
        return Ok(Some(Effect::GainLife {
            amount: Value::Fixed(Qty::from(amount)),
            player: PlayerRef::You,
        }));
    }

    if let Some(caps) = RE_LOSE_LIFE_TARGET.captures(s) {
        let amount = caps[1].parse::<i64>().unwrap();
        return Ok(Some(Effect::LoseLife {
            amount: Value::Fixed(Qty::from(amount)),
            player: PlayerRef::TargetPlayer(0),
        }));
    }

    if let Some(caps) = RE_LKI_LIFE.captures(s) {
        let prop =
            parse_obj_property(&caps[1]).ok_or_else(|| ParseError::Unparsed(s.to_string()))?;
        return Ok(Some(Effect::GainLife {
            amount: Value::Property {
                of: ObjRef::Target(0),
                prop,
            },
            player: PlayerRef::Controller(ObjRef::Target(0)),
        }));
    }

    // 4. Destroy
    if let Some(caps) = RE_DESTROY.captures(s) {
        let mode = &caps[1];
        let filter_str = &caps[2];
        if let Some(filter) = parse_filter(filter_str) {
            let affected = if mode.eq_ignore_ascii_case("target") {
                Affected::Target(TargetSpec::single(TargetFilter::Permanent(filter)))
            } else {
                Affected::Filtered(filter)
            };
            return Ok(Some(Effect::Destroy { target: affected }));
        } else {
            return Err(ParseError::Unparsed(s.to_string()));
        }
    }

    // 5. Exile
    if let Some(caps) = RE_EXILE.captures(s) {
        let mode = &caps[1];
        let filter_str = &caps[2];
        if let Some(filter) = parse_filter(filter_str) {
            let affected = if mode.eq_ignore_ascii_case("target") {
                Affected::Target(TargetSpec::single(TargetFilter::Permanent(filter)))
            } else {
                Affected::Filtered(filter)
            };
            return Ok(Some(Effect::Exile { target: affected }));
        } else {
            return Err(ParseError::Unparsed(s.to_string()));
        }
    }

    // 6. Tokens
    if let Some(caps) = RE_CREATE_TOKEN.captures(s) {
        let player = if caps.get(1).is_some() {
            PlayerRef::Controller(ObjRef::Target(0))
        } else {
            PlayerRef::You
        };
        let count = caps
            .get(2)
            .map_or(1, |m| m.as_str().parse::<i64>().unwrap_or(1));
        let power = caps[3].parse::<i32>().unwrap();
        let toughness = caps[4].parse::<i32>().unwrap();
        let color_str = &caps[5];
        let subtype = &caps[6];

        let colors = if let Some(col) = parse_color_name(color_str) {
            vec![col]
        } else if color_str.eq_ignore_ascii_case("colorless") {
            vec![]
        } else {
            return Err(ParseError::Unparsed(s.to_string()));
        };

        return Ok(Some(Effect::CreateToken {
            count: Value::Fixed(Qty::from(count)),
            power,
            toughness,
            colors,
            subtypes: vec![subtype.to_string()],
            player,
        }));
    }

    // 7. Put counters
    if let Some(caps) = RE_PUT_COUNTERS.captures(s) {
        let is_counted_way = s.contains("for each permanent destroyed this way");
        let count = if is_counted_way {
            Value::Count(ObjRef::Result(0))
        } else {
            let amt = caps
                .get(1)
                .map_or(1, |m| m.as_str().parse::<i64>().unwrap_or(1));
            Value::Fixed(Qty::from(amt))
        };
        let target =
            TargetSpec::single(TargetFilter::Permanent(Filter::HasType(CardType::Creature)));
        return Ok(Some(Effect::PutCounters {
            target,
            counter: CounterKind::P1P1,
            count,
        }));
    }

    // 8. Counter spell
    if RE_COUNTER_SPELL.is_match(s) {
        return Ok(Some(Effect::CounterSpell {
            target: TargetSpec::single(TargetFilter::Spell),
        }));
    }

    // 9. Continuous pump & grant
    if let Some(caps) = RE_PUMP_GRANT.captures(s) {
        let subject_str = &caps[1];
        let body = &caps[2].trim();

        let affected = if subject_str.eq_ignore_ascii_case("target creature") {
            Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                Filter::HasType(CardType::Creature),
            )))
        } else if subject_str.eq_ignore_ascii_case("creatures you control") {
            Affected::Filtered(Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Controller(TargetController::You),
            ]))
        } else {
            return Err(ParseError::Unparsed(s.to_string()));
        };

        let mut power_mod = 0;
        let mut toughness_mod = 0;
        let mut keywords = Vec::new();

        let re_pump = Regex::new(r"^([+-]?\d+)/([+-]?\d+)(?:\s+and\s+gains?\s+(.+))?$").unwrap();
        if let Some(pump_caps) = re_pump.captures(body) {
            power_mod = pump_caps[1]
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(s.to_string()))?;
            toughness_mod = pump_caps[2]
                .parse::<i32>()
                .map_err(|_| ParseError::Unparsed(s.to_string()))?;
            if let Some(kw_str) = pump_caps.get(3) {
                for kw_part in kw_str.as_str().split(" and ") {
                    if let Some(kw) = KeywordId::from_name(kw_part.trim()) {
                        keywords.push(kw);
                    } else {
                        return Err(ParseError::Unparsed(s.to_string()));
                    }
                }
            }
        } else {
            let kw_cleaned = body
                .trim_start_matches("gains ")
                .trim_start_matches("gain ");
            for kw_part in kw_cleaned.split(" and ") {
                if let Some(kw) = KeywordId::from_name(kw_part.trim()) {
                    keywords.push(kw);
                } else {
                    return Err(ParseError::Unparsed(s.to_string()));
                }
            }
            if keywords.is_empty() {
                return Err(ParseError::Unparsed(s.to_string()));
            }
        }

        return Ok(Some(Effect::ContinuousMod {
            affected,
            power_mod,
            toughness_mod,
            keywords,
        }));
    }

    // 10. Mana production
    if let Some(caps) = RE_ADD_MANA_CHOICE_COUNTED.captures(s) {
        let c1 = parse_mana_color_char(caps[1].chars().next().unwrap()).unwrap();
        let c2 = parse_mana_color_char(caps[2].chars().next().unwrap()).unwrap();
        return Ok(Some(Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::Choice {
                options: vec![c1, c2],
                amount: Value::Count(ObjRef::Result(0)),
            },
        }));
    }

    if let Some(caps) = RE_ADD_MANA_CHOICE_SINGLE.captures(s) {
        let c1 = parse_mana_color_char(caps[1].chars().next().unwrap()).unwrap();
        let c2 = parse_mana_color_char(caps[2].chars().next().unwrap()).unwrap();
        return Ok(Some(Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::Choice {
                options: vec![c1, c2],
                amount: Value::Fixed(Qty::ONE),
            },
        }));
    }

    if RE_ADD_MANA_ANY_COLOR.is_match(s) {
        return Ok(Some(Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::AnyColor {
                amount: Value::Fixed(Qty::ONE),
            },
        }));
    }

    if let Some(caps) = RE_ADD_MANA_ANY_ONE_COLOR.captures(s) {
        let count = caps
            .get(1)
            .map_or(1, |m| m.as_str().parse::<i64>().unwrap_or(1));
        return Ok(Some(Effect::AddMana {
            player: PlayerRef::You,
            mana: ManaProduction::AnyOneColor {
                amount: Value::Fixed(Qty::from(count)),
            },
        }));
    }

    if let Some(caps) = RE_ADD_MANA_FIXED.captures(s) {
        let cost_str = &caps[1];
        if let Ok(Some(cost)) = parse_mana_cost(cost_str) {
            return Ok(Some(Effect::AddMana {
                player: PlayerRef::You,
                mana: ManaProduction::Fixed(cost),
            }));
        }
    }

    Err(ParseError::Unparsed(s.to_string()))
}

/// Parses an entire line, handling additional costs, activated abilities, keyword lines, or spell sentences.
pub fn parse_oracle_line(
    line: &str,
    card_name: &str,
    additional_costs: &mut Vec<Cost>,
) -> Result<Option<Ability>, ParseError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    // 1. Additional cost: "As an additional cost to cast this spell, sacrifice a creature."
    let mut rest_line = trimmed;
    if let Some(caps) = RE_ADDITIONAL_COST.captures(trimmed) {
        let full_match = caps.get(0).unwrap();
        let filter_str = &caps[1];
        if let Some(filter) = parse_filter(filter_str) {
            additional_costs.push(Cost::Sacrifice {
                filter,
                count: Value::Fixed(Qty::ONE),
            });
            rest_line = trimmed[full_match.end()..].trim();
            if rest_line.is_empty() {
                return Ok(None);
            }
        } else {
            return Err(ParseError::Unparsed(trimmed.to_string()));
        }
    }

    // 2. Activated ability: "<COSTS>: <EFFECTS>."
    if let Some((cost_part, effect_part)) = rest_line.split_once(':') {
        let mut costs = Vec::new();
        for c in cost_part.split(',') {
            if let Some(cost) = parse_cost(c, card_name) {
                costs.push(cost);
            } else {
                return Err(ParseError::Unparsed(format!("Unrecognized cost: '{c}'")));
            }
        }

        let mut effects = Vec::new();
        for sentence in effect_part.split('.') {
            let s = sentence.trim();
            if s.is_empty() {
                continue;
            }
            let full_sentence = format!("{s}.");
            if let Some(eff) = parse_sentence(&full_sentence)? {
                effects.push(eff);
            }
        }

        let is_mana_ability = effects.iter().all(|e| e.target_spec().is_none())
            && effects.iter().any(|e| matches!(e, Effect::AddMana { .. }));

        return Ok(Some(Ability::Activated {
            costs,
            effects,
            is_mana_ability,
        }));
    }

    // 3. Keyword line on permanent: "Flying, first strike"
    if let Some(kws) = parse_keyword_line(rest_line) {
        // Return first or wrap
        // We'll collect all keyword abilities in parse_card
        return Ok(Some(Ability::Keyword(kws[0])));
    }

    // 4. Spell sentences
    let mut normalized = rest_line.to_string();
    if !card_name.is_empty() {
        normalized = normalized.replace(card_name, "~");
    }

    let mut effects = Vec::new();
    for sentence in normalized.split('.') {
        let s = sentence.trim();
        if s.is_empty() {
            continue;
        }
        let full_sentence = format!("{s}.");
        if let Some(eff) = parse_sentence(&full_sentence)? {
            effects.push(eff);
        }
    }

    if effects.is_empty() {
        Err(ParseError::Unparsed(rest_line.to_string()))
    } else {
        Ok(Some(Ability::Spell(effects)))
    }
}
