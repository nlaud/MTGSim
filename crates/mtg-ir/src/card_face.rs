use crate::ability::Ability;
use crate::card_type::{CardType, SuperType};
use crate::cost::Cost;
use crate::effect::Effect;
use crate::keyword::KeywordId;
use crate::mana::ManaCost;
use crate::mana_production::ManaProduction;
use crate::obj_ref::PlayerRef;
use crate::target::TargetSpec;
use serde::{Deserialize, Serialize};

/// Characteristics of a card face (rule 201).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardFace {
    pub name: String,
    pub mana_cost: Option<ManaCost>,
    pub additional_costs: Vec<Cost>,
    #[serde(default)]
    pub alternative_costs: Vec<Cost>,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub defense: Option<i32>,
    #[serde(default)]
    pub enchant_filter: Option<crate::filter::Filter>,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    /// The line of rules text each ability came from, one per ability (empty when unknown).
    #[serde(default)]
    pub ability_texts: Vec<String>,
    /// The rooms of a dungeon card, topmost first (rule 309.4). Empty for any other card.
    #[serde(default)]
    pub rooms: Vec<DungeonRoom>,
}

/// A room of a dungeon card (rule 309.4): its name, the rooms its arrows point to and the
/// effects of its room ability.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DungeonRoom {
    pub name: String,
    pub exits: Vec<usize>,
    pub effects: Vec<Effect>,
    /// The words of the room's ability, as the card prints them.
    #[serde(default)]
    pub text: String,
}

impl CardFace {
    pub fn inert(name: &str) -> Self {
        Self::inert_typed(
            name,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            None,
        )
    }

    /// Creates an inert fallback face that preserves what the type line and card frame say:
    /// card types, supertypes, subtypes, mana cost, power, toughness, loyalty, and defense.
    /// Basic land types receive their intrinsic mana ability under rule 305.6.
    #[allow(clippy::too_many_arguments)]
    pub fn inert_typed(
        name: &str,
        mana_cost: Option<ManaCost>,
        card_types: Vec<CardType>,
        supertypes: Vec<SuperType>,
        subtypes: Vec<String>,
        power: Option<i32>,
        toughness: Option<i32>,
        loyalty: Option<i32>,
        defense: Option<i32>,
    ) -> Self {
        let mut abilities = Vec::new();

        // Basic land intrinsic mana ability (rule 305.6)
        if card_types.contains(&CardType::Land) {
            for sub in &subtypes {
                let lower = sub.to_lowercase();
                let produced = if lower.ends_with("plains") {
                    Some(ManaCost {
                        white: 1,
                        ..Default::default()
                    })
                } else if lower.ends_with("island") {
                    Some(ManaCost {
                        blue: 1,
                        ..Default::default()
                    })
                } else if lower.ends_with("swamp") {
                    Some(ManaCost {
                        black: 1,
                        ..Default::default()
                    })
                } else if lower.ends_with("mountain") {
                    Some(ManaCost {
                        red: 1,
                        ..Default::default()
                    })
                } else if lower.ends_with("forest") {
                    Some(ManaCost {
                        green: 1,
                        ..Default::default()
                    })
                } else {
                    None
                };

                if let Some(cost) = produced {
                    abilities.push(Ability::Activated {
                        costs: vec![Cost::Tap],
                        effects: vec![Effect::AddMana {
                            player: PlayerRef::You,
                            mana: ManaProduction::Fixed(cost),
                        }],
                        is_mana_ability: true,
                        restrictions: Vec::new(),
                    });
                }
            }
        }

        Self {
            name: name.to_string(),
            mana_cost,
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types,
            supertypes,
            subtypes,
            power,
            toughness,
            loyalty,
            defense,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities,
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        }
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }

