use crate::normalize::normalize_oracle_text;
use mtg_ir::ability::{Ability, ActivationRestriction, StaticAbility};
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::cost::{Cost, HandCardAction};
use mtg_ir::effect::{Affected, CardToPlay, Effect, TokenOfSource};
use mtg_ir::filter::{Filter, SubtypeBatchKind, TargetController};
use mtg_ir::mana::{Color, ManaCost};
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::mode::{ModeSelection, Modes};
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::replacement::{
    AsEntersChoice, DamageModification, DrawReplacementAction, LifeGainModification,
    ReplacementEffect, ReplacementKind,
};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{
    AttackTargetFilter, Condition, DamageTargetFilter, EventPattern, PlayerFilter, StepPattern,
    Trigger, TriggeredAbility,
};
use mtg_ir::zone::ZoneKind;
use mtg_ir::{CardFace, KeywordId};
use std::collections::HashMap;

pub fn render_face(face: &CardFace) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(filter) = &face.enchant_filter {
        lines.push(format!("enchant {}", render_filter(filter)));
    }
    for cost in &face.additional_costs {
        lines.push(format!(
            "as an additional cost to cast ~, {}",
            render_cost(cost)
        ));
    }
    for cost in &face.alternative_costs {
        match cost {
            Cost::Morph(costs) => lines.push(format!("morph {}", render_costs(costs))),
            Cost::Megamorph(costs) => lines.push(format!("megamorph {}", render_costs(costs))),
            Cost::Disguise(costs) => lines.push(format!("disguise {}", render_costs(costs))),
            Cost::Mutate(mc) => lines.push(format!("mutate {}", render_mana(mc))),
            Cost::Mana(mc) => lines.push(format!(
                "you may pay {} rather than pay ~ mana cost",
                render_mana(mc)
            )),
            other => lines.push(render_cost(other)),
        }
    }
    let mut last_saga_body: Option<String> = None;
    for ability in &face.abilities {
        let mut line = render_ability(ability);
        if let Ability::Triggered(t) = ability {
            if let Trigger::Event {
                event: EventPattern::SagaChapter { chapter, .. },
                ..
            } = &t.trigger
            {
                let body = render_triggered_body(t);
                if last_saga_body.as_deref() == Some(body.as_str()) {
                    line = render_event(&EventPattern::SagaChapter {
                        saga: Filter::SelfRef,
                        chapter: *chapter,
                    });
                }
                last_saga_body = Some(body);
            }
        }
        lines.push(line);
    }
    lines
}

pub fn render_mana(mc: &ManaCost) -> String {
    let mut out = String::new();
    if mc.generic > 0 {
        out.push_str(&format!("{{{}}}", mc.generic));
    }
    for _ in 0..mc.x {
        out.push_str("{X}");
    }
    for (n, sym) in [
        (mc.colorless, "{C}"),
        (mc.white, "{W}"),
        (mc.blue, "{U}"),
        (mc.black, "{B}"),
        (mc.red, "{R}"),
        (mc.green, "{G}"),
    ] {
        for _ in 0..n {
            out.push_str(sym);
        }
    }
    for (a, b) in &mc.hybrid {
        out.push_str(&format!(
            "{{{}/{}}}",
            &a.to_symbol()[1..2],
            &b.to_symbol()[1..2]
        ));
    }
    for _ in 0..mc.snow {
        out.push_str("{S}");
    }
    for c in &mc.phyrexian {
        out.push_str(&format!("{{{}/P}}", &c.to_symbol()[1..2]));
    }
    if out.is_empty() {
        out.push_str("{0}");
    }
    out
}

fn color_word(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Blue => "blue",
        Color::Black => "black",
        Color::Red => "red",
        Color::Green => "green",
    }
}

fn type_word(t: CardType) -> &'static str {
    match t {
        CardType::Land => "land",
        CardType::Creature => "creature",
        CardType::Artifact => "artifact",
        CardType::Enchantment => "enchantment",
        CardType::Planeswalker => "planeswalker",
        CardType::Instant => "instant",
        CardType::Sorcery => "sorcery",
        CardType::Battle => "battle",
        CardType::Kindred => "kindred",
        CardType::Dungeon => "dungeon",
    }
}

fn supertype_word(t: SuperType) -> &'static str {
    match t {
        SuperType::Basic => "basic",
        SuperType::Legendary => "legendary",
        SuperType::Snow => "snow",
        SuperType::World => "world",
    }
}

fn counter_word(c: CounterKind) -> &'static str {
    match c {
        CounterKind::P1P1 => "+1/+1",
        CounterKind::M1M1 => "-1/-1",
        CounterKind::Loyalty => "loyalty",
        CounterKind::Defense => "defense",
        CounterKind::Lore => "lore",
        CounterKind::Shield => "shield",
        CounterKind::Stun => "stun",
        CounterKind::Level => "level",
        CounterKind::Charge => "charge",
        CounterKind::Poison => "poison",
        CounterKind::Energy => "energy",
        CounterKind::Experience => "experience",
        CounterKind::Ticket => "ticket",
        CounterKind::Finality => "finality",
        CounterKind::Hone => "hone",
        CounterKind::Rad => "rad",
        CounterKind::Time => "time",
        CounterKind::Age => "age",
        CounterKind::Fade => "fade",
        CounterKind::Keyword(k) => k.name(),
    }
}

fn prop_word(p: &ObjProperty) -> String {
    match p {
        ObjProperty::Power => "power".into(),
        ObjProperty::Toughness => "toughness".into(),
        ObjProperty::TimesMutated => "times mutated".into(),
        ObjProperty::ManaSpentToCast => "mana spent to cast".into(),
        ObjProperty::ManaValue => "mana value".into(),
        ObjProperty::Controller => "controller".into(),
        ObjProperty::Owner => "owner".into(),
        ObjProperty::Colors => "colors".into(),
        ObjProperty::CardTypes => "card types".into(),
        ObjProperty::Subtypes => "subtypes".into(),
        ObjProperty::CounterCount(c) => format!("{} counters", counter_word(*c)),
        ObjProperty::XValue => "x".into(),
        ObjProperty::BasePower => "base power".into(),
        ObjProperty::BaseToughness => "base toughness".into(),
    }
}

fn render_cmp(cmp: Cmp, value: &str) -> String {
    match cmp {
        Cmp::Equal => value.to_string(),
        Cmp::LessOrEqual => format!("{value} or less"),
        Cmp::GreaterOrEqual => format!("{value} or greater"),
        Cmp::Less => format!("less than {value}"),
        Cmp::Greater => format!("greater than {value}"),
    }
}

fn render_count_cmp(cmp: Cmp, value: &str) -> String {
    match cmp {
        Cmp::GreaterOrEqual => format!("{value} or more"),
        Cmp::LessOrEqual => format!("{value} or fewer"),
        other => render_cmp(other, value),
    }
}

fn render_pt(power: i32, toughness: i32) -> String {
    let sign = |n: i32| {
        if n < 0 {
            format!("{n}")
        } else {
            format!("+{n}")
        }
    };
    format!("{}/{}", sign(power), sign(toughness))
}

pub fn render_filter(f: &Filter) -> String {
    match f {
        Filter::SelfRef => "~".into(),
        Filter::Targets(inner) => format!("that targets {}", render_filter(inner)),
        Filter::TargetsOnly(inner) => format!("that targets only {}", render_filter(inner)),
        Filter::TargetCount(n) => format!("with {n} targets"),
        Filter::SameNameAsSelf => "with the same name".to_string(),
        Filter::DifferentNameThanSelf => "with a different name".to_string(),
        Filter::AttachedToSelf => "attached".into(),
        Filter::HasType(t) => type_word(*t).into(),
        Filter::HasSupertype(s) => supertype_word(*s).into(),
        Filter::HasSubtype(s) => s.to_lowercase(),
        Filter::Named(name) => format!("named {}", name.to_lowercase()),
        Filter::SubtypeBatch(SubtypeBatchKind::Outlaw) => "outlaw".into(),
        Filter::Controller(TargetController::You) => "you control".into(),
        Filter::Controller(TargetController::Opponent) => "an opponent controls".into(),
        Filter::Owner(TargetController::You) => "you own".into(),
        Filter::Owner(TargetController::Opponent) => "an opponent owns".into(),
        Filter::ControlledByPlayer(n) => format!("Seat {} controls", n + 1),
        Filter::ControlledBy(_) => "that player controls".into(),
        Filter::Color(c) => color_word(*c).into(),
        Filter::Tapped => "tapped".into(),
        Filter::Attacking => "attacking".into(),
        Filter::Unblocked => "unblocked".into(),
        Filter::Blocking => "blocking".into(),
        Filter::PairedWithSource => "the creature it is paired with".into(),
        Filter::BandedWithSource => "banded with ~".into(),
        Filter::ConvokedSource => "that convoked ~".into(),
        Filter::CrewedSource => "that crewed ~ this turn".into(),
        Filter::SaddledSource => "that saddled ~ this turn".into(),
        Filter::DealtDamageThisTurn => "that was dealt damage this turn".into(),
        Filter::ChosenColor => "of the chosen color".into(),
        Filter::ChosenName => "with the chosen name".into(),
        Filter::ChosenType => "of the chosen type".into(),
        Filter::CreatedWithSource => "created with ~".into(),
        Filter::HauntedBySource => "haunted by ~".into(),
        Filter::AssimilatedWithSource => "assimilated with ~".into(),
        Filter::Modified => "modified".into(),
        Filter::Historic => "historic".into(),
        Filter::Kicked => "kicked".into(),
        Filter::FaceDown => "face-down".into(),
        Filter::Transformed => "transformed".into(),
        Filter::RingBearer => "Ring-bearer".into(),
        Filter::Suspected => "suspected".into(),
        Filter::InChosenSector => "in the chosen sector".into(),
        Filter::InSector(sector) => format!("in the {} sector", sector.name()),
        Filter::Renowned => "renowned".into(),
        Filter::Harnessed => "harnessed".into(),
        Filter::Saddled => "saddled".into(),
        Filter::CantBeBeamedUp => "that can't be beamed up".into(),
        Filter::TougherThanPower => "with toughness greater than its power".into(),
        Filter::HasKeyword(kind) => format!("with {}", kind.name()),
        Filter::HasAdventure => "that has an Adventure".into(),
        Filter::HasOmen => "that has an Omen".into(),
        Filter::HasPrepareSpell => "that has a prepare spell".into(),
        Filter::Worthy => "worthy".into(),
        Filter::OwnedByPlayer(n) => format!("Seat {} owns", n + 1),
        Filter::Token => "token".into(),
        Filter::Commander => "commander".into(),
        Filter::ActivatedThisTurn => "that was activated this turn".into(),
        Filter::Stickered => "stickered".into(),
        Filter::PropertyCompare { prop, cmp, value } => {
            format!(
                "with {} {}",
                prop_word(prop),
                render_cmp(*cmp, &render_value(value))
            )
        }
        Filter::And(parts) if parts.is_empty() => "permanent".into(),
        Filter::And(parts) => {
            let fixed = |prop: ObjProperty| {
                parts.iter().find_map(|p| match p {
                    Filter::PropertyCompare {
                        prop: q,
                        cmp: Cmp::Equal,
                        value,
                    } if *q == prop => match value.as_ref() {
                        Value::Fixed(n) => Some(n.to_string()),
                        _ => None,
                    },
                    _ => None,
                })
            };
            let pair = fixed(ObjProperty::Power).zip(fixed(ObjProperty::Toughness));
            let mut words: Vec<String> = Vec::new();
            if let Some((p, t)) = pair.clone() {
                words.push(format!("{p}/{t}"));
            }
            for part in parts {
                let is_pair_part = pair.is_some()
                    && matches!(
                        part,
                        Filter::PropertyCompare {
                            prop: ObjProperty::Power | ObjProperty::Toughness,
                            cmp: Cmp::Equal,
                            ..
                        }
                    );
                if !is_pair_part {
                    words.push(render_filter(part));
                }
            }
            words.join(" ")
        }
        Filter::Or(parts) => parts
            .iter()
            .map(render_filter)
            .collect::<Vec<_>>()
            .join(" or "),
        Filter::Not(inner) => match inner.as_ref() {
            Filter::Tapped => "untapped".into(),
            Filter::Attacking => "nonattacking".into(),
            Filter::Blocking => "nonblocking".into(),
            Filter::SelfRef => "other".into(),
            Filter::Controller(TargetController::You) => "you don't control".into(),
            Filter::HasType(t) => format!("non{}", type_word(*t)),
            Filter::HasSupertype(s) => format!("non{}", supertype_word(*s)),
            Filter::HasSubtype(s) => format!("non{}", s.to_lowercase()),
            Filter::Color(c) => format!("non{}", color_word(*c)),
            Filter::SubtypeBatch(SubtypeBatchKind::Outlaw) => "nonoutlaw".into(),
            other => format!("not {}", render_filter(other)),
        },
        Filter::TriggeredAbility => "triggered".into(),
        Filter::ActivatedAbility => "activated".into(),
        Filter::SpellCast(inner) => format!("{} spell", render_filter(inner)),
    }
}

fn render_obj_ref(r: &ObjRef) -> String {
    match r {
        ObjRef::Source => "~".into(),
        ObjRef::Granter => crate::normalize::GRANTER_PLACEHOLDER.into(),
        ObjRef::ActedOn(mtg_ir::KeywordAction::Discover) => "the discovered card".into(),
        ObjRef::ActedOn(mtg_ir::KeywordAction::Blight) => "the blighted creature".into(),
        ObjRef::Target(_)
        | ObjRef::Result(_)
        | ObjRef::Triggering
        | ObjRef::AttachedTo
        | ObjRef::ActedOn(_) => "that".into(),
    }
}

fn render_player(p: &PlayerRef) -> String {
    match p {
        PlayerRef::You => String::new(),
        PlayerRef::Controller(_) => "that controller".into(),
        PlayerRef::Owner(_) => "that owner".into(),
        PlayerRef::Target(spec) => render_target_spec(spec),
        PlayerRef::Each(Filter::Controller(TargetController::Opponent)) => "each opponent".into(),
        PlayerRef::Each(_) => "each player".into(),
        PlayerRef::TriggeringPlayer => "that".into(),
        PlayerRef::DefendingPlayer(_) => "defending player".into(),
        PlayerRef::Chosen => "the chosen player".into(),
        PlayerRef::Enchanted => "enchanted player".into(),
    }
}

fn render_player_filter(p: &PlayerFilter) -> String {
    match p {
        PlayerFilter::You => "you".into(),
        PlayerFilter::Opponent => "an opponent".into(),
        PlayerFilter::Any => "a player".into(),
        PlayerFilter::Defending => "defending player".into(),
        PlayerFilter::Triggering => "that".into(),
        PlayerFilter::Enchanted => "enchanted player's".into(),
        PlayerFilter::ControllerOf(_) => "that controller".into(),
    }
}

pub fn render_value(v: &Value) -> String {
    match v {
        Value::Fixed(q) => q.to_string(),
        Value::X => "x".into(),
        Value::EventAmount => "that much".into(),
        Value::TimesKicked { with: None } => "the number of times it was kicked".into(),
        Value::TimesKicked { with: Some(cost) } => {
            format!(
                "the number of times it was kicked with {}",
                cost.iter().map(render_cost).collect::<Vec<_>>().join(", ")
            )
        }
        Value::Property { of, prop } => format!("{} {}", render_obj_ref(of), prop_word(prop)),
        Value::Count(_) => "foreach thisway".into(),
        Value::CountMatching(f) => format!("foreach {}", render_filter(f)),
        Value::Sum(a, b) => format!("{} plus {}", render_value(a), render_value(b)),
        Value::Product(a, b) => format!("{} {}", render_value(a), render_value(b)),
        Value::Difference(a, b) => format!("{} minus {}", render_value(a), render_value(b)),
        Value::GreatestPower(f) => format!("greatest power among {}", render_filter(f)),
        Value::Devoured(filter) => {
            format!("the number of {} it devoured", render_filter(filter))
        }
        Value::ColorsSpentToCast => "foreach color of mana spent to cast it".into(),
        Value::SpellsCastBefore => "foreach spell cast before it this turn".into(),
        Value::PermanentsBuriedThisTurn => {
            "foreach permanent put into a graveyard this turn".into()
        }
        Value::OtherSpellsCastThisTurn => "foreach other spell cast this turn".into(),
        Value::ChosenAmount => "the life paid as it entered".into(),
        Value::LinkedExiled(prop) => format!("the exiled card's {prop:?}"),
        Value::VotesFor(choice) => format!("foreach {choice} vote"),
        Value::CreaturesAttackedThisTurn => {
            "the number of creatures you attacked with this turn".into()
        }
        Value::PlayerStat { stat, .. } => format!("player stat {stat:?}"),
        Value::DieResult => "the result".into(),
        Value::StoredDieSum => "the stored results".into(),
        Value::CommanderProperty { prop, .. } => format!("your commander's {}", prop_word(prop)),
        Value::CommanderColorIdentityCount(_) => {
            "the number of colors in your commander's color identity".into()
        }
        Value::CardsInHand => "number of cards in your hand".into(),
        Value::CardsDrawnThisTurn(p) => format!(
            "greatest number of card {} have drawn this turn",
            match p {
                PlayerRef::You => "you".to_string(),
                PlayerRef::Each(Filter::Controller(TargetController::Opponent)) =>
                    "an opponent".to_string(),
                _ => "a player".to_string(),
            }
        ),
        Value::ExcessDamage => "the excess damage dealt this way".into(),
        Value::LifeLostThisWay => "the life lost this way".into(),
        Value::OpponentsAttackedThisCombat => "the opponents you attacked this combat".into(),
        Value::StickerStat(s) => format!("sticker {s:?}"),
        Value::CreaturesBlocking { beyond: 0, .. } => "the number of creatures blocking it".into(),
        Value::CreaturesBlocking { .. } => {
            "the number of creatures blocking it beyond the first".into()
        }
        Value::ColorPairs(f) => {
            format!("number of different color pairs among {}", render_filter(f))
        }
    }
}

