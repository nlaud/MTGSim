use mtg_ir::Ability;
use mtg_ir::KeywordId;
use mtg_ir::Qty;
use mtg_ir::ability::ActivationRestriction;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, CombatEntry, DefenderSpec, Effect, LibraryCardDest, TokenOfSource};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::zone::ZoneKind;

pub(crate) fn activated_keyword_ability(
    keyword: KeywordId,
    value: Option<Value>,
    cost: Vec<Cost>,
) -> Ability {
    let with = |more: Vec<Cost>| cost.iter().cloned().chain(more).collect::<Vec<_>>();
    let sorcery_speed = || vec![ActivationRestriction::SorcerySpeed];
    let (costs, effects, restrictions) = match keyword {
        KeywordId::Reinforce => (
            with(vec![Cost::DiscardSelf]),
            vec![Effect::PutCounters {
                target: a_target_creature(),
                counter: CounterKind::P1P1,
                count: value.unwrap_or(Value::Fixed(Qty::ONE)),
            }],
            Vec::new(),
        ),
        KeywordId::Scavenge => (
            with(vec![Cost::ExileSelfFromGraveyard]),
            vec![Effect::PutCounters {
                target: a_target_creature(),
                counter: CounterKind::P1P1,
                count: Value::Property {
                    of: ObjRef::Source,
                    prop: ObjProperty::Power,
                },
            }],
            sorcery_speed(),
        ),
        KeywordId::Embalm => token_of_this_card(cost, TokenOfSource::Embalmed),
        KeywordId::Eternalize => token_of_this_card(cost, TokenOfSource::Eternalized),
        KeywordId::Encore => token_of_this_card(cost, TokenOfSource::Encored),
        KeywordId::Unearth => (cost, vec![Effect::UnearthSource], sorcery_speed()),
        KeywordId::LevelUp => (
            cost,
            vec![Effect::PutCounters {
                target: Affected::Ref(ObjRef::Source),
                counter: CounterKind::Level,
                count: Value::Fixed(Qty::ONE),
            }],
            sorcery_speed(),
        ),
        KeywordId::Transfigure => (
            with(vec![Cost::SacrificeSelf]),
            vec![card_of_the_same_mana_value(
                Some(Filter::HasType(CardType::Creature)),
                LibraryCardDest::Battlefield,
            )],
            sorcery_speed(),
        ),
        KeywordId::Outlast => (
            with(vec![Cost::Tap]),
            vec![Effect::PutCounters {
                target: Affected::Ref(ObjRef::Source),
                counter: CounterKind::P1P1,
                count: Value::Fixed(Qty::ONE),
            }],
            sorcery_speed(),
        ),
        KeywordId::Craft => (cost, vec![Effect::ReturnCrafted], sorcery_speed()),
        KeywordId::Reconfigure => (
            cost,
            vec![Effect::Attach {
                target: another_creature_you_control(),
            }],
            sorcery_speed(),
        ),
        KeywordId::AuraSwap => (cost, vec![Effect::SwapWithAuraInHand], Vec::new()),
        KeywordId::Transmute => (
            with(vec![Cost::DiscardSelf]),
            vec![card_of_the_same_mana_value(None, LibraryCardDest::Hand)],
            sorcery_speed(),
        ),
        _ => (
            with(vec![Cost::RevealSelfFromHand, an_unblocked_attacker()]),
            enters_attacking(),
            Vec::new(),
        ),
    };
    Ability::Activated {
        costs,
        effects,
        is_mana_ability: false,
        restrictions,
        keyword: Some(keyword),
    }
}

fn token_of_this_card(
    mut costs: Vec<Cost>,
    kind: TokenOfSource,
) -> (Vec<Cost>, Vec<Effect>, Vec<ActivationRestriction>) {
    costs.push(Cost::ExileSelfFromGraveyard);
    (
        costs,
        vec![Effect::TokenOfSource(kind)],
        vec![ActivationRestriction::SorcerySpeed],
    )
}

fn a_target_creature() -> Affected {
    Affected::Target(TargetSpec::single(TargetFilter::Permanent(
        Filter::HasType(CardType::Creature),
    )))
}

fn another_creature_you_control() -> TargetSpec {
    TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Controller(TargetController::You),
        Filter::Not(Box::new(Filter::SelfRef)),
    ])))
}

fn an_unblocked_attacker() -> Cost {
    Cost::ReturnToHand {
        filter: Filter::And(vec![
            Filter::Unblocked,
            Filter::HasType(CardType::Creature),
            Filter::Controller(TargetController::You),
        ]),
        count: Value::Fixed(Qty::ONE),
    }
}

fn enters_attacking() -> Vec<Effect> {
    vec![
        Effect::ReturnSource {
            from: ZoneKind::Hand,
            to: ZoneKind::Battlefield,
            with_counter: None,
            under_owner: false,
        },
        Effect::EnterCombat {
            object: Affected::Ref(ObjRef::Result(0)),
            entry: CombatEntry::Attacking {
                tapped: true,
                defender: DefenderSpec::AsReturned,
            },
        },
    ]
}

fn card_of_the_same_mana_value(also: Option<Filter>, dest: LibraryCardDest) -> Effect {
    let same_mana_value = Filter::PropertyCompare {
        prop: ObjProperty::ManaValue,
        cmp: Cmp::Equal,
        value: Box::new(Value::Property {
            of: ObjRef::Source,
            prop: ObjProperty::ManaValue,
        }),
    };
    Effect::SearchLibrary {
        searcher: PlayerRef::You,
        library_owner: PlayerRef::You,
        filter: Some(match also {
            Some(also) => Filter::And(vec![also, same_mana_value]),
            None => same_mana_value,
        }),
        count: Value::Fixed(Qty::ONE),
        up_to: false,
        reveal: dest == LibraryCardDest::Hand,
        dest,
        tapped: false,
        shuffle: true,
        shuffle_before_put: false,
        also_graveyard: false,
        may: false,
        undefined_quality: false,
        outside_game: false,
    }
}