    pub fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }

    pub fn is_instant(&self) -> bool {
        self.card_types.contains(&CardType::Instant)
    }

    pub fn is_sorcery(&self) -> bool {
        self.card_types.contains(&CardType::Sorcery)
    }

    pub fn is_permanent(&self) -> bool {
        self.is_land()
            || self.is_creature()
            || self.card_types.contains(&CardType::Artifact)
            || self.card_types.contains(&CardType::Enchantment)
            || self.card_types.contains(&CardType::Planeswalker)
            || self.card_types.contains(&CardType::Battle)
    }

    pub fn has_flash(&self) -> bool {
        self.keywords.contains(&KeywordId::Flash)
    }

    pub fn colors(&self) -> Vec<crate::mana::Color> {
        let mut colors = self
            .mana_cost
            .as_ref()
            .map(|mc| mc.colors())
            .unwrap_or_default();
        for ab in &self.abilities {
            if let Ability::ColorIndicator(ind) = ab {
                for &c in ind {
                    if !colors.contains(&c) {
                        colors.push(c);
                    }
                }
            }
        }
        colors
    }

    /// Whether this face has a static ability choosing a color before the game begins (rule 903.4b).
    pub fn has_pregame_color_choice(&self) -> bool {
        self.abilities.iter().any(|ab| {
            matches!(
                ab,
                Ability::Static(sa)
                    if sa.modifications
                        .iter()
                        .any(|m| matches!(m, crate::continuous::ContinuousModification::ChooseColorBeforeGame))
            )
        })
    }

    /// Colors in this face's color identity (rules 903.4 and 903.4c): mana symbols in its mana cost
    /// and non-reminder rules text, plus characteristic-defining color abilities.
    pub fn color_identity(&self) -> Vec<crate::mana::Color> {
        use crate::continuous::ContinuousModification;
        use crate::filter::Filter;
        use crate::mana::Color;

        let mut cols = self.colors();
        let mut add = |c: Color| {
            if !cols.contains(&c) {
                cols.push(c);
            }
        };

        let is_basic = self.supertypes.contains(&SuperType::Basic);
        let add_from_mana = |cols_fn: &mut dyn FnMut(Color), mc: &ManaCost| {
            for c in mc.colors() {
                cols_fn(c);
            }
        };

        for ab in &self.abilities {
            match ab {
                Ability::Static(sa) if sa.filter == Filter::SelfRef && sa.condition.is_none() => {
                    for m in &sa.modifications {
                        match m {
                            ContinuousModification::SetColors(cs) => {
                                for c in cs {
                                    add(*c);
                                }
                            }
                            ContinuousModification::AddColor(c) => add(*c),
                            ContinuousModification::CostReduction(mc)
                            | ContinuousModification::CostIncrease(mc) => {
                                add_from_mana(&mut add, mc)
                            }
                            _ => {}
                        }
                    }
                }
                Ability::Activated { costs, effects, .. } => {
                    for c in costs {
                        if let Cost::Mana(mc)
                        | Cost::Kicker(mc)
                        | Cost::Flashback(mc)
                        | Cost::Morph(mc)
                        | Cost::Megamorph(mc)
                        | Cost::Disguise(mc)
                        | Cost::Mutate(mc) = c
                        {
                            add_from_mana(&mut add, mc);
                        }
                    }
                    if !is_basic {
                        for e in effects {
                            if let Effect::AddMana {
                                mana: ManaProduction::Fixed(mc),
                                ..
                            } = e
                            {
                                add_from_mana(&mut add, mc);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if !is_basic {
            for text in &self.ability_texts {
                // Ignore reminder text in parentheses (rule 903.4c).
                let mut stripped = String::with_capacity(text.len());
                let mut in_paren = false;
                for ch in text.chars() {
                    match ch {
                        '(' => in_paren = true,
                        ')' => in_paren = false,
                        _ if !in_paren => stripped.push(ch),
                        _ => {}
                    }
                }
                let mut rest = stripped.as_str();
                while let Some(open) = rest.find('{') {
                    let after = &rest[open + 1..];
                    let Some(close) = after.find('}') else {
                        break;
                    };
                    for part in after[..close].split('/') {
                        match part.trim().to_ascii_uppercase().as_str() {
                            "W" => add(Color::White),
                            "U" => add(Color::Blue),
                            "B" => add(Color::Black),
                            "R" => add(Color::Red),
                            "G" => add(Color::Green),
                            _ => {}
                        }
                    }
                    rest = &after[close + 1..];
                }
            }
        }

        cols
    }

    pub fn spell_effects(&self) -> Vec<&Effect> {
        self.abilities
            .iter()
            .filter_map(|ab| match ab {
                Ability::Spell(effs) => Some(effs.as_slice()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    pub fn spell_targets(&self) -> Vec<&TargetSpec> {
        let mut targets = Vec::new();
        for eff in self.spell_effects() {
            if let Some(spec) = eff.target_spec() {
                targets.push(spec);
            }
        }
        targets
    }

    pub fn spell_targets_owned(&self) -> Vec<TargetSpec> {
        let mut targets: Vec<TargetSpec> = self.spell_targets().into_iter().cloned().collect();
        if let Some(filter) = &self.enchant_filter {
            targets.push(TargetSpec::single(crate::target::TargetFilter::Permanent(
                filter.clone(),
            )));
        }
        targets
    }

    pub fn modal_modes(&self) -> Option<&crate::mode::Modes> {
        for eff in self.spell_effects() {
            if let Effect::Modal(modes) = eff {
                return Some(modes);
            }
        }
        None
    }

    pub fn targets_for_modes(&self, chosen_modes: &[usize]) -> Vec<TargetSpec> {
        let mut targets = Vec::new();
        for eff in self.spell_effects() {
            match eff {
                Effect::Modal(modes) => {
                    for &idx in chosen_modes {
                        if let Some(mode) = modes.modes.get(idx) {
                            targets.extend(mode.targets.iter().cloned());
                            for mode_eff in &mode.effects {
                                // A parsed mode lists the targets of its effects in `targets`
                                // too, and a target is asked for once.
                                if let Some(spec) = mode_eff.target_spec()
                                    && !mode.targets.contains(spec)
                                {
                                    targets.push(spec.clone());
                                }
                            }
                        }
                    }
                }
                other => {
                    if let Some(spec) = other.target_spec() {
                        targets.push(spec.clone());
                    }
                }
            }
        }
        if let Some(filter) = &self.enchant_filter {
            targets.push(TargetSpec::single(crate::target::TargetFilter::Permanent(
                filter.clone(),
            )));
        }
        targets
    }

    pub fn has_x(&self) -> bool {
        self.mana_cost.as_ref().is_some_and(|mc| mc.x > 0)
            || self.spell_effects().iter().any(|e| e.references_x())
    }

    /// Combines two split card faces into one combined set of characteristics (Rule 709.4).
    /// For two halves that share one permanent type line with the Room subtype (rule 709.5):
    /// the face the permanent has for each set of unlocked halves, indexed by bit 0 for the left
    /// half and bit 1 for the right. A locked half gives no name, mana cost or rules text
    /// (rule 709.5), and both halves share the types of the type line (rule 709.5a). Returns an
    /// empty list for any other pair.
    pub fn room_faces(left: &CardFace, right: &CardFace) -> Vec<CardFace> {
        let is_room = |f: &CardFace| {
            f.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Room"))
                && f.card_types.contains(&CardType::Enchantment)
        };
        if !is_room(left) || !is_room(right) {
            return Vec::new();
        }
        let shared = |name: &str| Self {
            name: name.to_string(),
            mana_cost: None,
            additional_costs: Vec::new(),
            alternative_costs: Vec::new(),
            card_types: left.card_types.clone(),
            supertypes: left.supertypes.clone(),
            subtypes: left.subtypes.clone(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            enchant_filter: None,
            keywords: Vec::new(),
            abilities: Vec::new(),
            ability_texts: Vec::new(),
            rooms: Vec::new(),
        };
        let mut neither = shared("");
        neither.name = String::new();
        let mut only_left = left.clone();
        only_left.subtypes = left.subtypes.clone();
        let mut only_right = right.clone();
        only_right.subtypes = left.subtypes.clone();
        vec![
            neither,
            only_left,
            only_right,
            Self::combine_split(left, right),
        ]
    }

    pub fn combine_split(left: &CardFace, right: &CardFace) -> Self {
        let name = format!("{} // {}", left.name, right.name);
        let mana_cost = match (&left.mana_cost, &right.mana_cost) {
            (Some(l), Some(r)) => Some(l.add(r)),
            (Some(l), None) => Some(l.clone()),
            (None, Some(r)) => Some(r.clone()),
            (None, None) => None,
        };

        let mut card_types = left.card_types.clone();
        for t in &right.card_types {
            if !card_types.contains(t) {
                card_types.push(*t);
            }
        }

        let mut supertypes = left.supertypes.clone();
        for s in &right.supertypes {
            if !supertypes.contains(s) {
                supertypes.push(*s);
            }
        }

        let mut subtypes = left.subtypes.clone();
        for s in &right.subtypes {
            if !subtypes.contains(s) {
                subtypes.push(s.clone());
            }
        }

        let mut keywords = left.keywords.clone();
        for k in &right.keywords {
            if !keywords.contains(k) {
                keywords.push(*k);
            }
        }

        let mut abilities = left.abilities.clone();
        abilities.extend(right.abilities.iter().cloned());
        let mut ability_texts = pad_texts(&left.ability_texts, left.abilities.len());
        ability_texts.extend(pad_texts(&right.ability_texts, right.abilities.len()));

        let mut additional_costs = left.additional_costs.clone();
        additional_costs.extend(right.additional_costs.iter().cloned());

        let mut alternative_costs = left.alternative_costs.clone();
        alternative_costs.extend(right.alternative_costs.iter().cloned());

        Self {
            name,
            mana_cost,
            additional_costs,
            alternative_costs,
            card_types,
            supertypes,
            subtypes,
            power: left.power.or(right.power),
            toughness: left.toughness.or(right.toughness),
            loyalty: left.loyalty.or(right.loyalty),
            defense: left.defense.or(right.defense),
            enchant_filter: left
                .enchant_filter
                .clone()
                .or_else(|| right.enchant_filter.clone()),
            keywords,
            abilities,
            ability_texts,
            rooms: Vec::new(),
        }
    }
}

/// The texts of `count` abilities, with empty text where none is known.
fn pad_texts(texts: &[String], count: usize) -> Vec<String> {
    (0..count)
        .map(|i| texts.get(i).cloned().unwrap_or_default())
        .collect()
}