fn render_target_spec(spec: &TargetSpec) -> String {
    let count = if spec.count > 1 {
        format!("{} ", spec.count)
    } else {
        String::new()
    };
    if matches!(spec.filter, TargetFilter::AnyTarget) {
        return render_target_filter(&spec.filter);
    }
    format!("{count}target {}", render_target_filter(&spec.filter))
}

fn render_target_filter(f: &TargetFilter) -> String {
    match f {
        TargetFilter::AnyTarget => "anytarget".into(),
        TargetFilter::Player => "player".into(),
        TargetFilter::Opponent => "opponent".into(),
        TargetFilter::Permanent(f) => render_filter(f),
        TargetFilter::CardInYourGraveyard(f) => format!("card {}", render_filter(f)),
        TargetFilter::CardInAnyGraveyard(f) => format!("card {} in a graveyard", render_filter(f)),
        TargetFilter::Spell(f) => format!("spell {}", render_spell_filter(f)),
        TargetFilter::Ability(f) => format!("ability {}", render_spell_filter(f)),
        TargetFilter::PerOpponent(inner) => {
            format!("foreach opponent {}", render_target_filter(inner))
        }
    }
}

fn render_spell_filter(f: &Filter) -> String {
    match f {
        Filter::And(parts) if parts.is_empty() => String::new(),
        other => render_filter(other),
    }
}

fn render_affected(a: &Affected) -> String {
    match a {
        Affected::Target(spec) => render_target_spec(spec),
        Affected::Filtered(f) => format!("each {}", render_filter(f)),
        Affected::Chosen(f) => format!("a {}", render_filter(f)),
        Affected::Ref(r) => render_obj_ref(r),
        Affected::Players(p) => render_player(p),
    }
}

fn render_duration(d: EffectDuration) -> &'static str {
    match d {
        EffectDuration::UntilEndOfTurn => "until end of turn",
        EffectDuration::UntilEndOfCombat => "until end of combat",
        EffectDuration::UntilYourNextTurn => "until your next turn",
        EffectDuration::WhileSourceOnBattlefield => "for as long as you control ~",
        EffectDuration::UntilSourceLeaves => "until ~ leaves",
        EffectDuration::WhileSourceExiled => "for as long as ~ is exiled",
        EffectDuration::UntilControlLost => "until you lose control of it",
        EffectDuration::Indefinite => "",
    }
}

fn render_keywords(kws: &[KeywordId]) -> String {
    kws.iter().map(|k| k.name()).collect::<Vec<_>>().join(" ")
}

fn render_mana_production(m: &ManaProduction) -> String {
    match m {
        ManaProduction::Fixed(mc) => render_mana(mc),
        ManaProduction::ChosenColor { amount } => {
            format!("{} mana of the chosen color", render_value(amount))
        }
        ManaProduction::Circled => "one mana of either of the circled colors".to_string(),
        ManaProduction::CouldProduce { any_type, .. } => format!(
            "one mana of any {} that a matching permanent could produce",
            if *any_type { "type" } else { "color" }
        ),
        ManaProduction::Flexible {
            amount,
            options,
            mode,
        } => {
            let amount_text = render_value(amount);
            if options.len() >= 5 {
                let _ = mode;
                format!("{amount_text} mana of any color")
            } else {
                let syms: Vec<&str> = options.iter().map(|c| c.to_symbol()).collect();
                if amount == &Value::Fixed(1.into()) && *mode == ChoiceMode::AnyCombination {
                    syms.join(" ")
                } else if matches!(amount, Value::Fixed(_)) {
                    format!(
                        "{amount_text} mana in any combination of {}",
                        syms.join(" ")
                    )
                } else {
                    format!("{} {}", syms.join(" "), amount_text)
                }
            }
        }
        ManaProduction::CommanderColorIdentity { amount, .. } => {
            format!(
                "{} mana of any color in your commander's color identity",
                render_value(amount)
            )
        }
    }
}

fn effect_player(e: &Effect) -> Option<&PlayerRef> {
    match e {
        Effect::Draw { player, .. }
        | Effect::GainLife { player, .. }
        | Effect::SetLife { player, .. }
        | Effect::LoseLife { player, .. }
        | Effect::Mill { player, .. }
        | Effect::PutTopIntoHand { player, .. }
        | Effect::Discard { player, .. }
            if *player != PlayerRef::You =>
        {
            Some(player)
        }
        _ => None,
    }
}

fn render_effects(effects: &[Effect]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (i, e) in effects.iter().enumerate() {
        let mut text = render_effect(e);
        if i > 0
            && let (Some(a), Some(b)) = (effect_player(&effects[i - 1]), effect_player(e))
            && a == b
        {
            let subject = render_player(b);
            if let Some(rest) = text.strip_prefix(&subject) {
                text = rest.trim_start().to_string();
            }
        }
        parts.push(text);
    }
    parts.join(". ")
}

fn render_modes(modes: &Modes) -> String {
    let sel = |s: ModeSelection| match s {
        ModeSelection::Exact(n) => format!("choose {n}"),
        ModeSelection::UpTo(n) => format!("choose up to {n}"),
        ModeSelection::AtLeast(n) => format!("choose at least {n}"),
        ModeSelection::OneOrBoth => "choose 1 or both".into(),
        ModeSelection::OneOrMore => "choose 1 or more".into(),
        ModeSelection::AnyNumber => "choose any number".into(),
        ModeSelection::Pawprints(n) => format!("choose up to {n} pawprints"),
    };
    let mut out = sel(modes.selection);
    if let Some(other) = &modes.instead {
        out.push_str(&format!(
            ". if {}, {} instead",
            render_condition(&other.condition),
            sel(other.selection)
        ));
    }
    for mode in &modes.modes {
        out.push_str(&format!(". {}", render_effects(&mode.effects)));
    }
    out
}

