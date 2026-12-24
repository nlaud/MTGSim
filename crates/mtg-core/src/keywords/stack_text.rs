use mtg_ir::Ability;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::TriggeredAbility;
use std::sync::LazyLock;

const COUNTED_UP_TO: u64 = 20;

pub(crate) fn of_printed(printed: &Ability, line: &str, wanted: &Ability) -> Option<String> {
    let (Ability::KeywordWith(keyword), Ability::Triggered(trigger)) = (printed, wanted) else {
        return None;
    };
    let nth = super::triggered_abilities(printed).position(|own| *own == *trigger)?;
    Some(format!(
        "{}: {}",
        label(keyword, line),
        meaning(keyword, nth)?
    ))
}

pub(crate) fn of_ward<'a>(
    cost: &[Cost],
    printed: impl Iterator<Item = (&'a Ability, &'a String)>,
) -> String {
    let ward = KeywordAbility {
        kind: KeywordId::Ward,
        quality: None,
        value: None,
        cost: cost.to_vec(),
    };
    let line = printed
        .filter(|(ability, _)| {
            matches!(ability, Ability::KeywordWith(own) if own.kind == ward.kind && own.cost == cost)
        })
        .map(|(_, line)| line.as_str())
        .next()
        .unwrap_or_default();
    format!(
        "{}: counter the spell or ability unless its controller pays.",
        label(&ward, line)
    )
}

pub(crate) fn of_unprinted(trigger: &TriggeredAbility) -> Option<String> {
    static KNOWN: LazyLock<Vec<(TriggeredAbility, String)>> = LazyLock::new(known_triggers);
    let mut same = KNOWN.iter().filter(|(known, _)| known == trigger);
    let (_, text) = same.next()?;
    same.next().is_none().then(|| text.clone())
}

pub(crate) fn of_a_cast(trigger: &TriggeredAbility) -> Option<String> {
    let [effect] = trigger.effects.as_slice() else {
        return None;
    };
    let cast = mtg_text::audit::render_effect(effect);
    match effect {
        Effect::CastForMadness { .. } => Some(format!(
            "Madness: you may {cast}. If you don't, it goes to your graveyard."
        )),
        Effect::CastForMiracle { .. } => Some(format!("Miracle: you may {cast}.")),
        _ => None,
    }
}

fn known_triggers() -> Vec<(TriggeredAbility, String)> {
    let counted = (1..=COUNTED_UP_TO).map(|n| Some(Value::Fixed(crate::qty::Qty::from(n))));
    let values: Vec<Option<Value>> = std::iter::once(None).chain(counted).collect();
    let mut known: Vec<(TriggeredAbility, String)> = Vec::new();
    for &kind in KeywordId::ALL {
        for value in &values {
            let keyword = Ability::KeywordWith(KeywordAbility {
                kind,
                quality: None,
                value: value.clone(),
                cost: Vec::new(),
            });
            let triggers: Vec<_> = super::triggered_abilities(&keyword)
                .map(std::borrow::Cow::into_owned)
                .collect();
            let of_kind = known.iter().any(|(trigger, _)| triggers.contains(trigger));
            if of_kind && value.is_some() {
                continue;
            }
            for trigger in triggers {
                let wanted = Ability::Triggered(trigger.clone());
                if let Some(text) = of_printed(&keyword, "", &wanted) {
                    known.push((trigger, text));
                }
            }
        }
    }
    known
}

fn label(keyword: &KeywordAbility, line: &str) -> String {
    let line = line.trim_end_matches('.');
    if line.is_empty() || line.contains([':', '.', ',']) {
        return label_of(keyword);
    }
    line.to_string()
}