pub fn render_effect(e: &Effect) -> String {
    match e {
        Effect::BecomeAura { end_cost } => format!(
            "this permanent loses this ability and becomes an Aura enchantment with enchant creature. You may pay {} to end this effect",
            end_cost
                .iter()
                .map(render_cost)
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Effect::DealDamageExcessToController { target, amount } => format!(
            "~ deals {} damage to {}. Excess damage is dealt to that creature's controller instead",
            render_value(amount),
            render_affected(target)
        ),
        Effect::DealDamageFrom {
            source,
            target,
            amount,
        } => format!(
            "{} deals {} damage to {}",
            render_obj_ref(source),
            render_value(amount),
            render_affected(target)
        ),
        Effect::DealDamage { target, amount } => format!(
            "~ deals {} damage to {}",
            render_value(amount),
            render_affected(target)
        ),
        Effect::DealDamageDivided { target, amount } => format!(
            "~ deals {} damage divided as you choose among {}",
            render_value(amount),
            render_target_spec(target)
        ),
        Effect::ExileTopOfLibrary {
            count,
            player,
            face_down,
            look,
        } => format!(
            "exile the top {} cards of {}'s library{}{}",
            render_value(count),
            render_player(player),
            if *face_down { " face down" } else { "" },
            if *look { " and look at them" } else { "" }
        ),
        Effect::MayCastResult { without_paying, .. } => {
            if *without_paying {
                "you may cast it without paying its mana cost".into()
            } else {
                "you may cast it".into()
            }
        }
        Effect::DrawRevealDiscardUnlessLand { player } => format!(
            "{} draw a card and reveal it. If it isn't a land card, discard it",
            render_player(player)
        ),
        Effect::Draw { count, player } => format!(
            "{} draw {} card",
            render_player(player),
            render_value(count)
        ),
        Effect::SetLife { value, player } => {
            format!(
                "{} life total becomes {}",
                render_player(player),
                render_value(value)
            )
        }
        Effect::GainLife { amount, player } => {
            format!(
                "{} gain {} life",
                render_player(player),
                render_value(amount)
            )
        }
        Effect::LoseLife { amount, player } => {
            format!(
                "{} lose {} life",
                render_player(player),
                render_value(amount)
            )
        }
        Effect::Destroy {
            target,
            cant_be_regenerated,
        } => {
            if *cant_be_regenerated {
                format!(
                    "destroy {}. it can't be regenerated",
                    render_affected(target)
                )
            } else {
                format!("destroy {}", render_affected(target))
            }
        }
        Effect::Regenerate { target } => format!("regenerate {}", render_affected(target)),
        Effect::ScalePt {
            target,
            factor,
            power,
            toughness,
            ..
        } => {
            let verb = if *factor == 3 { "triple" } else { "double" };
            let what = match (*power, *toughness) {
                (true, true) => "power and toughness",
                (true, false) => "power",
                _ => "toughness",
            };
            format!("{verb} {}'s {what}", render_affected(target))
        }
        Effect::DoubleLife { .. } => "double life total".into(),
        Effect::DoubleCounters { target, .. } => {
            format!("double counters on {}", render_affected(target))
        }
        Effect::DoubleMana { .. } => "double unspent mana".into(),
        Effect::Fight { first, second } => {
            format!("{} fights {}", render_affected(first), render_affected(second))
        }
        Effect::ExchangeControl { first, second } => format!(
            "exchange control of {} and {}",
            render_affected(first),
            render_affected(second)
        ),
        Effect::ExchangeLifeTotals { .. } => "exchange life totals".into(),
        Effect::ExchangeZones { .. } => "exchange zones".into(),
        Effect::ExchangeLifeWithToughness { .. } => "exchange life total with toughness".into(),
        Effect::Exile { target, until } => format!(
            "exile {}{}",
            render_affected(target),
            match until {
                Some(mtg_ir::effect::ExileUntil::SourceLeaves) => " until ~ leaves the battlefield",
                None => "",
            }
        ),
        Effect::CreateToken {
            count,
            power,
            toughness,
            colors,
            subtypes,
            card_types,
            keywords,
            abilities,
            player,
            name: _,
            supertypes: _,
        } => {
            // A predefined token (Treasure, Food, Clue) is named; the rules give it its ability.
            if matches!(subtypes.as_slice(), [t] if matches!(t.as_str(), "Treasure" | "Food" | "Clue" | "Shard" | "Lander"))
                && !abilities.is_empty()
            {
                return format!(
                    "{} create {} {} token",
                    render_player(player),
                    render_value(count),
                    subtypes[0].to_lowercase()
                );
            }
            let mut s = format!(
                "{} create {} {power}/{toughness}",
                render_player(player),
                render_value(count)
            );
            for c in colors {
                s.push(' ');
                s.push_str(color_word(*c));
            }
            for st in subtypes {
                s.push(' ');
                s.push_str(&st.to_lowercase());
            }
            for t in card_types {
                s.push(' ');
                s.push_str(type_word(*t));
            }
            s.push_str(" token");
            let mut with: Vec<String> = Vec::new();
            if !keywords.is_empty() {
                with.push(render_keywords(keywords));
            }
            for a in abilities {
                with.push(render_ability(a));
            }
            if !with.is_empty() {
                s.push_str(&format!(" with {}", with.join(" and ")));
            }
            s
        }
        Effect::PutCounters {
            target,
            counter,
            count,
        } => format!(
            "put {} {} counter on {}",
            render_value(count),
            counter_word(*counter),
            render_affected(target)
        ),
        Effect::RemoveCounters {
            target,
            counter,
            count,
        } => format!(
            "remove {} {} counter from {}",
            render_value(count),
            counter_word(*counter),
            render_affected(target)
        ),
        Effect::PutSticker { filter, .. } => {
            let target_text = render_filter(filter);
            if matches!(filter, Filter::Owner(_)) {
                format!("put a sticker on a permanent {target_text}")
            } else {
                format!("put a sticker on a {target_text}")
            }
        }
        Effect::MoveAllCounters { to, .. } => {
            format!("put its counters on {}", render_affected(to))
        }
        Effect::MoveCounters {
            from,
            to,
            counter,
            count,
        } => format!(
            "move {} {} counter from {} onto {}",
            render_value(count),
            counter_word(*counter),
            render_affected(from),
            render_affected(to)
        ),
        Effect::Mill { count, player } => format!(
            "{} mill {} card",
            render_player(player),
            render_value(count)
        ),
        Effect::PutTopIntoHand { count, player } => format!(
            "{} put the top {} card of your library into your hand",
            render_player(player),
            render_value(count)
        ),
        Effect::Discard { count, player } => format!(
            "{} discard {} card",
            render_player(player),
            render_value(count)
        ),
        Effect::CreateTokenCopyOfSource { count, .. } => format!(
            "create {} token copies of this permanent",
            render_value(count)
        ),
        Effect::CreateTokenCopyOf { .. } => "create a token that's a copy of it".into(),
        Effect::CreateNamedToken { name, .. } => format!("create {name}"),
        Effect::TakeFromOutsideGame { player, .. } => format!(
            "{} reveal that from outside the game and put it into hand",
            render_player(player)
        ),
        Effect::CreateEmblem { player, abilities } => format!(
            "{} get an emblem with {}",
            render_player(player),
            abilities
                .iter()
                .map(render_ability)
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Effect::ReturnSource {
            from,
            to,
            with_counter,
            under_owner,
        } => format!(
            "return that from {} to {}{}{}",
            render_zone(*from),
            render_zone(*to),
            if *under_owner {
                " under its owner's control"
            } else {
                ""
            },
            with_counter.map_or(String::new(), |counter| {
                format!(" with a {} counter", counter_word(counter))
            })
        ),
        Effect::ReturnGranter { from, to } => format!(
            "return ~granter from {} to {}",
            render_zone(*from),
            render_zone(*to)
        ),
        Effect::ReturnAllFromGraveyard { filter, to } => format!(
            "return all {} from graveyard to {}",
            render_filter(filter),
            render_zone(*to)
        ),
        Effect::PutTopOntoBattlefield { player } => format!(
            "put the top card of {}'s library onto the battlefield",
            render_player(player)
        ),
        Effect::ReturnCard { target, to, .. } => format!(
            "return {} from graveyard to {}",
            render_target_spec(target),
            render_zone(*to)
        ),
        Effect::CounterAllSpells {
            except_source,
            filter,
        } => {
            if let Some(filter) = filter {
                format!("counter each {}", render_filter(filter))
            } else if *except_source {
                "counter each other spell".into()
            } else {
                "counter each spell".into()
            }
        }
        Effect::UnlessPays {
            cost,
            effects,
            if_paid: true,
            ..
        } => {
            let paid = cost.iter().map(render_payment).collect::<Vec<_>>();
            let paid = format!("you may {}", paid.join(" and "));
            match effects.as_slice() {
                [] => paid,
                [Effect::ReflexiveTrigger { .. }] => format!("{paid}. {}", render_effects(effects)),
                _ => format!("{paid}. If you do, {}", render_effects(effects)),
            }
        }
        Effect::UnlessPays { cost, effects, .. } => format!(
            "{} unless you {}",
            render_effects(effects),
            cost.iter().map(render_payment).collect::<Vec<_>>().join(" ")
        ),
        Effect::CounterSpell { target } => format!("counter {}", render_target_spec(target)),
        Effect::Retarget { target, .. } => {
            format!("change targets of {}", render_target_spec(target))
        }
        Effect::CounterUnlessPays { cost } => format!(
            "counter that unless its controller pays {}",
            cost.iter().map(render_cost).collect::<Vec<_>>().join(" ")
        ),
        Effect::Tap { target } => format!("tap {}", render_affected(target)),
        Effect::Untap { target } => format!("untap {}", render_affected(target)),
        Effect::ContinuousMod {
            affected,
            power_mod,
            toughness_mod,
            keywords,
        } => {
            let mut s = render_affected(affected);
            if *power_mod != 0 || *toughness_mod != 0 {
                s.push_str(&format!(" gets {}", render_pt(*power_mod, *toughness_mod)));
            }
            if !keywords.is_empty() {
                s.push_str(&format!(" gains {}", render_keywords(keywords)));
            }
            s.push_str(" until end of turn");
            s
        }
        Effect::Continuous {
            affected,
            modifications,
            duration,
        } => {
            let dur = render_duration(*duration);
            if let [ContinuousModification::ChangeController(_)] = modifications.as_slice() {
                return format!("gain control of {} {dur}", render_affected(affected));
            }
            let mods = modifications
                .iter()
                .map(render_modification)
                .collect::<Vec<_>>()
                .join(" and ");
            format!("{} {mods} {dur}", render_affected(affected))
        }
        Effect::AddMana { player, mana } => format!(
            "{} add {}",
            render_player(player),
            render_mana_production(mana)
        ),
        Effect::AddRestrictedMana { player, mana, .. } => format!(
            "{} add {} with a spending limit",
            render_player(player),
            render_mana_production(mana)
        ),
        Effect::CreateDelayedTrigger {
            ability,
            one_shot,
            until_end_of_turn,
        } => {
            let is_next_end = matches!(
                ability.trigger,
                Trigger::Phase {
                    step: StepPattern::BeginningOfEndStep,
                    whose: PlayerFilter::Any
                }
            );
            let lead = if *one_shot && is_next_end {
                "at the beginning of the next end step".to_string()
            } else if *until_end_of_turn {
                format!("until end of turn, {}", render_trigger(&ability.trigger))
            } else {
                render_trigger(&ability.trigger)
            };
            format!("{lead}, {}", render_triggered_body(ability))
        }
        Effect::GrantTrigger {
            target, ability, ..
        } => format!(
            "{} gains {} until end of turn",
            render_affected(target),
            render_ability(&Ability::Triggered((**ability).clone()))
        ),
        Effect::ChooseColor => "choose a color".into(),
        Effect::ChooseSector => "choose a sector".into(),
        Effect::LimitBlocksToSectors => {
            "creatures in each sector can be blocked this turn only by creatures in the same sector"
                .into()
        }
        Effect::PreventDamageFromChosenSource {
            source_filter,
            amount,
            ..
        } => format!(
            "prevent {} damage from a {}source of your choice",
            amount.as_ref().map_or("all".to_string(), render_value),
            source_filter
                .as_ref()
                .map_or(String::new(), |f| format!("{} ", render_filter(f)))
        ),
        Effect::ChangeText { target, kind, .. } => format!(
            "change the text of {} by replacing all instances of one {} with another",
            render_affected(target),
            match kind {
                mtg_ir::effect::TextWordKind::Color => "color word",
                mtg_ir::effect::TextWordKind::BasicLandType => "basic land type",
                mtg_ir::effect::TextWordKind::CreatureType => "creature type",
            }
        ),
        Effect::ExchangeText { target } => {
            format!("exchange the text boxes of {}", render_affected(target))
        }
        Effect::NextSpellCostReduction { reduction } => format!(
            "the next spell you cast this turn costs {} less to cast",
            render_mana(reduction)
        ),
        Effect::PumpByValue {
            affected,
            power,
            toughness,
        } => format!(
            "{} gets {}/{} until end of turn",
            render_affected(affected),
            render_value(power),
            render_value(toughness)
        ),
        Effect::NoteAmount { value } => format!("note {}", render_value(value)),
        Effect::ReflexiveTrigger { ability } => {
            format!("when you do, {}", render_triggered_body(ability))
        }
        Effect::PayAnyNumberOfTimes { cost } => {
            let costs: Vec<String> = cost.iter().map(render_cost).collect();
            format!("you may pay {} any number of times", costs.join(", "))
        }
        Effect::Conditional { condition, effects } => {
            format!(
                "if {}, {}",
                render_condition(condition),
                render_effects(effects)
            )
        }
        Effect::SelfReplacement {
            condition,
            replacement,
            replaced,
        } => {
            format!(
                "{}. if {}, {} instead",
                render_effect(replaced),
                render_condition(condition),
                render_effects(replacement)
            )
        }
        Effect::CreateReplacement {
            replacement,
            duration,
        } => {
            let text = render_replacement(replacement);
            if matches!(replacement.kind, ReplacementKind::Damage { .. }) {
                text
            } else {
                format!("{text} {}", render_duration(*duration))
            }
        }
        Effect::CreateTokenCopy {
            target,
            count,
            exceptions,
            player,
        } => {
            let mut s = format!(
                "{} create {} token that's a copy of {}",
                render_player(player),
                render_value(count),
                render_target_spec(target)
            );
            if !exceptions.is_empty() {
                s.push_str(", except it ");
                s.push_str(&render_exceptions(exceptions));
            }
            s
        }
        Effect::CopySpell {
            target,
            choose_new_targets,
        }
        | Effect::CopyAbility {
            target,
            choose_new_targets,
        } => {
            let mut s = format!("copy {}", render_affected(target));
            if *choose_new_targets {
                s.push_str(". you may choose new targets for the copy");
            }
            s
        }
        Effect::CopySpellTimes {
            target,
            count,
            choose_new_targets,
        } => {
            let once = *count == Value::Fixed(mtg_ir::Qty::ONE);
            let mut s = match (target, once) {
                (Affected::Ref(ObjRef::Triggering), true) => "copy that spell".to_string(),
                (_, true) => format!("copy {}", render_affected(target)),
                (_, false) => format!("copy {} {}", render_affected(target), render_value(count)),
            };
            if *choose_new_targets {
                let copies = if once { "copy" } else { "copies" };
                s.push_str(". you may choose new targets for the ");
                s.push_str(copies);
            }
            s
        }
        Effect::NextSpellGains { filter, gains } => format!(
            "the next {} spell you cast this turn has {}",
            render_filter(filter),
            render_gains(gains)
        ),
        Effect::Sacrifice { target, .. } => format!("sacrifice {}", render_affected(target)),
        Effect::Attach { target } => format!("attach ~ to {}", render_target_spec(target)),
        Effect::AttachEntering { target, .. } => {
            format!("attach it to {}", render_target_spec(target))
        }
        Effect::Venture => "venture into the dungeon".into(),
        Effect::NextCardText => String::new(),
        Effect::VentureInto { subtype } => format!("venture into {subtype}"),
        Effect::Scry { count, .. } => format!("scry {}", render_value(count)),
        Effect::Surveil { count, .. } => format!("surveil {}", render_value(count)),
        Effect::Fateseal { count, .. } => format!("fateseal {}", render_value(count)),
        Effect::Shuffle { player, optional } => format!(
            "{} {}shuffle",
            render_player(player),
            if *optional { "may " } else { "" }
        ),
        Effect::ShuffleIntoLibrary { objects, library } => format!(
            "shuffle {} into {} library",
            render_affected(objects),
            render_player(library)
        ),
        Effect::RevealCards { count, player, .. } => {
            format!("{} reveal {} cards", render_player(player), render_value(count))
        }
        Effect::RevealUntil { count, filter, .. } => {
            format!(
                "reveal cards until you reveal {} {}",
                render_value(count),
                render_filter(filter)
            )
        }
        Effect::SearchLibrary { filter, .. } => match filter {
            Some(f) => format!("search your library for {}", render_filter(f)),
            None => "search your library for a card".into(),
        },
        Effect::LookAtTop { count, .. } => {
            format!("look at the top {} cards of your library", render_value(count))
        }
        Effect::DrawAndReveal { count, .. } => {
            format!("draw {} cards and reveal them", render_value(count))
        }
        Effect::Clash { with } => match with {
            PlayerRef::DefendingPlayer(_) => "clash with defending player".into(),
            _ => "clash with an opponent".into(),
        },
        Effect::Vote { options } => format!(
            "starting with you, each player votes for {}",
            options.join(" or ")
        ),
        Effect::Explore { target } => format!("{} explores", render_affected(target)),
        Effect::Connive { target, count } => match count {
            Value::Fixed(q) if q.to_i64() == Some(1) => {
                format!("{} connives", render_affected(target))
            }
            _ => format!("{} connives {}", render_affected(target), render_value(count)),
        },
        Effect::Incubate { count, .. } => format!("incubate {}", render_value(count)),
        Effect::HealDamage { target } => {
            format!("all damage already dealt to {} is healed", render_affected(target))
        }
        Effect::Recruit { .. } => "recruit".into(),
        Effect::RingTempts { .. } => "the Ring tempts you".into(),
        Effect::BecomeBlocked { target } => {
            format!("{} becomes blocked", render_affected(target))
        }
        Effect::PhaseOut { target, until } => format!(
            "{} phases out{}",
            render_affected(target),
            match until {
                Some(mtg_ir::effect::ExileUntil::SourceLeaves) => " until ~ leaves the battlefield",
                None => "",
            }
        ),
        Effect::Suspect { target } => format!("suspect {}", render_affected(target)),
        Effect::EndSuspected { target } => {
            format!("{} is no longer suspected", render_affected(target))
        }
        Effect::BecomeSaddled { target } => {
            format!("{} becomes saddled until end of turn", render_affected(target))
        }
        Effect::Harness { target } => format!("harness {}", render_affected(target)),
        Effect::VillainousChoice {
            option_a, option_b, ..
        } => format!("face a villainous choice - {option_a}, or {option_b}"),
        Effect::Endure { target, count } => {
            format!("{} endures {}", render_affected(target), render_value(count))
        }
        Effect::TimeTravel { .. } => "time travel".into(),
        Effect::ExileWarped { target } => {
            format!("exile {} as a warped card", render_affected(target))
        }
        Effect::MayPlay { target, window } => {
            let card = render_affected(target);
            match window {
                mtg_ir::PlayWindow::ThisTurn => format!("you may play {card} this turn"),
                mtg_ir::PlayWindow::WhileExiled => format!("you may play {card}"),
                mtg_ir::PlayWindow::YourNextTurn => {
                    format!("until the end of your next turn, you may play {card}")
                }
            }
        }
        Effect::BecomePlotted { target } => {
            format!("{} becomes plotted", render_affected(target))
        }
        Effect::BecomeForetold { target, ability } => {
            let mut text = format!("{} becomes foretold", render_affected(target));
            if let Some(less) = ability.as_ref().and_then(|ability| ability.value.as_ref()) {
                let less = render_value(less);
                text.push_str(&format!(". its foretell cost is its mana cost reduced by {{{less}}}"));
            }
            text
        }
        Effect::GainSuspend { target } => format!("{} gains suspend", render_affected(target)),
        Effect::PlayExiled { .. } => "you may play the exiled card without paying its mana cost".into(),
        Effect::Cascade => "cascade".to_string(),
        Effect::Demonstrate => "an opponent copies ~".to_string(),
        Effect::Fabricate { count } => format!("fabricate {}", render_value(count)),
        Effect::Mentor { target } => {
            format!("mentor {}", render_target_filter(&target.filter))
        }
        Effect::Pair(_) => "pair".to_string(),
        Effect::Ripple { count } => format!("ripple {}", render_value(count)),
        Effect::SwapWithAuraInHand => "exchange ~ with an Aura card in your hand".into(),
        Effect::Discover { value, .. } => format!("discover {}", render_value(value)),
        Effect::Blight { count, .. } => format!("blight {}", render_value(count)),
        Effect::Airbend { target } => format!("airbend {}", render_affected(target)),
        Effect::Earthbend { count, .. } => format!("earthbend {}", render_value(count)),
        Effect::ReturnCrafted => "return ~ to the battlefield transformed under its owner's control".into(),
        Effect::Awaken { count, .. } => format!("awaken {}", render_value(count)),
        Effect::Backup {
            target,
            count,
            abilities,
        } => format!(
            "put {} +1/+1 counters on {}. If that's another creature, it also gains {} until end of turn",
            render_value(count),
            render_target_filter(&target.filter),
            abilities
                .iter()
                .map(render_ability)
                .collect::<Vec<_>>()
                .join(" and ")
        ),
        Effect::EmpowerJace { count, .. } => format!("empower Jace {}", render_value(count)),
        Effect::Assimilate { target } => format!("assimilate {}", render_affected(target)),
        Effect::ReturnEarthbent => "return that land tapped".into(),
        Effect::Learn => "learn".into(),
        Effect::Detain { target } => format!("detain {}", render_affected(target)),
        Effect::Monstrosity { count } => format!("monstrosity {}", render_value(count)),
        Effect::Proliferate => "proliferate".into(),
        Effect::Populate => "populate".into(),
        Effect::KeywordCounters { keyword, count } => {
            format!("{} {}", keyword.name(), render_value(count))
        }
        Effect::Exploit => "you may sacrifice a creature".into(),
        Effect::Encode => "you may encode ~ on a creature you control".into(),
        Effect::Myriad => {
            "for each other opponent you may create a tapped attacking token copy".into()
        }
        Effect::Bolster { count } => format!("bolster {}", render_value(count)),
        Effect::Support { target } => format!("support {}", target.count),
        Effect::Adapt { count } => format!("adapt {}", render_value(count)),
        Effect::Amass { subtype, count } => format!("amass {subtype}s {}", render_value(count)),
        Effect::ExileHaunting { target } => {
            format!("exile ~ haunting {}", render_affected(target))
        }
        Effect::Goad { target } => format!("goad {}", render_affected(target)),
        Effect::EachPlayerLosesLifeUnless { life, .. } => {
            format!("each player loses {} life unless they pay", render_value(life))
        }
        Effect::EnterCombat { object, entry } => match entry {
            mtg_ir::effect::CombatEntry::Attacking { tapped, .. } => format!(
                "put {} onto the battlefield {}attacking",
                render_affected(object),
                if *tapped { "tapped and " } else { "" }
            ),
            mtg_ir::effect::CombatEntry::Tapped => {
                format!("{} enters tapped", render_affected(object))
            }
            mtg_ir::effect::CombatEntry::Blocking { attacker } => format!(
                "put {} onto the battlefield blocking {}",
                render_affected(object),
                render_target_spec(attacker)
            ),
        },
        Effect::ReselectAttack { target } => {
            format!("reselect what {} is attacking", render_affected(target))
        }
        Effect::ExileFaceDown { target } => format!("exile {} face down", render_affected(target)),
        Effect::ReturnExiledWith { to } => format!("return cards exiled with this to {to:?}"),
        Effect::MayCastExiled { .. } => "may cast the exiled card".into(),
        Effect::TurnStructure { change } => format!("turn structure {change:?}"),
        Effect::PlayCardIfAble { player, from } => format!(
            "{} {}. If it's a land card, {who} puts it onto the battlefield. Otherwise, {who} casts it without paying its mana cost if able",
            render_player(player),
            match from {
                CardToPlay::RandomInHand => "reveals a card at random from their hand",
                CardToPlay::TopOfLibrary => "exiles the top card of their library",
            },
            who = "the player",
        ),
        Effect::DiscardHand { player } => format!("{} discard hand", render_player(player)),
        Effect::GrantToCards { cards, abilities } => format!(
            "{} gains {} until end of turn",
            render_affected(cards),
            abilities.iter().map(render_ability).collect::<Vec<_>>().join(", ")
        ),
        Effect::CastForMadness { cost } | Effect::CastForMiracle { cost } => format!("cast it for {}", cost.iter().map(render_cost).collect::<Vec<_>>().join(", ")),
        Effect::PutInLibrary { target, position } => format!(
            "put {} into library {:?}",
            render_target_spec(target),
            position
        ),
        Effect::PreventAllDamageFrom { target, .. } => {
            format!("prevent all damage from {}", render_target_spec(target))
        }
        Effect::AttachCreatedToken { target } => {
            format!("attach the token to {}", render_target_spec(target))
        }
        Effect::UnearthSource => "unearth ~".into(),
        Effect::TokenOfSource(TokenOfSource::Embalmed) => "embalm ~".into(),
        Effect::TokenOfSource(TokenOfSource::Eternalized) => "eternalize ~".into(),
        Effect::TokenOfSource(TokenOfSource::Encored) => "encore ~".into(),
        Effect::SacrificeEncored(_) => "sacrifice the encored tokens".into(),
        Effect::SacrificeAtTheEndStep { .. } => {
            "sacrifice them at the beginning of the next end step".into()
        }
        Effect::Firebend { count } => format!("add {} {{r}}", render_value(count)),
        Effect::GiveGift(gift) => format!("give {}", gift.words()),
        Effect::AttachToCreatedToken => "attach ~ to the token".into(),
        Effect::Unattach => "unattach ~".into(),
        Effect::Transform { target } => format!("transform {}", render_affected(target)),
        Effect::BecomeCopy { .. } => "becomes a copy of a target".to_string(),
        Effect::CopyForEachCouldTarget { spell, .. } => format!(
            "copy {} for each other object it could target",
            render_affected(spell)
        ),
        Effect::CopyWithTarget { spell, new_target } => format!(
            "copy {}. the copy targets {}",
            render_affected(spell),
            render_target_spec(new_target)
        ),
        Effect::CastCopy {
            cards,
            without_paying,
            transformed,
        } => format!(
            "cast a copy of {}{}{}",
            render_affected(cards),
            if *transformed { " transformed" } else { "" },
            if *without_paying {
                " without paying its mana cost"
            } else {
                ""
            }
        ),
        Effect::NoteCardName { card } => {
            format!("note the name of {}", render_affected(card))
        }
        Effect::CastNotedCopy { without_paying } => format!(
            "cast a copy of the card with the noted name{}",
            if *without_paying {
                " without paying its mana cost"
            } else {
                ""
            }
        ),
        Effect::CastCopyByName {
            name,
            without_paying,
        } => format!(
            "cast a copy of {name}{}",
            if *without_paying {
                " without paying its mana cost"
            } else {
                ""
            }
        ),
        Effect::CastExiled {
            transformed,
            without_paying,
            ..
        } => format!(
            "cast it{}{}",
            if *transformed { " transformed" } else { "" },
            if *without_paying {
                " without paying its mana cost"
            } else {
                ""
            }
        ),
        Effect::Flip { target } => format!("flip {}", render_affected(target)),
        Effect::Meld { partner, into } => format!("exile this and {partner}, then meld them into {into}"),
        Effect::BecomeSolved => "this case becomes solved".into(),
        Effect::RestartGame {
            leave_in_exile,
            then_battlefield,
        } => {
            let mut text = "restart the game".to_string();
            if let Some(f) = leave_in_exile {
                text.push_str(&format!(", leaving in exile all {}", render_filter(f)));
                if *then_battlefield {
                    text.push_str(", then put those cards onto the battlefield under your control");
                }
            }
            text
        }
        Effect::BecomeDayNight { night, from_other } => match (*night, *from_other) {
            (true, false) => "it becomes night".into(),
            (false, false) => "it becomes day".into(),
            (true, true) => "day becomes night".into(),
            (false, true) => "night becomes day".into(),
        },
        Effect::BecomeMonarch { player } => {
            format!("{} become the monarch", render_player(player))
        }
        Effect::TakeInitiative { player } => {
            format!("{} take the initiative", render_player(player))
        }
        Effect::IncreaseSpeed { player } => match render_player(player).as_str() {
            "" => "your speed increases by 1".into(),
            who => format!("the speed of {who} increases by 1"),
        },
        Effect::RadiationCheck { player } => {
            let who = render_player(player);
            let act = "mill a card for each rad counter, then lose 1 life and take off a rad counter for each nonland card milled";
            if who.is_empty() { act.to_string() } else { format!("{who} {act}") }
        }
        Effect::ControlPlayer { player } => format!(
            "you control {} during that player's next turn",
            render_player(player)
        ),
        Effect::EndTurnOrPhase { combat_only } => {
            if *combat_only {
                "end the combat phase".into()
            } else {
                "end the turn".into()
            }
        }
        Effect::SetPrepared { target, prepared } => format!(
            "{} becomes {}",
            render_affected(target),
            if *prepared { "prepared" } else { "unprepared" }
        ),
        Effect::StationCounters => {
            "put charge counters on this equal to the power of the creature tapped".into()
        }
        Effect::Flicker {
            target,
            under_your_control,
        } => format!(
            "exile {}, then return it to the battlefield under {} control",
            render_affected(target),
            if *under_your_control {
                "your"
            } else {
                "its owner's"
            }
        ),
        Effect::OpenAttraction => "open an attraction".into(),
        Effect::ReturnToHand { target } => {
            format!("return {} to its owner's hand", render_affected(target))
        }
        Effect::PutOnTopOfLibrary { target } => format!(
            "put {} on top of its owner's library",
            render_affected(target)
        ),
        Effect::SetClassLevel { level } => format!("this class's level becomes {level}"),
        Effect::UnlockDoor { target } => format!("unlock a locked door of {}", render_affected(target)),
        Effect::LockDoor { target } => format!("lock an unlocked door of {}", render_affected(target)),
        Effect::Manifest { kind, count, .. } => match kind {
            mtg_ir::effect::ManifestKind::Manifest => format!(
                "manifest the top {} card of your library",
                render_value(count)
            ),
            mtg_ir::effect::ManifestKind::ManifestDread => "manifest dread".into(),
            mtg_ir::effect::ManifestKind::Cloak => {
                format!("cloak the top {} card of your library", render_value(count))
            }
        },
        Effect::TurnFaceDown { target } => format!("turn {} face down", render_affected(target)),
        Effect::TurnFaceUp { target } => format!("turn {} face up", render_affected(target)),
        Effect::RevealFaceDown {
            target,
            if_type,
            optional,
        } => match if_type {
            Some(ct) => format!(
                "reveal {}. If it's a {} card, {}turn it face up",
                render_affected(target),
                format!("{ct:?}").to_lowercase(),
                if *optional { "you may " } else { "" }
            ),
            None => format!("reveal {}", render_affected(target)),
        },
        Effect::PutExiledToGraveyard { owner } => format!(
            "put a card {} owns from exile into its owner's graveyard",
            render_player_filter(owner)
        ),
        Effect::EachPlayerChoosesParty => {
            "each player chooses a party from among creatures they control, then sacrifices the rest".to_string()
        }
        Effect::SeparateIntoPiles {
            count,
            opponent_separates,
        } => format!(
            "reveal the top {count} cards. {} separates them into two piles",
            if *opponent_separates { "an opponent" } else { "you" }
        ),
        Effect::Modal(modes) => render_modes(modes),
        Effect::FlipCoin { .. } => "flip a coin".into(),
        Effect::RollDie { dice, .. } => format!("roll {} dice", dice.len()),
        Effect::RerollStoredDice { .. } => "reroll stored dice".into(),
        Effect::GameResult { player, result } => {
            use mtg_ir::effect::GameResultKind;
            match result {
                GameResultKind::Win => format!("{} win the game", render_player(player)),
                GameResultKind::Lose => format!("{} lose the game", render_player(player)),
                GameResultKind::Draw => "the game is a draw".to_string(),
            }
        }
        Effect::GivePlayerCounters {
            player,
            counter,
            count,
        } => format!(
            "{} get {} {} counter",
            render_player(player),
            render_value(count),
            counter_word(*counter)
        ),
        Effect::SacrificeChoice {
            player,
            filter,
            count,
        } => format!(
            "{} sacrifice {} {}{}",
            render_player(player),
            render_value(count),
            render_filter(filter),
            if *player == PlayerRef::You {
                ""
            } else {
                " of their choice"
            }
        ),
    }
}

fn render_exceptions(mods: &[ContinuousModification]) -> String {
    render_modifications(mods)
        .split(" and ")
        .map(|part| match part.strip_prefix("be ") {
            Some(rest) => format!("a {rest}"),
            None => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" and ")
}

fn render_modifications(mods: &[ContinuousModification]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < mods.len() {
        let grant = |m: &ContinuousModification| match m {
            ContinuousModification::AddKeyword(k) => Some(k.name().to_string()),
            ContinuousModification::AddAbility(a) => Some(render_ability(a)),
            _ => None,
        };
        if let Some(first) = grant(&mods[i]) {
            let mut names = vec![first];
            while let Some(next) = mods.get(i + 1).and_then(grant) {
                names.push(next);
                i += 1;
            }
            parts.push(format!("have {}", names.join(" ")));
        } else if let Some(first) = be_words(&mods[i]) {
            let mut words = vec![first];
            while let Some(next) = mods.get(i + 1).and_then(be_words) {
                words.push(next);
                i += 1;
            }
            parts.push(format!("be {}", words.join(" ")));
        } else {
            parts.push(render_modification(&mods[i]));
        }
        i += 1;
    }
    parts.join(" and ")
}

fn be_words(m: &ContinuousModification) -> Option<String> {
    match m {
        ContinuousModification::AddType(t) | ContinuousModification::SetType(t) => {
            Some(type_word(*t).to_string())
        }
        ContinuousModification::AddSubtype(s)
        | ContinuousModification::SetSubtype(s)
        | ContinuousModification::SetCreatureType(s) => Some(s.to_lowercase()),
        ContinuousModification::AddColor(c) => Some(color_word(*c).to_string()),
        ContinuousModification::SetColors(cs) => Some(
            cs.iter()
                .map(|c| color_word(*c))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

fn render_modification(m: &ContinuousModification) -> String {
    match m {
        ContinuousModification::RemoveType(t) => format!("isn't a {}", type_word(*t)),
        ContinuousModification::Copy { .. } => "become a copy".into(),
        ContinuousModification::ChangeController(_) => "gain control".into(),
        ContinuousModification::TextChange { from, to } => format!("change {from} to {to}"),
        ContinuousModification::AddType(t) | ContinuousModification::SetType(t) => {
            format!("be {}", type_word(*t))
        }
        ContinuousModification::AddSubtype(s)
        | ContinuousModification::SetSubtype(s)
        | ContinuousModification::SetCreatureType(s) => {
            format!("be {}", s.to_lowercase())
        }
        ContinuousModification::AddColor(c) => format!("be {}", color_word(*c)),
        ContinuousModification::SetColors(cs) => format!(
            "be {}",
            cs.iter()
                .map(|c| color_word(*c))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        ContinuousModification::ChooseColorBeforeGame => {
            "before the game begins choose a color".into()
        }
        ContinuousModification::AddKeyword(k) => format!("have {}", k.name()),
        ContinuousModification::RemoveKeyword(k) => format!("lose {}", k.name()),
        ContinuousModification::CantHaveKeyword(k) => format!("can't have {}", k.name()),
        ContinuousModification::CantHaveCounters(_) => "can't have counters put on it".into(),
        ContinuousModification::CastableFromGraveyardFor(keyword) => format!(
            "you may cast that from your graveyard using its {} ability",
            keyword.name()
        ),
        ContinuousModification::CastableFromGraveyard => {
            "you may cast that from your graveyard".into()
        }
        ContinuousModification::CantBeCopied => "can't be copied".into(),
        ContinuousModification::CantBeCountered => "can't be countered".into(),
        ContinuousModification::CantGainLife(_) => "can't gain life".into(),
        ContinuousModification::CantLoseLife(_) => "can't lose life".into(),
        ContinuousModification::CantDraw(_) => "can't draw cards".into(),
        ContinuousModification::CantDrawMoreThanOne(_) => {
            "can't draw more than one card each turn".into()
        }
        ContinuousModification::LoseTapActivatedAbilities => "lose this ability".into(),
        ContinuousModification::DoubleCountersYouPut(counter) => format!(
            "if you would put one or more {}counters on a permanent, put twice that many instead",
            counter.map_or(String::new(), |c| format!("{} ", counter_word(c)))
        ),
        ContinuousModification::PutLandAsYouCascade => {
            "as you cascade, you may put a land card from among the exiled cards onto the battlefield tapped".into()
        }
        ContinuousModification::RevealFirstDraw => {
            "you may reveal the first card you draw each turn as you draw it".into()
        }
        ContinuousModification::SpendManaAsAnyColor => {
            "you may spend mana as though it were mana of any color".into()
        }
        ContinuousModification::PlayerKeyword(k) => format!("you have {}", k.name()),
        ContinuousModification::AddAbility(a) => format!("have {}", render_ability(a)),
        ContinuousModification::LoseAllAbilities => "lose all abilities".into(),
        ContinuousModification::HasStickerAbilities => {
            "have all abilities of ability stickers on other permanents you own".into()
        }
        ContinuousModification::SetPtCda { power, toughness } => {
            if power == toughness {
                format!(
                    "power and toughness are each equal to {}",
                    render_value(power)
                )
            } else {
                format!(
                    "power is equal to {} and toughness is equal to {}",
                    render_value(power),
                    render_value(toughness)
                )
            }
        }
        ContinuousModification::SetToughness(toughness) => {
            format!("have base toughness {}", render_value(toughness))
        }
        ContinuousModification::SetPt { power, toughness } => format!(
            "have base power and toughness {}/{}",
            render_value(power),
            render_value(toughness)
        ),
        ContinuousModification::ModifyPt { power, toughness } => {
            format!("get {}", render_pt(*power, *toughness))
        }
        ContinuousModification::ModifyPtValue { power, toughness } => {
            let split = |v: &Value| match v {
                Value::Product(k, per) => match k.as_ref() {
                    Value::Fixed(q) => (q.to_i64().unwrap_or(0), render_value(per)),
                    _ => (1, render_value(v)),
                },
                Value::Fixed(q) if q.is_zero() => (0, String::new()),
                other => (1, render_value(other)),
            };
            let (p, per_p) = split(power);
            let (t, per_t) = split(toughness);
            let per = if per_p.is_empty() { per_t } else { per_p };
            format!("get {} {per}", render_pt(p as i32, t as i32))
        }
        ContinuousModification::SwitchPt => "switch power and toughness".into(),
        ContinuousModification::CantAttack => "can't attack".into(),
        ContinuousModification::CantAttackAlone => "can't attack alone".into(),
        ContinuousModification::CantAttackPlayer(p) => {
            let who = match p {
                PlayerRef::You => "you".into(),
                other => render_player(other),
            };
            format!("can't attack {who}")
        }
        ContinuousModification::CantBlock => "can't block".into(),
        ContinuousModification::CantCrew => "can't crew vehicles".into(),
        ContinuousModification::CrewsAs(power) => render_crews_as(power),
        ContinuousModification::CantBeBlocked => "can't be blocked".into(),
        ContinuousModification::DoesntUntap => "doesn't untap during your untap step".into(),
        ContinuousModification::BlockTax { generic } => {
            format!("creatures can't block unless their controller pays {generic} for each")
        }
        ContinuousModification::BlocksSourceIfAble => "blocks ~ if able".into(),
        ContinuousModification::BlocksEachCombatIfAble => "blocks each combat if able".into(),
        ContinuousModification::AttackTax { generic, .. } => {
            format!("creatures can't attack you unless their controller pays {generic} for each")
        }
        ContinuousModification::AdditionalLandPlays(n) => {
            format!("you may play {n} additional lands on each of your turns")
        }
        ContinuousModification::ExtraVotes { count, optional } => format!(
            "while voting you {} {count} additional",
            if *optional { "may vote" } else { "get votes" }
        ),
        ContinuousModification::ExtraVillainousChoice(n) => {
            format!("face a villainous choice {n} additional time(s)")
        }
        ContinuousModification::MayExertAsItAttacks => {
            "you may exert this creature as it attacks".into()
        }
        ContinuousModification::SurveilBonus(n) => {
            format!("you may look at {n} additional cards each time you surveil")
        }
        ContinuousModification::LookAtTopOfLibrary => {
            "you may look at the top card of your library any time".into()
        }
        ContinuousModification::DiscardToLibraryTop => {
            "if an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard".into()
        }
        ContinuousModification::PlotOnLibraryTop => {
            "the top card of your library has plot. The plot cost is equal to its mana cost".into()
        }
        ContinuousModification::MayPlotFromLibraryTop => {
            "you may plot nonland cards from the top of your library".into()
        }
        ContinuousModification::RevealTopOfLibrary => {
            "play with the top card of your library revealed".into()
        }
        ContinuousModification::MayCastFromLibraryTop => {
            "you may cast spells from the top of your library".into()
        }
        ContinuousModification::AttacksEachCombatIfAble => "attacks each combat if able".into(),
        ContinuousModification::CostReduction(mc) => {
            format!("costs {} less to cast", render_mana(mc))
        }
        ContinuousModification::CostReductionGeneric(v) => {
            format!("costs {{X}} less to cast, {}", render_value(v))
        }
        ContinuousModification::CostIncrease(mc) => {
            format!("costs {} more to cast", render_mana(mc))
        }
        ContinuousModification::CounterLimit { counter, max } => {
            format!(
                "can't have more than {max} {} counters on it",
                counter_word(*counter)
            )
        }
        ContinuousModification::LinkedTrigger { .. } => "a linked triggered ability".into(),
        ContinuousModification::EntersWithCounters { counter, .. } => {
            format!(
                "enters with additional {} counters on it",
                counter_word(*counter)
            )
        }
        ContinuousModification::IfCopyHasType {
            card_type,
            modifications,
        } => {
            let inner: Vec<String> = modifications.iter().map(render_modification).collect();
            format!("if it's a {card_type:?}, it {}", inner.join(" and "))
        }
        ContinuousModification::CantBeBlockedByMoreThanOne => {
            "can't be blocked by more than one creature".into()
        }
        ContinuousModification::AddAllCreatureTypes => "be every creature type".into(),
        ContinuousModification::CastFromGraveyard { .. } => {
            "be cast from the graveyard".to_string()
        }
        ContinuousModification::SetName(name) => format!("be named {name}"),
        ContinuousModification::AddNameWord { word, .. } => format!("have {word} in its name"),
        ContinuousModification::SpellsCastGain(gains) => format!("have {}", render_gains(gains)),
        ContinuousModification::AddAllCreatureNames => {
            "have all names of nonlegendary creature cards in addition to its name".into()
        }
        ContinuousModification::ReplaceRulesText(_) => "have another object's rules text".into(),
        ContinuousModification::FullTextOfTopGraveyardCreature => {
            "have the full text of the creature card on top of your graveyard".into()
        }
        ContinuousModification::CopyChosenObject => "be a copy of the chosen object".into(),
        ContinuousModification::CantCastSpells(_) => "can't cast".into(),
        ContinuousModification::CastAsThoughFlash => "may be cast as though it had flash".into(),
        ContinuousModification::CastOnlyDuring(_) => "can be cast only at some times".into(),
        ContinuousModification::ActivateAgain {
            keyword,
            more: Some(_),
        } => format!(
            "{} ability of permanents you control can be activated an additional time",
            keyword.name()
        ),
        ContinuousModification::ActivateAgain { keyword, .. } => format!(
            "you may activate {} abilities as though they haven't been activated",
            keyword.name()
        ),
        ContinuousModification::KeywordCostChange {
            keyword,
            generic,
            increase,
            payer,
        } => format!(
            "{} costs {} cost {{{generic}}} {}",
            keyword.name(),
            match payer {
                PlayerFilter::You => "you pay",
                PlayerFilter::Opponent => "your opponents pay",
                _ => "",
            },
            if *increase { "more" } else { "less" }
        ),
        ContinuousModification::CardsHave {
            zone, abilities, ..
        } => format!(
            "cards in {zone:?} have {}",
            abilities
                .iter()
                .map(render_ability)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ContinuousModification::CantActivateAbilities {
            keyword: Some(keyword),
            ..
        } => format!("{} abilities can't be activated", keyword.name()),
        ContinuousModification::CantActivateAbilities { .. } => {
            "abilities can't be activated".into()
        }
        ContinuousModification::CastFromFaceDownExile => {
            "may be cast from among face-down exiled cards".into()
        }
        ContinuousModification::DelayedWhenCastFromFaceDownExile(ability) => format!(
            "if you do, at the beginning of the next end step, {}",
            render_triggered_body(ability)
        ),
        ContinuousModification::TriggersAdditionalTime { .. } => {
            "triggered abilities trigger an additional time".into()
        }
        ContinuousModification::ActivationCostChange {
            keyword: Some(keyword),
            increase,
            ..
        } => format!(
            "{} abilities cost {} to activate",
            keyword.name(),
            if *increase { "more" } else { "less" }
        ),
        ContinuousModification::ActivationCostChange { increase, .. } => {
            if *increase {
                "activated abilities cost more to activate".into()
            } else {
                "activated abilities cost less to activate".into()
            }
        }
        ContinuousModification::LoyaltyCostChange { delta } => {
            format!("loyalty abilities cost an additional {delta:+} to activate")
        }
        ContinuousModification::CantEnterBattlefield => "can't enter the battlefield".into(),
        ContinuousModification::SpendManaAsAnyType => {
            "may spend mana as though it were mana of any type".into()
        }
        ContinuousModification::GoadedBy(_) => "is goaded".into(),
        ContinuousModification::AttacksPlayerIfAble(_) => "attacks that player if able".into(),
        ContinuousModification::Detained => "is detained".into(),
        ContinuousModification::CantBeRegenerated => "can't be regenerated".into(),
        ContinuousModification::CantTransform => "can't transform".into(),
        ContinuousModification::CantBeBeamedUp => "can't be beamed up".into(),
        ContinuousModification::CantPhaseIn => "permanents can't phase in".into(),
        ContinuousModification::StaticRegenerate => {
            "if it would be destroyed, regenerate it".into()
        }
        ContinuousModification::PlayerKeywordWith(ka) => {
            format!("you have {}", render_keyword_ability(ka))
        }
        ContinuousModification::MayBlockCreaturesWith(kind) => {
            format!("may block creatures with {}", kind.name())
        }
        ContinuousModification::AsThoughWithout { keyword, for_you } => {
            let what = match keyword.kind {
                KeywordId::Defender => "can attack",
                KeywordId::Landwalk => "can be blocked",
                _ if *for_you => "can be the target of spells and abilities you control",
                _ => "can be the target of spells and abilities",
            };
            format!(
                "{what} as though it didn't have {}",
                render_keyword_ability(keyword)
            )
        }
        ContinuousModification::KeywordsAmong {
            kinds,
            card_type,
            place,
        } => {
            let names: Vec<_> = kinds.iter().map(|kind| kind.name()).collect();
            let place = match place {
                mtg_ir::continuous::KeywordPlace::YouControl => "you control",
                mtg_ir::continuous::KeywordPlace::YourGraveyard => "in your graveyard",
                mtg_ir::continuous::KeywordPlace::AnyGraveyard => "in a graveyard",
                mtg_ir::continuous::KeywordPlace::ExiledWithSource => "exiled with this",
            };
            let noun = card_type.map_or_else(|| "card".to_string(), |t| format!("{t:?}"));
            format!("have {} if a {noun} {place} has it", names.join(", "))
        }
        ContinuousModification::ProtectionKeep(keep) => match keep {
            mtg_ir::keyword::ProtectionKeep::SelfAura => {
                "this effect doesn't remove this Aura".into()
            }
            mtg_ir::keyword::ProtectionKeep::AllAuras => {
                "this effect doesn't remove Auras already attached to it".into()
            }
            mtg_ir::keyword::ProtectionKeep::AlreadyAttachedControlled => {
                "this effect doesn't remove Auras and Equipment you control already attached to it"
                    .into()
            }
        },
    }
}

fn keyword_action_words(action: mtg_ir::KeywordAction) -> &'static str {
    use mtg_ir::KeywordAction as Action;
    match action {
        Action::OpenAttraction => "open an attraction",
        Action::ManifestDread => "manifest dread",
        Action::RingTempts => "the ring tempts you",
        Action::Behold => "behold",
        Action::CollectEvidence => "collect evidence",
        Action::Forage => "forage",
        Action::Discover => "discover",
        Action::Blight => "blight",
        Action::Airbend => "airbend",
        Action::Earthbend => "earthbend",
        Action::Waterbend => "waterbend",
        Action::Firebend => "firebend",
        Action::GiveGift => "give a gift",
        Action::Mill => "mill",
    }
}

fn render_keyword_action_event(action: mtg_ir::KeywordAction, player: &PlayerFilter) -> String {
    let words = keyword_action_words(action);
    if action == mtg_ir::KeywordAction::RingTempts {
        return words.to_string();
    }
    format!("{} {words}", render_player_filter(player))
}

fn render_payment(c: &Cost) -> String {
    match c {
        Cost::PayLife(_)
        | Cost::CollectEvidence(_)
        | Cost::Forage
        | Cost::ExileOthersFromGraveyard(_)
        | Cost::Blight(_)
        | Cost::Waterbend(_) => render_cost(c),
        other => format!("pay {}", render_cost(other)),
    }
}

pub fn render_costs(costs: &[Cost]) -> String {
    let costs: Vec<_> = costs.iter().map(render_cost).collect();
    costs.join(", ")
}

fn render_cost(c: &Cost) -> String {
    match c {
        Cost::Mana(mc) => render_mana(mc),
        Cost::GenericMana(v) => format!("{{X}}, where X is {}", render_value(v)),
        Cost::Tap => "{T}".into(),
        Cost::SacrificeSelf => "sacrifice ~".into(),
        Cost::SacrificeGranter => "sacrifice ~granter".into(),
        Cost::ExileSelfFromGraveyard => "exile ~ from your graveyard".into(),
        Cost::DiscardSelf => "discard this card".into(),
        Cost::RevealSelfFromHand => "reveal this card from your hand".into(),
        Cost::Mill(1) => "mill a card".into(),
        Cost::Mill(n) => format!("mill {n} cards"),
        Cost::Behold {
            quality, or_pay, ..
        } => match or_pay {
            Some(mc) => format!("behold a {quality} or pay {}", render_mana(mc)),
            None => format!("you may behold a {quality}"),
        },
        Cost::MayExileFromGraveyard { filter, max } => format!(
            "you may exile {} {} from your graveyard",
            max.map_or("any number of".into(), |n| format!("up to {n}")),
            render_filter(filter)
        ),
        Cost::Sacrifice { filter, count } => {
            format!(
                "sacrifice {} {}",
                render_value(count),
                render_filter(filter)
            )
        }
        Cost::PayLife(v) => format!("pay {} life", render_value(v)),
        Cost::Loyalty(n) => {
            if *n > 0 {
                format!("+{n}")
            } else {
                format!("{n}")
            }
        }
        Cost::Crew(n) => format!("crew {n}"),
        Cost::Saddle(n) => format!("saddle {n}"),
        Cost::Waterbend(mc) => format!("waterbend {}", render_mana(mc)),
        Cost::RemoveCounters { counter, count } => format!(
            "remove {} {} counters from this",
            render_value(count),
            counter_word(*counter)
        ),
        Cost::PerCounter { counter, cost } => format!(
            "{} for each {} counter on it",
            render_cost(cost),
            counter_word(*counter)
        ),
        Cost::CollectEvidence(amount) => format!("collect evidence {amount}"),
        Cost::Forage => "forage".into(),
        Cost::ExileOthersFromGraveyard(count) => {
            format!("exile {count} other cards from your graveyard")
        }
        Cost::Blight(count) => format!("blight {count}"),
        Cost::Optional { cost, or_pay } => match or_pay {
            Some(mana) => format!("{} or pay {}", render_cost(cost), render_mana(mana)),
            None => format!("you may {}", render_cost(cost)),
        },
        Cost::HandCard { filter, action } => {
            let (verb, place) = match action {
                HandCardAction::Discard => ("discard", ""),
                HandCardAction::Reveal => ("reveal", ""),
                HandCardAction::Exile => ("exile", " from your hand"),
            };
            format!("{verb} a {} card{place}", render_filter(filter))
        }
        Cost::TapUntapped { filter, count } => format!(
            "tap {} untapped {}",
            render_value(count),
            render_filter(filter)
        ),
        Cost::ReturnToHand { filter, count } => format!(
            "return {} {} to its owner's hand",
            render_value(count),
            render_filter(filter)
        ),
        Cost::Craft {
            materials,
            min,
            max,
        } => {
            let count = match max {
                Some(max) if max == min => min.to_string(),
                _ => format!("{min} or more"),
            };
            let what = match materials {
                Filter::And(all) if all.is_empty() => String::new(),
                other => format!(" {}", render_filter(other)),
            };
            format!(
                "exile ~, exile {count}{what} from among permanents you control and cards in your graveyard"
            )
        }
        Cost::Champion { filter } => format!("exile {} you control", render_filter(filter)),
        Cost::DiscardCard(v) => format!("discard {} card", render_value(v)),
        Cost::Morph(costs) => format!("morph {}", render_costs(costs)),
        Cost::Megamorph(costs) => format!("megamorph {}", render_costs(costs)),
        Cost::Disguise(costs) => format!("disguise {}", render_costs(costs)),
        Cost::Mutate(mc) => format!("mutate {}", render_mana(mc)),
        Cost::Teamwork(power) => format!("tap creatures with total power {power} or more"),
        Cost::PromiseGift(gift) => gift.words().into(),
        Cost::Station => "tap another untapped creature you control".into(),
        Cost::Untap => "{Q}".into(),
        Cost::ExertSelf => "exert this permanent".into(),
        Cost::PayPlayerCounters { kind, count } => {
            format!(
                "pay {} {} counters",
                render_value(count),
                counter_word(*kind)
            )
        }
        Cost::ManaCostOf(of) => format!("{} mana cost", render_obj_ref(of)),
    }
}

fn names_opponent_filter(f: &Filter) -> bool {
    match f {
        Filter::Controller(TargetController::Opponent) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(names_opponent_filter),
        _ => false,
    }
}

fn render_condition(c: &Condition) -> String {
    match c {
        Condition::Compare { lhs, cmp, rhs } => format!(
            "{} is {}",
            render_value(lhs),
            render_cmp(*cmp, &render_value(rhs))
        ),
        Condition::ControlCount {
            filter,
            cmp: Cmp::Equal,
            count: Value::Fixed(q),
        } if q.is_zero() => {
            if names_opponent_filter(filter) {
                format!("no {}", render_filter(filter))
            } else {
                format!("you control no {}", render_filter(filter))
            }
        }
        Condition::ControlCount { filter, cmp, count } => format!(
            "you control {} {}",
            render_count_cmp(*cmp, &render_value(count)),
            render_filter(filter)
        ),
        Condition::YourTurn => "it's your turn".into(),
        Condition::YouControl(f) => format!("you control {}", render_filter(f)),
        Condition::TargetsMatch(f) => format!("that targets {}", render_filter(f)),
        Condition::ObjectMatches { filter, .. } => format!("that is {}", render_filter(filter)),
        Condition::Not(inner) => format!("not {}", render_condition(inner)),
        Condition::LifeTotal { player, cmp, value } => format!(
            "{} have {} life",
            render_player(player),
            render_cmp(*cmp, &render_value(value)).replace("or greater", "or more")
        ),
        Condition::ClassLevel { min } => format!("this class is level {min} or greater"),
        Condition::Solved => "this case is solved".into(),
        Condition::All(all) => all
            .iter()
            .map(render_condition)
            .collect::<Vec<_>>()
            .join(" and "),
        Condition::CounterRange { counter, min, max } => match max {
            Some(max) => format!("it has {min} to {max} {} counters", counter_word(*counter)),
            None => format!("it has {min} or more {} counters", counter_word(*counter)),
        },
        Condition::HasCounter { counter, .. } => {
            format!("that have {} counter on that", counter_word(*counter))
        }
        Condition::AttackedThisTurn => "you attacked this turn".into(),
        Condition::HadToAttack => "it had to attack".into(),
        Condition::AllTriggerConditionsThisTurn => {
            "all of those conditions happened this turn".into()
        }
        Condition::WasKicked { with, times } => {
            let with = with.as_ref().map_or(String::new(), |cost| {
                format!(
                    " with its {} kicker",
                    cost.iter().map(render_cost).collect::<Vec<_>>().join(", ")
                )
            });
            let times = if *times > 1 {
                format!(" {times} times")
            } else {
                String::new()
            };
            format!("it was kicked{with}{times}")
        }
        Condition::WasCastFor(keyword) => format!("its {} cost was paid", keyword.name()),
        Condition::AdditionalCostPaid { action } => match action {
            Some(mtg_ir::KeywordAction::CollectEvidence) => "evidence was collected".into(),
            Some(action) => format!("{} was the additional cost", keyword_action_words(*action)),
            None => "this spell's additional cost was paid".into(),
        },
        Condition::PaidAsEntered => "you paid as it entered".into(),
        Condition::CanMeldWith { partner } => {
            format!("you both own and control ~ and a creature named {partner}")
        }
        Condition::WonClash => "you win".into(),
        Condition::WonVote { choice, or_tied } => format!(
            "{choice} gets more votes{}",
            if *or_tied { " or the vote is tied" } else { "" }
        ),
        Condition::Attached => "~ is attached to a creature".into(),
        Condition::Paired => "this creature is paired with another creature".into(),
        Condition::CanPair(_) => "both are unpaired".into(),
        Condition::Monstrous => "this creature is monstrous".into(),
        Condition::AsItTriggers(inner) => render_condition(inner),
        Condition::EchoDue => {
            "this permanent came under your control since your last upkeep began".into()
        }
        Condition::ChoseWord(word) => format!("you chose {word}"),
        Condition::AbilityResolvedThisTurn(n) => {
            format!("this is the {n}th time this ability has resolved this turn")
        }
        Condition::SourceInZone(zone) => format!("that is in {}", render_zone(*zone)),
        Condition::SourceNotInZones(zones) => {
            let names: Vec<_> = zones.iter().copied().map(render_zone).collect();
            format!("that is in any zone other than {}", names.join(" or "))
        }
    }
}

fn render_zone(z: ZoneKind) -> &'static str {
    match z {
        ZoneKind::Library => "library",
        ZoneKind::Hand => "hand",
        ZoneKind::Battlefield => "battlefield",
        ZoneKind::Graveyard => "graveyard",
        ZoneKind::Stack => "stack",
        ZoneKind::Exile => "exile",
        ZoneKind::Command => "command zone",
    }
}

fn render_damage_target(t: &DamageTargetFilter) -> String {
    match t {
        DamageTargetFilter::Any => String::new(),
        DamageTargetFilter::Player(p) => format!("to {}", render_player_filter(p)),
        DamageTargetFilter::Creature(Some(f)) => format!("to {}", render_filter(f)),
        DamageTargetFilter::Creature(None) => "to creature".into(),
        DamageTargetFilter::Planeswalker => "to planeswalker".into(),
        DamageTargetFilter::PlayerOrPlaneswalker => "to a player or planeswalker".into(),
        DamageTargetFilter::Battle => "to battle".into(),
    }
}

fn render_event(e: &EventPattern) -> String {
    match e {
        EventPattern::ZoneChange { filter, from, to } => {
            let f = render_filter(filter);
            match (from, to) {
                (None, Some(ZoneKind::Battlefield)) => format!("{f} enters"),
                (Some(ZoneKind::Battlefield), None) => format!("{f} leaves"),
                (None, Some(ZoneKind::Exile)) => format!("{f} is exiled"),
                (None, Some(ZoneKind::Graveyard)) => {
                    format!("{f} is put into graveyard from anywhere")
                }
                (a, b) => format!(
                    "{f} moves {} {}",
                    a.map(render_zone).unwrap_or(""),
                    b.map(render_zone).unwrap_or("")
                ),
            }
        }
        EventPattern::Dies { filter } => format!("{} dies", render_filter(filter)),
        EventPattern::SpellCast {
            filter,
            caster,
            order,
            from_zone,
        } => {
            let mut s = format!("{} cast", render_player_filter(caster));
            match order {
                Some(1) => s.push_str(" first"),
                Some(2) => s.push_str(" second"),
                Some(n) => s.push_str(&format!(" {n}")),
                None => {}
            }
            s.push_str(&format!(" spell {}", render_spell_filter(filter)));
            if order.is_some() {
                s.push_str(" each turn");
            }
            if let Some(z) = from_zone {
                s.push_str(&format!(" from {}", render_zone(*z)));
            }
            s
        }
        EventPattern::SpellCopied { filter } => {
            format!("spell {} copied", render_spell_filter(filter))
        }
        EventPattern::AbilityActivated { filter, not_mana } => {
            let mut s = format!("{} ability activated", render_filter(filter));
            if *not_mana {
                s.push_str(" that isn't a mana ability");
            }
            s
        }
        EventPattern::KeywordActivated {
            player,
            keyword,
            of,
        } => format!(
            "{} activates a {} ability{}",
            render_player_filter(player),
            keyword.name(),
            of.as_ref()
                .map(|of| format!(" of {}", render_filter(of)))
                .unwrap_or_default()
        ),
        EventPattern::KeywordDone {
            keyword,
            filter,
            other,
        } => format!(
            "{} does its {}{}",
            render_filter(filter),
            keyword.name(),
            other
                .as_ref()
                .map(|other| format!(" with {}", render_filter(other)))
                .unwrap_or_default()
        ),
        EventPattern::Attacks { filter, alone } => {
            let mut s = format!("{} attacks", render_filter(filter));
            if *alone {
                s.push_str(" alone");
            }
            s
        }
        EventPattern::AttacksWith {
            filter,
            others,
            count,
        } => format!(
            "{} and at least {count} other {} attack",
            render_filter(filter),
            render_filter(others)
        ),
        EventPattern::AttacksTarget { attacker, target } => {
            let t = match target {
                AttackTargetFilter::Any => String::new(),
                AttackTargetFilter::Player(p) => render_player_filter(p),
                AttackTargetFilter::Planeswalker => "planeswalker".into(),
                AttackTargetFilter::Battle => "battle".into(),
                AttackTargetFilter::PlayerWithMostLife => {
                    "the player with the most life or tied for most life".into()
                }
            };
            format!("{} attacks {t}", render_filter(attacker))
        }
        EventPattern::Blocks { blocker, attacker } => {
            let mut s = format!("{} blocks", render_filter(blocker));
            if let Some(a) = attacker {
                s.push_str(&format!(" {}", render_filter(a)));
            }
            s
        }
        EventPattern::BecomesBlocked {
            attacker,
            blocker,
            count,
        } => {
            let mut s = format!("{} becomes blocked", render_filter(attacker));
            if let Some(c) = count {
                match c.max {
                    Some(m) if m == c.min => s.push_str(&format!(" by exactly {m} creatures")),
                    _ => s.push_str(&format!(" by {} or more creatures", c.min)),
                }
            }
            if let Some(b) = blocker {
                s.push_str(&format!(" by {}", render_filter(b)));
            }
            s
        }
        EventPattern::DealsDamage {
            source,
            target,
            combat_only,
        } => format!(
            "{} deals {}damage {}",
            render_filter(source),
            if *combat_only { "combat " } else { "" },
            render_damage_target(target)
        ),
        EventPattern::DealtDamage {
            target,
            combat_only,
            excess_only,
        } => format!(
            "{} is dealt {}{}damage",
            render_filter(target),
            if *excess_only { "excess " } else { "" },
            if *combat_only { "combat " } else { "" }
        ),
        EventPattern::DamagePrevented { target } => {
            format!(
                "damage that would be dealt {} is prevented",
                render_damage_target(target)
            )
        }
        EventPattern::LifeGained { player } => {
            format!("{} gain life", render_player_filter(player))
        }
        EventPattern::LifeLost { player } => {
            format!("{} lose life", render_player_filter(player))
        }
        EventPattern::DrawCard { player, order } => match order {
            Some(2) => format!(
                "{} draw second card each turn",
                render_player_filter(player)
            ),
            _ => format!("{} draw card", render_player_filter(player)),
        },
        EventPattern::Discards { player, filter } => format!(
            "{} discard {}",
            render_player_filter(player),
            filter.as_ref().map_or("card".into(), render_filter)
        ),
        EventPattern::BecomesTapped { filter } => {
            format!("{} becomes tapped", render_filter(filter))
        }
        EventPattern::PhasesOut { filter } => format!("{} phases out", render_filter(filter)),
        EventPattern::PhasesIn { filter } => format!("{} phases in", render_filter(filter)),
        EventPattern::BecomesUntapped { filter } => {
            format!("{} becomes untapped", render_filter(filter))
        }
        EventPattern::CounterAdded {
            filter, counter, ..
        } => format!(
            "{} counter put on {}",
            counter.map(counter_word).unwrap_or(""),
            render_filter(filter)
        ),
        EventPattern::CounterRemoved {
            filter,
            counter,
            last,
            ..
        } => format!(
            "{}{} counter removed from {}",
            if *last { "last " } else { "" },
            counter.map(counter_word).unwrap_or(""),
            render_filter(filter)
        ),
        EventPattern::TokenCreated { filter, player } => format!(
            "{} create {}",
            render_player_filter(player),
            render_filter(filter)
        ),
        EventPattern::Sacrificed { filter } => format!("sacrifice {}", render_filter(filter)),
        EventPattern::LandPlayed { player } => {
            format!("{} play land", render_player_filter(player))
        }
        EventPattern::BecomesTarget { target, targeter } => {
            let mut s = format!(
                "{} becomes target of spell or ability",
                render_filter(target)
            );
            if let Some(t) = targeter {
                s.push_str(&format!(" {}", render_filter(t)));
            }
            s
        }
        EventPattern::AttackDeclared { attacker, defender } => match defender {
            Some(d) => format!(
                "{} attack {}",
                render_player_filter(attacker),
                render_player_filter(d)
            ),
            None => format!("{} attack", render_player_filter(attacker)),
        },
        EventPattern::Unblocked { attacker } => {
            format!("{} becomes unblocked", render_filter(attacker))
        }
        EventPattern::CounterSpell { target } => {
            format!("{} is countered", render_filter(target))
        }
        EventPattern::SearchesLibrary { player } => {
            format!("{} search library", render_player_filter(player))
        }
        EventPattern::Shuffles { player } => {
            format!("{} shuffle library", render_player_filter(player))
        }
        EventPattern::LosesGame { player } => {
            format!("{} lose game", render_player_filter(player))
        }
        EventPattern::Transforms { filter, into } => match into {
            Some(into) => format!(
                "{} transforms into {}",
                render_filter(filter),
                render_filter(into)
            ),
            None => format!("{} transforms", render_filter(filter)),
        },
        EventPattern::Mutates { filter } => format!("{} mutates", render_filter(filter)),
        EventPattern::TurnedFaceUp { filter } => {
            format!("{} is turned face up", render_filter(filter))
        }
        EventPattern::ClassLevelUp { level } => match level {
            Some(n) => format!("this class becomes level {n}"),
            None => "this class gains a level".to_string(),
        },
        EventPattern::UnlocksDoor { fully } => {
            if *fully {
                "you fully unlock this room".to_string()
            } else {
                "you unlock this door".to_string()
            }
        }
        EventPattern::Attached { attachment, target } => {
            let mut s = format!("{} becomes attached", render_filter(attachment));
            if let Some(t) = target {
                s.push_str(&format!(" to {}", render_filter(t)));
            }
            s
        }
        EventPattern::Unattached { attachment } => {
            format!("{} becomes unattached", render_filter(attachment))
        }
        EventPattern::ControlLost { filter } => {
            format!("you lose control of {}", render_filter(filter))
        }
        EventPattern::SpellResolved => "a spell resolves".into(),
        EventPattern::SagaChapter { chapter, .. } => match chapter {
            Some(n) => ["", "I", "II", "III", "IV", "V", "VI", "VII"]
                .get(*n as usize)
                .copied()
                .unwrap_or("")
                .to_string(),
            None => String::new(),
        },
        EventPattern::BattleDefeated { filter } => {
            format!("{} is defeated", render_filter(filter))
        }
        EventPattern::DayNightChanges => "day becomes night or night becomes day".into(),
        EventPattern::Foretells { player } => {
            format!("{} foretell a card", render_player_filter(player))
        }
        EventPattern::Scry { player } => format!("{} scry", render_player_filter(player)),
        EventPattern::Surveil { player } => format!("{} surveil", render_player_filter(player)),
        EventPattern::Mentors { filter } => {
            format!("{} mentors a creature", render_filter(filter))
        }
        EventPattern::Explore { filter } => format!("{} explores", render_filter(filter)),
        EventPattern::Connive { filter } => format!("{} connives", render_filter(filter)),
        EventPattern::KeywordAction { action, player } => {
            render_keyword_action_event(*action, player)
        }
        EventPattern::Championed { filter } => {
            format!("{} is championed with ~", render_filter(filter))
        }
        EventPattern::BecomesMonstrous { filter } => {
            format!("{} becomes monstrous", render_filter(filter))
        }
        EventPattern::Exert { filter, .. } => format!("you exert {}", render_filter(filter)),
        EventPattern::Cycle { player, filter } => format!(
            "{} cycle {}",
            render_player_filter(player),
            render_filter(filter)
        ),
        EventPattern::Crews { creature, saddles } => {
            let done = if *saddles {
                "saddles a mount"
            } else {
                "crews a vehicle"
            };
            format!("{} {done}", render_filter(creature))
        }
        EventPattern::Crew { vehicle } => format!("{} becomes crewed", render_filter(vehicle)),
        EventPattern::Equip { equipment } => {
            format!("{} becomes equipped", render_filter(equipment))
        }
        EventPattern::Fight { filter } => format!("{} fights", render_filter(filter)),
        EventPattern::Proliferate { player } => {
            format!("{} proliferate", render_player_filter(player))
        }
        EventPattern::TakeInitiative { player } => {
            format!("{} take the initiative", render_player_filter(player))
        }
        EventPattern::AnyOf(patterns) => patterns
            .iter()
            .map(render_event)
            .collect::<Vec<_>>()
            .join(" or whenever "),
        EventPattern::CommitsCrime { player } => {
            format!("{} commit a crime", render_player_filter(player))
        }
        EventPattern::Expends { player, amount } => {
            format!("{} expend {amount}", render_player_filter(player))
        }
        EventPattern::RollsToVisit { player, .. } => {
            format!(
                "{} roll to visit your attractions",
                render_player_filter(player)
            )
        }
        EventPattern::FacesDilemma { player } => {
            format!("{} face a dilemma", render_player_filter(player))
        }
        EventPattern::FlipsCoin { player } => {
            format!("{} flip a coin", render_player_filter(player))
        }
        EventPattern::WinsCoinFlip { player } => {
            format!("{} win a coin flip", render_player_filter(player))
        }
        EventPattern::LosesCoinFlip { player } => {
            format!("{} lose a coin flip", render_player_filter(player))
        }
        EventPattern::RollsDie { player, result } => match result {
            Some(r) => format!("{} roll a {r}", render_player_filter(player)),
            None => format!("{} roll a die", render_player_filter(player)),
        },
        EventPattern::CardRevealed { filter, player } => format!(
            "{} reveal {} as drawn",
            render_player_filter(player),
            render_filter(filter)
        ),
        EventPattern::TappedForMana { filter, player } => format!(
            "{} tap {} for mana",
            render_player_filter(player),
            render_filter(filter)
        ),
    }
}

fn render_one_or_more_event(event: &EventPattern) -> String {
    let players = |p: &PlayerFilter| match p {
        PlayerFilter::Opponent => Some("opponents"),
        PlayerFilter::Any => Some("players"),
        _ => None,
    };
    let plural = match event {
        EventPattern::LifeLost { player } => players(player).map(|who| (who, "lose life")),
        EventPattern::LifeGained { player } => players(player).map(|who| (who, "gain life")),
        _ => None,
    };
    match plural {
        Some((who, verb)) => format!("one or more {who} {verb}"),
        None => format!("one or more {}", render_event(event)),
    }
}

fn render_trigger(t: &Trigger) -> String {
    match t {
        Trigger::Event {
            event: event @ EventPattern::SagaChapter { .. },
            ..
        } => render_event(event),
        Trigger::Event {
            event,
            one_or_more: true,
        } => format!("whenever {}", render_one_or_more_event(event)),
        Trigger::Event { event, .. } => format!("when {}", render_event(event)),
        Trigger::Phase { step, whose } => {
            let who = |w: &PlayerFilter| match w {
                PlayerFilter::You => "your",
                _ => "each",
            };
            match step {
                StepPattern::BeginningOfUpkeep => {
                    format!("at the beginning of {} upkeep", who(whose))
                }
                StepPattern::BeginningOfDraw => {
                    format!("at the beginning of {} draw step", who(whose))
                }
                StepPattern::BeginningOfPreCombatMain => {
                    format!("at the beginning of {} precombat main phase", who(whose))
                }
                StepPattern::BeginningOfCombat => {
                    if *whose == PlayerFilter::You {
                        "at the beginning of combat on your turn".into()
                    } else {
                        "at the beginning of combat".into()
                    }
                }
                StepPattern::EndOfCombat => "at the end of combat".into(),
                StepPattern::BeginningOfPostCombatMain => {
                    format!("at the beginning of {} postcombat main phase", who(whose))
                }
                StepPattern::BeginningOfEndStep => {
                    format!("at the beginning of {} end step", who(whose))
                }
                StepPattern::BeginningOfFirstMain => {
                    format!("at the beginning of {} first main phase", who(whose))
                }
                StepPattern::BeginningOfSecondMain => {
                    format!("at the beginning of {} second main phase", who(whose))
                }
            }
        }
        Trigger::State(c) => format!("when {}", render_condition(c)),
        Trigger::VenturedIntoRoom => "when you move your venture marker into this room".to_string(),
    }
}

fn render_triggered_body(t: &TriggeredAbility) -> String {
    let mut s = String::new();
    if let Some(c) = &t.intervening_if {
        s.push_str(&format!("if {} ", render_condition(c)));
    }
    if t.optional {
        s.push_str("you may ");
    }
    s.push_str(&render_effects(&t.effects));
    if let Some(limit) = t.limit {
        if limit.is_once_each_turn() {
            s.push_str(". this ability triggers only once each turn");
        }
        if limit.is_cant_be_countered() {
            s.push_str(". this ability can't be countered");
        }
    }
    s
}

fn render_replacement(r: &ReplacementEffect) -> String {
    let subject = |f: &Option<Filter>| match f {
        Some(f) => render_filter(f),
        None => "~".into(),
    };
    let cond = r
        .condition
        .as_ref()
        .map(|c| format!("if {} ", render_condition(c)))
        .unwrap_or_default();
    let body = match &r.kind {
        ReplacementKind::SkipPart {
            player,
            part,
            optional,
            then,
        } => format!(
            "{player:?} {} skip the {part:?} part{}",
            if *optional { "may" } else { "must" },
            then.iter()
                .map(|e| format!(", then {}", render_effect(e)))
                .collect::<String>()
        ),
        ReplacementKind::EntersTapped { filter } => format!("{} enters tapped", subject(filter)),
        ReplacementKind::EntersWithCounters {
            filter,
            counter,
            count,
        } => format!(
            "{} enters with {} {} counter on it",
            subject(filter),
            render_value(count),
            counter_word(*counter)
        ),
        ReplacementKind::Tribute { count } => format!("tribute {}", render_value(count)),
        ReplacementKind::Devour { filter, count } => {
            format!("devour {} {}", render_filter(filter), render_value(count))
        }
        ReplacementKind::Amplify { count } => format!("amplify {}", render_value(count)),
        ReplacementKind::Sunburst => "sunburst".into(),
        ReplacementKind::BecomesDay => {
            "if it's neither day nor night, it becomes day as ~ enters".into()
        }
        ReplacementKind::AsTurnedFaceUp { counter, count } => format!(
            "as ~ is turned face up put {} {} counter on it",
            render_value(count),
            counter_word(*counter)
        ),
        ReplacementKind::AsTransformsGetEmblem { abilities } => format!(
            "as ~ transforms into ~ you get an emblem with {}",
            abilities
                .iter()
                .map(render_ability)
                .collect::<Vec<_>>()
                .join(" ")
        ),
        ReplacementKind::AsTurnedFaceUpAttach { filter, optional } => format!(
            "as ~ is turned face up{} attach it to {}",
            if *optional { " you may" } else { "" },
            subject(filter)
        ),
        ReplacementKind::AsEntersChoose { choice } => format!(
            "as ~ enters choose {}",
            match choice {
                AsEntersChoice::Color => "color".to_string(),
                AsEntersChoice::Player => "player".to_string(),
                AsEntersChoice::Opponent => "opponent".to_string(),
                AsEntersChoice::CardType => "card type".to_string(),
                AsEntersChoice::CreatureType => "creature type".to_string(),
                AsEntersChoice::CardName { filter: None } => "card name".to_string(),
                AsEntersChoice::CardName { filter: Some(f) } => {
                    format!("{} name", render_filter(f))
                }
                AsEntersChoice::CharacteristicOptions { options, .. } => options
                    .iter()
                    .map(|o| format!("{}/{}", o.power, o.toughness))
                    .collect::<Vec<_>>()
                    .join(" or "),
                AsEntersChoice::ExileFromGraveyard { filter } =>
                    format!("exile {} from graveyard", render_filter(filter)),
                AsEntersChoice::Permanent { filter } => format!("a {}", render_filter(filter)),
                AsEntersChoice::Words { words } => words.join(" or "),
                AsEntersChoice::MayPayLife { amount, .. } => format!("pay {amount} life"),
                AsEntersChoice::PayAnyLife => "pay any amount of life".to_string(),
            }
        ),
        ReplacementKind::EntersAsCopy { filter, exceptions } => {
            let mut s = format!("you may have ~ enter as copy of {}", subject(filter));
            if !exceptions.is_empty() {
                s.push_str(", except it ");
                s.push_str(&render_exceptions(exceptions));
            }
            s
        }
        ReplacementKind::ZoneChange {
            filter,
            from,
            to,
            replacement_to,
            delayed,
        } => {
            let what = match (from, to) {
                (Some(ZoneKind::Battlefield), ZoneKind::Graveyard) => "would die".to_string(),
                (None, ZoneKind::Graveyard) => {
                    "would be put into graveyard from anywhere".to_string()
                }
                (a, b) => format!(
                    "would move {} {}",
                    a.map(render_zone).unwrap_or(""),
                    render_zone(*b)
                ),
            };
            let who = match filter {
                Some(f) => render_filter(f),
                None => "~".to_string(),
            };
            let mut text = format!(
                "if {who} {what}, {} that instead",
                render_zone(*replacement_to)
            );
            if let Some(ability) = delayed {
                text.push_str(&format!(
                    ". at the beginning of the next end step, {}",
                    render_triggered_body(ability)
                ));
            }
            text
        }
        ReplacementKind::Draw {
            player,
            step,
            action,
        } => {
            let mut s = format!("if {} would draw card", render_player_filter(player));
            if step.is_some() {
                s.push_str(" during draw step");
            }
            s.push_str(match action {
                DrawReplacementAction::Skip => ", skip that draw instead",
                DrawReplacementAction::ExileTopCard => ", exile the top card of library instead",
                DrawReplacementAction::OneMoreCard => ", you draw that many cards plus one instead",
            });
            s
        }
        ReplacementKind::Damage {
            target_filter,
            modification: DamageModification::PreventNext(v),
            ..
        } => format!(
            "prevent the next {} damage that would be dealt {} this turn",
            render_value(v),
            target_filter
                .as_ref()
                .map(render_damage_target)
                .unwrap_or_default()
        ),
        ReplacementKind::Damage {
            target_filter: None,
            is_combat,
            modification: DamageModification::PreventAll,
            ..
        } => format!(
            "prevent all {}damage that would be dealt this turn",
            if *is_combat == Some(true) {
                "combat "
            } else {
                ""
            }
        ),
        ReplacementKind::Damage {
            source_filter,
            target_filter,
            is_combat,
            modification,
        } => {
            let mut s = String::from("if");
            match source_filter {
                Some(f) => s.push_str(&format!(" {}", render_filter(f))),
                None => s.push_str(" source"),
            }
            s.push_str(" would deal ");
            if *is_combat == Some(true) {
                s.push_str("combat ");
            }
            s.push_str("damage");
            if let Some(t) = target_filter {
                s.push_str(&format!(" {}", render_damage_target(t)));
            }
            s.push_str(match modification {
                DamageModification::Double => ", that deals double that damage instead",
                DamageModification::PreventAll => ", prevent that damage",
                DamageModification::PreventAllThenGainLife => {
                    ", prevent that damage. you gain life equal to the damage prevented this way"
                }
                DamageModification::RedirectToSource => ", that damage is dealt to ~ instead",
                DamageModification::PreventNext(_) => ", prevent next damage",
                DamageModification::Add(_) => ", that deals that damage plus instead",
                DamageModification::Reduce(_) => ", prevent some of that damage",
            });
            s
        }
        ReplacementKind::DamageCantBePrevented => "damage can't be prevented".into(),
        ReplacementKind::EntersUnderControl { filter, .. } => format!(
            "if {} would enter under an opponent's control, it enters under your control instead",
            filter.as_ref().map(render_filter).unwrap_or_default()
        ),
        ReplacementKind::PayLifeExileTop { .. } => {
            "if you would pay life while your library has at least that many cards in it, exile that many cards from the top of your library instead".to_string()
        }
        ReplacementKind::CantHappen { event, .. } => match event {
            mtg_ir::replacement::ProhibitedEvent::PayLife => "players can't pay life".to_string(),
            mtg_ir::replacement::ProhibitedEvent::CardEntersFromGraveyard { .. } => {
                "cards in graveyards can't enter the battlefield".to_string()
            }
        },
        ReplacementKind::Counters { modification, .. } => match modification {
            mtg_ir::replacement::CounterModification::Add { amount } => format!(
                "if one or more counters would be put on a permanent you control, that many plus {amount} of those counters are put on it instead"
            ),
            mtg_ir::replacement::CounterModification::Double => "if one or more counters would be put on a permanent you control, twice that many of those counters are put on it instead".to_string(),
        },
        ReplacementKind::TokenCreation { multiplier, .. } => format!(
            "if 1 or more tokens would be created, {} that many tokens are created instead",
            if *multiplier == 2 { "twice" } else { "more" }
        ),
        ReplacementKind::Mill { multiplier, .. } => format!(
            "if an opponent would mill cards, they mill {} times that many instead",
            multiplier
        ),
        ReplacementKind::ManaProduction {
            player,
            filter,
            multiplier,
        } => {
            let _ = player;
            let what = filter
                .as_ref()
                .map_or("a permanent".to_string(), render_filter);
            format!("if you tap {what} for mana, it produces {multiplier} times as much instead")
        }
        ReplacementKind::SearchLibraryTop { player, count } => format!(
            "if {} would search a library, that player searches the top {count} cards of that library instead",
            render_player_filter(player)
        ),
        ReplacementKind::LifeGain {
            player,
            modification,
        } => {
            let _ = player;
            match modification {
                LifeGainModification::Add(v) => format!(
                    "if you would gain life, you gain that much life plus {} instead",
                    render_value(v)
                ),
                LifeGainModification::DrawThatMany => {
                    "if you would gain life, you draw that many cards instead".into()
                }
                LifeGainModification::Double => {
                    "if you would gain life, you gain twice that much life instead".into()
                }
            }
        }
        ReplacementKind::RadiationGain => {
            "you gain life rather than lose life from radiation".into()
        }
        ReplacementKind::CoinFlip { result, win, .. } => {
            if *win {
                "if you would flip a coin, you win that flip instead".into()
            } else if let Some(side) = result {
                format!("if you would flip a coin, it comes up {side:?} instead")
            } else {
                "if you would flip a coin".into()
            }
        }
        ReplacementKind::DieRoll { modifier, .. } => {
            format!("modify die roll {modifier:?}")
        }
    };
    format!("{cond}{body}")
}

fn render_spell_subject(f: &Filter) -> String {
    let parts: Vec<&Filter> = match f {
        Filter::And(parts) => parts.iter().collect(),
        other => vec![other],
    };
    let mut words: Vec<String> = Vec::new();
    let mut who = String::new();
    for part in parts {
        match part {
            Filter::Controller(TargetController::You) => who = "you cast".into(),
            Filter::Controller(TargetController::Opponent) => who = "an opponent casts".into(),
            other => words.push(render_filter(other)),
        }
    }
    if words.last().map(String::as_str) == Some("permanent") {
        words.pop();
    }
    format!("{} spell {who}", words.join(" "))
}

fn render_static(s: &StaticAbility) -> String {
    let mut out = String::new();
    if let Some(r) = &s.replacement {
        out.push_str(&render_replacement(r));
    }
    let cost_any = matches!(
        s.modifications.as_slice(),
        [ContinuousModification::CostReduction(_)
            | ContinuousModification::CostReductionGeneric(_)
            | ContinuousModification::CostIncrease(_)]
    );
    let cost_mod = matches!(
        s.modifications.as_slice(),
        [ContinuousModification::CostReduction(_) | ContinuousModification::CostIncrease(_)]
    ) && s.filter != Filter::SelfRef;
    let subject = if cost_mod {
        render_spell_subject(&s.filter)
    } else {
        render_filter(&s.filter)
    };
    if let [ContinuousModification::ChangeController(_)] = s.modifications.as_slice() {
        return format!("you control {subject}");
    }
    let mods = render_modifications(&s.modifications);
    if !mods.is_empty() {
        if !out.is_empty() {
            out.push_str(". ");
        }
        let restricts = s.modifications.iter().all(|m| {
            matches!(
                m,
                ContinuousModification::CantAttack
                    | ContinuousModification::CantBlock
                    | ContinuousModification::CantBeBlocked
            )
        });
        match &s.condition {
            Some(Condition::Not(inner)) if restricts => {
                out.push_str(&format!(
                    "{subject} {mods} unless {}",
                    render_condition(inner)
                ));
            }
            Some(cond) if cost_any => {
                out.push_str(&format!("{subject} {mods} if {}", render_condition(cond)));
            }
            Some(cond) => {
                out.push_str(&format!(
                    "{subject} {mods} as long as {}",
                    render_condition(cond)
                ));
            }
            None => out.push_str(&format!("{subject} {mods}")),
        }
    } else if let Some(cond) = &s.condition {
        out.push_str(&format!(" as long as {}", render_condition(cond)));
    }
    out
}

fn render_gains(gains: &[Ability]) -> String {
    gains
        .iter()
        .map(render_ability)
        .collect::<Vec<_>>()
        .join(" and ")
}

pub fn render_keyword_ability(ka: &mtg_ir::keyword::KeywordAbility) -> String {
    use mtg_ir::keyword::KeywordQuality;
    let mut parts = vec![ka.kind.name().to_string()];
    parts.extend(ka.quality.as_ref().map(|quality| match quality {
        KeywordQuality::Filter(f) => render_filter(f),
        KeywordQuality::Everything => "everything".to_string(),
        KeywordQuality::Player(p) => render_player(p),
        KeywordQuality::AnyPlayer => "player".to_string(),
        KeywordQuality::Opponents => "each opponent".to_string(),
        KeywordQuality::EachColor => "each color".to_string(),
        KeywordQuality::EachOfItsColors => "each of its colors".to_string(),
    }));
    parts.extend(ka.value.as_ref().map(render_value));
    parts.extend(ka.cost.iter().map(render_cost));
    parts.join(" ")
}

pub fn render_ability(a: &Ability) -> String {
    match a {
        Ability::Spell(effects) => render_effects(effects),
        Ability::Keyword(k) => k.name().to_string(),
        Ability::KeywordWith(ka) => render_keyword_ability(ka),
        Ability::CastOnlyAtCombatTiming(t) => {
            format!("cast this spell only{}", render_combat_timing(t))
        }
        Ability::CastOnlyAfterUpkeep { opponents_turn } => {
            if *opponents_turn {
                "cast this spell only during an opponent's turn after their upkeep step".to_string()
            } else {
                "cast this spell only after your upkeep step".to_string()
            }
        }
        Ability::Static(s) => render_static(s),
        Ability::OpeningHand(oh) => match oh {
            mtg_ir::OpeningHandAbility::MulliganExileAndDraw => {
                "any time you could mulligan, exile your hand and draw that many cards".to_string()
            }
            mtg_ir::OpeningHandAbility::BeginOnBattlefield => {
                "if ~ is in your opening hand, you may begin the game with it on the battlefield"
                    .to_string()
            }
            mtg_ir::OpeningHandAbility::Reveal { effects } => format!(
                "you may reveal ~ from your opening hand; if you do, {}",
                render_effects(effects)
            ),
        },
        Ability::SpecialAction(action) => match action {
            mtg_ir::SpecialAction::DiscardSelf => {
                "you may discard ~ any time you could cast an instant".to_string()
            }
            mtg_ir::SpecialAction::IgnorePreviousStatic { cost, any_player } => format!(
                "{} may pay {} to ignore the previous static ability until end of turn",
                if *any_player { "any player" } else { "you" },
                cost.iter().map(render_cost).collect::<Vec<_>>().join(" ")
            ),
        },
        Ability::ColorIndicator(colors) => format!(
            "color indicator: {}",
            colors
                .iter()
                .map(|c| color_word(*c))
                .collect::<Vec<_>>()
                .join(" and ")
        ),
        Ability::Triggered(t) => format!(
            "{}, {}",
            render_trigger(&t.trigger),
            render_triggered_body(t)
        ),
        Ability::Activated {
            costs,
            effects,
            restrictions,
            ..
        } => {
            if let [Cost::Saddle(n)] = costs.as_slice() {
                return format!("saddle {n}");
            }
            if let [Cost::Crew(n)] = costs.as_slice() {
                if restrictions.contains(&ActivationRestriction::OncePerTurn) {
                    return format!("crew {n}. activate only once each turn");
                }
                return format!("crew {n}");
            }
            let sorcery = restrictions.contains(&ActivationRestriction::SorcerySpeed);
            if let [Effect::Attach { target }] = effects.as_slice() {
                if sorcery {
                    let mut s = format!(
                        "equip {}",
                        costs.iter().map(render_cost).collect::<Vec<_>>().join(" ")
                    );
                    let default_target =
                        TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
                            Filter::HasType(CardType::Creature),
                            Filter::Controller(TargetController::You),
                        ])));
                    if *target != default_target {
                        s.push_str(&format!(" {}", render_target_filter(&target.filter)));
                    }
                    return s;
                }
            }
            let mut s = format!(
                "{}: {}",
                costs.iter().map(render_cost).collect::<Vec<_>>().join(", "),
                render_effects(effects)
            );
            if !restrictions.is_empty() {
                s.push_str(". activate only");
                for (n, r) in restrictions.iter().enumerate() {
                    if n > 0 {
                        s.push_str(" and only");
                    }
                    let words = match r {
                        ActivationRestriction::SorcerySpeed => " as a sorcery".to_string(),
                        ActivationRestriction::OncePerTurn => " once each turn".to_string(),
                        ActivationRestriction::OnlyOnce => " once".to_string(),
                        ActivationRestriction::YourUpkeep => " during your upkeep".to_string(),
                        ActivationRestriction::AsInstant => " as an instant".to_string(),
                        ActivationRestriction::ClassLevelIs(_) => {
                            " if this class is the level before".to_string()
                        }
                        ActivationRestriction::ClassLevelAtLeast(_) => {
                            " at this class level".to_string()
                        }
                        ActivationRestriction::Solved => " if this case is solved".to_string(),
                        ActivationRestriction::ChargeAtLeast(_) => {
                            " with enough charge counters".to_string()
                        }
                        ActivationRestriction::AttackedThisTurn => {
                            " if ~ attacked this turn".to_string()
                        }
                        ActivationRestriction::OnlyIf(condition) => {
                            format!(" if {}", render_condition(condition))
                        }
                        ActivationRestriction::CombatTiming(t) => render_combat_timing(t),
                    };
                    s.push_str(&words);
                }
            }
            s
        }
    }
}

fn render_combat_timing(t: &mtg_ir::ability::CombatTiming) -> String {
    use mtg_ir::ability::CombatPoint;
    let point = |p: &CombatPoint| match p {
        CombatPoint::AttackersDeclared => "attackers are declared",
        CombatPoint::BlockersDeclared => "blockers are declared",
        CombatPoint::CombatDamage => "the combat damage step",
        CombatPoint::EndOfCombat => "the end of combat step",
        CombatPoint::CombatPhase => "the combat phase",
    };
    let mut s = String::new();
    if t.only_during_combat {
        s.push_str(" during combat");
    }
    if let Some(p) = &t.before {
        s.push_str(&format!(" before {}", point(p)));
    }
    if let Some(p) = &t.after {
        s.push_str(&format!(" after {}", point(p)));
    }
    s
}

const STOPWORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "and",
    "or",
    "1",
    "each",
    "equal",
    "any",
    "and/or",
    "you",
    "your",
    "permanent",
    "colorless",
    "to",
    "of",
];

const PHRASES: &[(&str, &str)] = &[
    ("can't attack and can't block", "can't attack or block"),
    ("this turn", "until end of turn"),
    ("cast your next", "cast your"),
    ("it enters", "~ enters"),
    ("attached to it", "attached"),
    ("attached to ~", "attached"),
    ("a number of", ""),
    ("with base power and toughness", "base power and toughness"),
    ("has base power and toughness", "base power and toughness"),
    ("have base power and toughness", "base power and toughness"),
    ("in addition to its other types", ""),
    ("in addition to their other types", ""),
    ("on the battlefield", ""),
    ("any target", "anytarget"),
    ("it targets", "that targets"),
    ("wolves", "wolf"),
    ("it can't be regenerated", ""),
    ("they can't be regenerated", ""),
    ("enters the battlefield", "enters"),
    ("enter the battlefield", "enters"),
    ("leaves the battlefield", "leaves"),
    ("cannot", "can't"),
    ("whenever", "when"),
    ("the number of", "foreach"),
    ("for each", "foreach"),
    ("in any combination of colors", "of any color"),
    ("any one color", "any color"),
    ("any number of", "anynumber"),
    ("any number", "anynumber"),
    ("creature type", "type"),
    ("card type", "type"),
    ("all", "each"),
    ("another", "other"),
    ("enchanted", "attached"),
    ("equipped", "attached"),
    ("is sacrificed", "sacrifice"),
    ("that much", "much"),
    ("that many", "much"),
    ("many", "much"),
    ("gain", "have"),
    ("gains", "have"),
    ("they", "that"),
    ("them", "that"),
    ("those", "that"),
    ("it", "that"),
    ("its", "that"),
    ("their", "that"),
];

const THAT_NOUNS: &[&str] = &[
    "creature",
    "creatures",
    "permanent",
    "permanents",
    "spell",
    "card",
    "cards",
    "player",
    "land",
    "artifact",
    "enchantment",
    "planeswalker",
    "token",
    "source",
];

fn stem(word: &str) -> String {
    let irregular = match word {
        "has" | "have" => Some("have"),
        "is" | "are" | "was" | "were" | "be" => Some("be"),
        "does" | "do" => Some("do"),
        "dies" | "die" => Some("die"),
        "plus" => Some("plus"),
        _ => None,
    };
    if let Some(i) = irregular {
        return i.to_string();
    }
    if word.starts_with(['+', '-', '{']) || word.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return word.to_string();
    }
    if word.len() > 3 && word.ends_with('y') {
        return format!("{}ie", &word[..word.len() - 1]);
    }
    if word.len() > 3
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
    {
        return word[..word.len() - 1].to_string();
    }
    word.to_string()
}

fn number_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "one" => "1",
        "two" => "2",
        "three" => "3",
        "four" => "4",
        "five" => "5",
        "six" => "6",
        "seven" => "7",
        "eight" => "8",
        "nine" => "9",
        "ten" => "10",
        "eleven" => "11",
        "twelve" => "12",
        "thirteen" => "13",
        "fourteen" => "14",
        "fifteen" => "15",
        "sixteen" => "16",
        "seventeen" => "17",
        "eighteen" => "18",
        "nineteen" => "19",
        "twenty" => "20",
        _ => return None,
    })
}

fn raw_tokens(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase().replace(['’', '‘'], "'");
    let chars: Vec<char> = lowered.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' {
            let mut j = i;
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            out.push(chars[i..end].iter().collect());
            i = end;
            continue;
        }
        if c == '~' {
            out.push("~".into());
            i += 1;
            if chars.get(i) == Some(&'\'') && chars.get(i + 1) == Some(&'s') {
                i += 2;
            }
            continue;
        }
        let starts_signed = (c == '+' || c == '-' || c == '\u{2212}')
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
        if c.is_alphanumeric() || starts_signed {
            let mut j = i + 1;
            while j < chars.len() {
                let d = chars[j];
                let word_char = d.is_alphanumeric()
                    || d == '/'
                    || ((d == '\'' || d == '-' || d == '+')
                        && chars.get(j + 1).is_some_and(|n| n.is_alphanumeric()));
                if !word_char {
                    break;
                }
                j += 1;
            }
            let mut tok: String = chars[i..j].iter().collect();
            tok = tok.replace('\u{2212}', "-");
            if tok.contains('/') {
                tok = tok.replace("/-0", "/+0");
                if let Some(rest) = tok.strip_prefix("-0/") {
                    tok = format!("+0/{rest}");
                }
            }
            out.push(tok);
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

pub fn canonical_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for raw in raw_tokens(text) {
        let raw = raw.strip_suffix("'s").map(str::to_string).unwrap_or(raw);
        let raw = if raw.ends_with("s'") {
            raw[..raw.len() - 1].to_string()
        } else {
            raw
        };
        let raw = if raw.starts_with("non-") {
            raw.replacen("non-", "non", 1)
        } else {
            raw
        };
        words.push(raw);
    }
    let mut phrases: Vec<(Vec<String>, Vec<String>)> = PHRASES
        .iter()
        .map(|(a, b)| {
            (
                a.split(' ').map(str::to_string).collect(),
                b.split(' ')
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect(),
            )
        })
        .collect();
    phrases.sort_by_key(|(a, _)| std::cmp::Reverse(a.len()));
    let mut rewritten: Vec<String> = Vec::new();
    let mut i = 0;
    'outer: while i < words.len() {
        for (from, to) in &phrases {
            if i + from.len() <= words.len() && words[i..i + from.len()] == from[..] {
                rewritten.extend(to.iter().cloned());
                i += from.len();
                continue 'outer;
            }
        }
        rewritten.push(words[i].clone());
        i += 1;
    }
    let mut collapsed: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rewritten.len() {
        let w = &rewritten[i];
        if w == "that"
            && rewritten
                .get(i + 1)
                .is_some_and(|n| THAT_NOUNS.contains(&n.as_str()))
        {
            collapsed.push("that".into());
            i += 2;
            continue;
        }
        if matches!(w.as_str(), "destroyed" | "exiled" | "sacrificed")
            && rewritten.get(i + 1).map(String::as_str) == Some("this")
            && rewritten.get(i + 2).map(String::as_str) == Some("way")
        {
            if collapsed.last().is_some_and(|l| {
                THAT_NOUNS.contains(&l.as_str()) || THAT_NOUNS.contains(&format!("{l}s").as_str())
            }) {
                collapsed.pop();
            }
            collapsed.push("thisway".into());
            i += 3;
            continue;
        }
        collapsed.push(w.clone());
        i += 1;
    }
    collapsed
        .into_iter()
        .filter_map(|w| {
            let w = number_word(&w).map(str::to_string).unwrap_or(w);
            if STOPWORDS.contains(&w.as_str()) {
                return None;
            }
            Some(stem(&w))
        })
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub kind: MismatchKind,
    pub words: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MismatchKind {
    Missing { oracle_clause: String },
    Extra { rendered_ir: String },
}