fn label_of(keyword: &KeywordAbility) -> String {
    let only_mana = keyword
        .cost
        .iter()
        .all(|cost| matches!(cost, Cost::Mana(_)));
    let words = if only_mana {
        mtg_text::audit::render_keyword_ability(keyword)
    } else {
        let free = KeywordAbility {
            cost: Vec::new(),
            ..keyword.clone()
        };
        let name = mtg_text::audit::render_keyword_ability(&free);
        format!("{name} - {}", mtg_text::audit::render_costs(&keyword.cost))
    };
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn some(count: &str, thing: &str) -> String {
    match count {
        "1" => format!("a {thing}"),
        _ => format!("{} {thing}s", in_words(count)),
    }
}

fn in_words(count: &str) -> &str {
    const WORDS: [&str; 9] = [
        "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    count
        .parse::<usize>()
        .ok()
        .and_then(|n| WORDS.get(n.checked_sub(2)?))
        .copied()
        .unwrap_or(count)
}

fn red_mana(count: &str) -> String {
    match count.parse::<usize>() {
        Ok(n @ 1..=5) => "{R}".repeat(n),
        _ => format!("{count} {{R}}"),
    }
}

fn meaning(keyword: &KeywordAbility, nth: usize) -> Option<String> {
    let n = match &keyword.value {
        None => "1".to_string(),
        Some(Value::Fixed(count)) => count.to_string(),
        Some(_) => "X".to_string(),
    };
    let own_counter = || "put a +1/+1 counter on this creature.".to_string();
    let text = match keyword.kind {
        KeywordId::Flanking => "the blocking creature gets -1/-1 until end of turn.",
        KeywordId::Provoke => {
            "you may untap the target creature. It must block this creature if able."
        }
        KeywordId::Haunt => "exile this card. It haunts the target creature.",
        KeywordId::Storm => "copy the spell for each other spell cast before it this turn.",
        KeywordId::Replicate => "copy the spell for each time its replicate cost was paid.",
        KeywordId::Conspire => "copy the spell. You may choose new targets for the copy.",
        KeywordId::Casualty => "make a copy of the spell.",
        KeywordId::Cascade => {
            "exile cards from your library until you find a cheaper nonland card. You may cast it for free."
        }
        KeywordId::Evoke => "sacrifice this creature.",
        KeywordId::Gravestorm => {
            "copy the spell for each permanent that went to a graveyard this turn."
        }
        KeywordId::Modular => "you may move its +1/+1 counters to the target artifact creature.",
        KeywordId::Graft => {
            "you may move a +1/+1 counter from this creature to the one that entered."
        }
        KeywordId::Rampage => {
            return Some(format!(
                "this creature gets +{n}/+{n} until end of turn for each blocker beyond the first."
            ));
        }
        KeywordId::Bushido => {
            return Some(format!("this creature gets +{n}/+{n} until end of turn."));
        }
        KeywordId::Frenzy => {
            return Some(format!("this creature gets +{n}/+0 until end of turn."));
        }
        KeywordId::Soulshift => "you may return the target Spirit card to your hand.",
        KeywordId::Poisonous => {
            return Some(format!(
                "the damaged player gets {}.",
                some(&n, "poison counter")
            ));
        }
        KeywordId::CumulativeUpkeep => {
            "add an age counter, then pay for each one or sacrifice this permanent."
        }
        KeywordId::Echo => "pay the echo cost or sacrifice this permanent.",
        KeywordId::Recover => "pay the recover cost to return this card to your hand, or exile it.",
        KeywordId::Fading => {
            "remove a fade counter from this permanent. If you can't, sacrifice it."
        }
        KeywordId::Impending => "remove a time counter from this permanent.",
        KeywordId::Evolve | KeywordId::Dethrone | KeywordId::Training | KeywordId::Increment => {
            return Some(own_counter());
        }
        KeywordId::Extort => {
            "you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much."
        }
        KeywordId::Prowess => "this creature gets +1/+1 until end of turn.",
        KeywordId::Exploit => "you may sacrifice a creature.",
        KeywordId::Renown => {
            return Some(format!(
                "put {} on this creature. It becomes renowned.",
                some(&n, "+1/+1 counter")
            ));
        }
        KeywordId::Ingest => "the damaged player exiles the top card of their library.",
        KeywordId::Myriad => {
            "for each other opponent, you may create a copy of this creature that attacks them."
        }
        KeywordId::Melee => {
            "this creature gets +1/+1 until end of turn for each opponent you attacked this combat."
        }
        KeywordId::Ripple => {
            return Some(format!(
                "you may reveal {} of your library and cast those with the same name for free.",
                match n.as_str() {
                    "1" => "the top card".to_string(),
                    _ => format!("the top {} cards", in_words(&n)),
                }
            ));
        }
        KeywordId::Hideaway => {
            return Some(format!(
                "look at the top {} cards of your library and exile one of them face down.",
                in_words(&n)
            ));
        }
        KeywordId::Persist => "return this card to the battlefield with a -1/-1 counter on it.",
        KeywordId::Undying => "return this card to the battlefield with a +1/+1 counter on it.",
        KeywordId::Exalted => "the attacking creature gets +1/+1 until end of turn.",
        KeywordId::Annihilator => {
            return Some(format!(
                "the defending player sacrifices {}.",
                some(&n, "permanent")
            ));
        }
        KeywordId::BattleCry => "each other attacking creature gets +1/+0 until end of turn.",
        KeywordId::Fabricate => {
            return Some(format!(
                "put {} on this creature or create {}.",
                some(&n, "+1/+1 counter"),
                some(&n, "1/1 Servo token")
            ));
        }
        KeywordId::Afflict => return Some(format!("the defending player loses {n} life.")),
        KeywordId::Afterlife => {
            return Some(format!(
                "create {} with flying.",
                some(&n, "1/1 white and black Spirit token")
            ));
        }
        KeywordId::Mentor => {
            "put a +1/+1 counter on the target attacking creature with less power."
        }
        KeywordId::Demonstrate => {
            "you may copy the spell. If you do, choose an opponent to copy it too."
        }
        KeywordId::LivingWeapon => {
            "create a 0/0 black Phyrexian Germ token and attach this Equipment to it."
        }
        KeywordId::ForMirrodin => "create a 2/2 red Rebel token and attach this Equipment to it.",
        KeywordId::JobSelect => "create a 1/1 Hero token and attach this Equipment to it.",
        KeywordId::Decayed => "sacrifice this creature at end of combat.",
        KeywordId::Ravenous => "draw a card.",
        KeywordId::Squad => "create a copy of this creature for each time the cost was paid.",
        KeywordId::Offspring => "create a 1/1 copy of this creature.",
        KeywordId::Mobilize => {
            return Some(format!(
                "create {}, tapped and attacking. Sacrifice at the next end step.",
                some(&n, "1/1 red Warrior token")
            ));
        }
        KeywordId::Firebending => {
            return Some(format!(
                "add {}. The mana lasts until end of combat.",
                red_mana(&n)
            ));
        }
        KeywordId::Champion if nth == 0 => {
            "exile another permanent of that kind you control or sacrifice this one."
        }
        KeywordId::Champion => "return the exiled card to the battlefield.",
        KeywordId::Partner => "the target player may search their library for the partner.",
        KeywordId::Suspend if nth == 0 => "remove a time counter from this card.",
        KeywordId::Suspend => "cast this card for free.",
        KeywordId::Vanishing if nth == 0 => "remove a time counter from this permanent.",
        KeywordId::Vanishing => "sacrifice this permanent.",
        KeywordId::Soulbond if nth == 0 => "you may pair this creature with another creature.",
        KeywordId::Soulbond => "you may pair this creature with the one that entered.",
        _ => return None,
    };
    Some(text.to_string())
}

pub(crate) fn explained(line: String) -> String {
    if line.contains([':', '.', ',']) {
        return line;
    }
    let words = line.to_lowercase();
    let meaning = match words.split_whitespace().next().unwrap_or_default() {
        "backup" => {
            "put the +1/+1 counters on the target. Another creature also gains the abilities listed below."
        }
        "station" => {
            "put charge counters on this permanent, as many as the power of the creature that was tapped."
        }
        "saddle" => "this Mount is saddled until the end of the turn.",
        "crew" => "this Vehicle becomes a creature until the end of the turn.",
        "gift" => "the opponent you chose gets it.",
        _ => return line,
    };
    format!("{line}: {meaning}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keywords::triggered_abilities;

    fn keyword(kind: KeywordId, value: Option<u64>) -> Ability {
        Ability::KeywordWith(KeywordAbility {
            kind,
            quality: None,
            value: value.map(|n| Value::Fixed(crate::qty::Qty::from(n))),
            cost: Vec::new(),
        })
    }

    fn trigger_of(printed: &Ability) -> TriggeredAbility {
        triggered_abilities(printed)
            .next()
            .expect("a trigger")
            .into_owned()
    }

    #[test]
    fn every_trigger_of_a_keyword_says_what_it_does() {
        for &kind in KeywordId::ALL {
            let printed = keyword(kind, Some(2));
            for trigger in triggered_abilities(&printed) {
                let wanted = Ability::Triggered(trigger.into_owned());
                let text = of_printed(&printed, "", &wanted);
                assert!(
                    text.is_some(),
                    "{} has no text for its trigger",
                    kind.name()
                );
            }
        }
    }

    #[test]
    fn a_trigger_that_the_game_makes_says_what_it_does() {
        use crate::keywords::{madness, miracle, myriad, rebound, unearth};
        for (trigger, label) in [
            (madness::trigger(Vec::new()), "Madness: "),
            (miracle::trigger(Vec::new()), "Miracle: "),
            (rebound::cast_it_next_upkeep(), "Rebound: "),
            (myriad::exile_at_end_of_combat(), "Myriad: "),
            (unearth::exile_at_the_end_step(), "Unearth: "),
        ] {
            let text = crate::keywords::unprinted_trigger_text(&Ability::Triggered(trigger));
            assert!(text.is_some_and(|text| text.starts_with(label)), "{label}");
        }
    }

    #[test]
    fn the_printed_line_is_the_label() {
        let printed = keyword(KeywordId::Casualty, Some(2));
        let wanted = Ability::Triggered(trigger_of(&printed));
        assert_eq!(
            of_printed(&printed, "Casualty 2", &wanted).as_deref(),
            Some("Casualty 2: make a copy of the spell.")
        );
    }

    #[test]
    fn a_trigger_nobody_prints_is_known_by_its_shape() {
        let text = |kind, value| of_unprinted(&trigger_of(&keyword(kind, value)));
        assert_eq!(
            text(KeywordId::Prowess, None).as_deref(),
            Some("Prowess: this creature gets +1/+1 until end of turn.")
        );
        assert_eq!(
            text(KeywordId::Afflict, Some(3)).as_deref(),
            Some("Afflict 3: the defending player loses 3 life.")
        );
        assert_eq!(text(KeywordId::Conspire, None), None);
    }

    #[test]
    fn counts_and_mana_read_like_a_card() {
        let text = |kind, value| {
            let printed = keyword(kind, Some(value));
            let wanted = Ability::Triggered(trigger_of(&printed));
            of_printed(&printed, "", &wanted).expect("a text")
        };
        assert_eq!(
            text(KeywordId::Afterlife, 2),
            "Afterlife 2: create two 1/1 white and black Spirit tokens with flying."
        );
        assert_eq!(
            text(KeywordId::Afterlife, 11),
            "Afterlife 11: create 11 1/1 white and black Spirit tokens with flying."
        );
        assert_eq!(
            text(KeywordId::Firebending, 2),
            "Firebending 2: add {R}{R}. The mana lasts until end of combat."
        );
    }

    #[test]
    fn a_dash_parts_the_label_from_a_cost_that_is_no_mana() {
        let echo = |cost| {
            Ability::KeywordWith(KeywordAbility {
                kind: KeywordId::Echo,
                quality: None,
                value: None,
                cost,
            })
        };
        let life = echo(vec![Cost::PayLife(Value::Fixed(crate::qty::Qty::ONE))]);
        let wanted = Ability::Triggered(trigger_of(&life));
        let meaning = "pay the echo cost or sacrifice this permanent.";
        assert_eq!(
            of_printed(&life, "", &wanted),
            Some(format!("Echo - pay 1 life: {meaning}"))
        );
        assert_eq!(
            of_printed(&life, "Echo-Pay 1 life.", &wanted),
            Some(format!("Echo-Pay 1 life: {meaning}"))
        );
    }

    #[test]
    fn a_sentence_and_other_keywords_stay_as_they_are() {
        for text in ["Backup your files.", "Flying", ""] {
            assert_eq!(explained(text.to_string()), text);
        }
    }
}