impl Mismatch {
    pub fn source(&self) -> &str {
        match &self.kind {
            MismatchKind::Missing { oracle_clause } => oracle_clause,
            MismatchKind::Extra { rendered_ir } => rendered_ir,
        }
    }
}

pub fn split_clauses(normalized: &str) -> Vec<String> {
    let mut clauses = Vec::new();
    for line in normalized.lines() {
        let mut current = String::new();
        let mut in_quote = false;
        for ch in line.chars() {
            match ch {
                '"' => {
                    in_quote = !in_quote;
                    current.push(ch);
                }
                '.' | ';' | ':' | '•' if !in_quote => {
                    if !current.trim().is_empty() {
                        clauses.push(current.trim().to_string());
                    }
                    current.clear();
                }
                _ => current.push(ch),
            }
        }
        if !current.trim().is_empty() {
            clauses.push(current.trim().to_string());
        }
    }
    clauses
}

pub fn compare(normalized_oracle: &str, rendered: &[String]) -> Vec<Mismatch> {
    let mut pool: HashMap<String, usize> = HashMap::new();
    for line in rendered {
        for w in canonical_words(line) {
            *pool.entry(w).or_insert(0) += 1;
        }
    }
    let mut mismatches = Vec::new();
    for clause in split_clauses(normalized_oracle) {
        let mut missing = Vec::new();
        let mut clause_words = canonical_words(&clause);
        if let Some(i) = clause_words
            .windows(3)
            .position(|w| w[0] == "where" && w[1] == "x" && w[2] == "be")
        {
            let value: Vec<String> = clause_words[i + 3..].to_vec();
            clause_words.drain(i..i + 3);
            let uses = clause_words.iter().filter(|w| *w == "x").count();
            clause_words.retain(|w| w != "x");
            for _ in 1..uses {
                clause_words.extend(value.iter().cloned());
            }
        }
        for w in clause_words {
            match pool.get_mut(&w) {
                Some(n) if *n > 0 => *n -= 1,
                _ => missing.push(w),
            }
        }
        if !missing.is_empty() {
            mismatches.push(Mismatch {
                kind: MismatchKind::Missing {
                    oracle_clause: clause,
                },
                words: missing,
            });
        }
    }
    let mut extra: Vec<String> = pool
        .into_iter()
        .flat_map(|(w, n)| std::iter::repeat_n(w, n))
        .collect();
    extra.sort();
    if !extra.is_empty() {
        mismatches.push(Mismatch {
            kind: MismatchKind::Extra {
                rendered_ir: rendered.join(" | "),
            },
            words: extra,
        });
    }
    mismatches
}

fn is_partner_keyword(keyword: mtg_ir::KeywordId) -> bool {
    use mtg_ir::KeywordId::{ChooseABackground, DoctorsCompanion, Partner};
    matches!(keyword, ChooseABackground | DoctorsCompanion | Partner)
}

fn is_partner_ability(ability: &Ability) -> bool {
    match ability {
        Ability::Keyword(keyword) => is_partner_keyword(*keyword),
        Ability::KeywordWith(keyword) => is_partner_keyword(keyword.kind),
        _ => false,
    }
}

pub fn audit_face(name: &str, oracle_text: Option<&str>, face: &CardFace) -> Vec<Mismatch> {
    let normalized = oracle_text
        .map(|t| normalize_oracle_text(t, name))
        .unwrap_or_default();
    // The intrinsic mana abilities of basic land types are not written in the text.
    let intrinsic = if face.card_types.contains(&CardType::Land) {
        face.subtypes
            .iter()
            .filter(|s| {
                let l = s.to_lowercase();
                ["plains", "island", "swamp", "mountain", "forest"]
                    .iter()
                    .any(|b| l.ends_with(b))
            })
            .count()
    } else {
        0
    };
    let mut shown = face.clone();
    shown.abilities = shown
        .abilities
        .split_off(intrinsic.min(shown.abilities.len()));
    shown
        .abilities
        .retain(|ability| !is_partner_ability(ability));
    shown
        .keywords
        .retain(|keyword| !is_partner_keyword(*keyword));
    let kept: Vec<&str> = normalized
        .lines()
        .filter(|l| {
            let trimmed = l.trim();
            crate::parse_prototype_line(trimmed).is_none()
                && !crate::is_deckbuilding_ability_line(trimmed)
        })
        .collect();
    compare(&kept.join("\n"), &render_face(&shown))
}

fn render_crews_as(power: &mtg_ir::continuous::CrewPower) -> String {
    let what = [
        (power.saddles, "saddles mounts"),
        (power.crews, "crews vehicles"),
        (power.stations, "stations permanents"),
    ]
    .into_iter()
    .filter_map(|(counts, what)| counts.then_some(what))
    .collect::<Vec<_>>()
    .join(" and ");
    if power.uses_toughness {
        format!("{what} using its toughness rather than its power")
    } else {
        format!("{what} as though its power were {} greater", power.more)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(name: &str, type_line: &str, text: &str) -> CardFace {
        crate::parse_single_face(name, None, type_line, Some(text), None, None, None, None)
            .expect("parse")
    }

    #[test]
    fn canonical_words_ignore_articles_plurals_and_order_words() {
        assert_eq!(
            canonical_words("Destroy target creatures."),
            canonical_words("destroy a target creature")
        );
        assert_eq!(
            canonical_words("It gets +1/+1"),
            canonical_words("that gets +1/+1")
        );
        assert_eq!(
            canonical_words("enters the battlefield"),
            canonical_words("enters")
        );
    }

    #[test]
    fn clauses_split_on_sentences_and_colons() {
        let c = split_clauses("{T}: Add {G}. Draw a card.\nFlying");
        assert_eq!(c, vec!["{T}", "Add {G}", "Draw a card", "Flying"]);
    }

    #[test]
    fn matching_text_has_no_mismatch() {
        let f = face("Test Zap", "Instant", "~ deals 2 damage to any target.");
        assert!(audit_face("Test Zap", Some("~ deals 2 damage to any target."), &f).is_empty());
    }

    #[test]
    fn a_dropped_clause_is_reported() {
        let f = face("Test Zap", "Instant", "~ deals 2 damage to any target.");
        let text = "~ deals 2 damage to any target. Draw a card.";
        let found = audit_face("Test Zap", Some(text), &f);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].kind,
            MismatchKind::Missing {
                oracle_clause: "Draw a card".to_string()
            }
        );
        assert_eq!(found[0].words, vec!["draw", "card"]);
    }

    #[test]
    fn a_dropped_condition_word_is_reported() {
        let rendered = vec!["~ gets +2/+1".to_string()];
        let found = compare(
            "~ gets +2/+1 as long as you have 25 or more life",
            &rendered,
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].words.contains(&"long".to_string()));
        assert!(found[0].words.contains(&"life".to_string()));
    }

    #[test]
    fn words_the_text_does_not_have_are_reported_as_extra() {
        let rendered = vec![
            "destroy target creature".to_string(),
            "draw 1 card".to_string(),
        ];
        let found = compare("Destroy target creature.", &rendered);
        assert_eq!(found.len(), 1);
        assert!(matches!(found[0].kind, MismatchKind::Extra { .. }));
        assert_eq!(found[0].words, vec!["card", "draw"]);
    }

    #[test]
    fn renderer_covers_keywords_costs_and_triggers() {
        let f = face(
            "Test Shaman",
            "Creature - Goblin",
            "Flying\n{2}, {T}: Draw a card.\nWhen ~ enters, you gain 3 life.",
        );
        let lines = render_face(&f);
        assert_eq!(lines[0], "flying");
        assert!(lines[1].contains("{2}") && lines[1].contains("{T}"));
        assert!(lines[2].starts_with("when ~ enters"));
        assert!(
            audit_face(
                "Test Shaman",
                Some("Flying\n{2}, {T}: Draw a card.\nWhen ~ enters, you gain 3 life."),
                &f
            )
            .is_empty()
        );
    }

    #[test]
    fn mana_symbols_render_one_per_symbol() {
        let mc = ManaCost {
            generic: 2,
            green: 1,
            ..Default::default()
        };
        assert_eq!(render_mana(&mc), "{2}{G}");
        assert_eq!(canonical_words("{2}{G}"), vec!["{2}", "{g}"]);
    }
}
