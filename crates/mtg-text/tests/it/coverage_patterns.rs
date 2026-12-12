//! Parser tests for common Oracle patterns, one group per pattern.
//! Every card here is invented, and its wording is invented too.

use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjRef, PlayerRef};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::Condition;
use mtg_ir::{Ability, CardFace};
use mtg_text::ParseError;

fn parse(
    name: &str,
    cost: Option<&str>,
    type_line: &str,
    text: &str,
    pt: Option<(&str, &str)>,
) -> Result<CardFace, ParseError> {
    mtg_text::parse_single_face(
        name,
        cost,
        type_line,
        Some(text),
        pt.map(|p| p.0),
        pt.map(|p| p.1),
        None,
        None,
    )
}

fn creature(text: &str) -> Result<CardFace, ParseError> {
    parse(
        "Test Beast",
        Some("{2}{G}"),
        "Creature - Beast",
        text,
        Some(("3", "3")),
    )
}

fn instant(text: &str) -> Result<CardFace, ParseError> {
    parse("Test Spell", Some("{2}{U}"), "Instant", text, None)
}

fn sorcery(text: &str) -> Result<CardFace, ParseError> {
    parse("Test Spell", Some("{2}{U}"), "Sorcery", text, None)
}

fn static_of(face: &CardFace, index: usize) -> &mtg_ir::StaticAbility {
    match &face.abilities[index] {
        Ability::Static(s) => s,
        other => panic!("expected a static ability, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// "costs {N} less to cast if it targets ..."
// ---------------------------------------------------------------------------------------------

#[test]
fn self_cost_reduction_when_it_targets_a_green_creature() {
    let face = instant(
        "This spell costs {2} less to cast if it targets a green creature.\nDestroy target creature.",
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.filter, Filter::SelfRef);
    assert!(matches!(
        s.modifications.as_slice(),
        [ContinuousModification::CostReduction(_)]
    ));
    match &s.condition {
        Some(Condition::TargetsMatch(Filter::And(parts))) => {
            assert!(parts.contains(&Filter::Color(Color::Green)));
        }
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(&face.abilities[1], Ability::Spell(effs) if matches!(effs[0], Effect::Destroy { .. }))
    );
}

#[test]
fn self_cost_reduction_when_it_targets_an_attacking_creature() {
    let face = instant(
        "This spell costs {3} less to cast if it targets an attacking creature.\nDestroy target creature.",
    )
    .expect("parse");
    assert!(matches!(
        static_of(&face, 0).condition,
        Some(Condition::TargetsMatch(_))
    ));
}

// ---------------------------------------------------------------------------------------------
// Clauses joined by "and" that share a subject
// ---------------------------------------------------------------------------------------------

#[test]
fn two_verbs_share_the_subject() {
    let face = sorcery("You draw two cards and lose 3 life.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => {
            assert!(matches!(effs[0], Effect::Draw { .. }));
            assert!(matches!(effs[1], Effect::LoseLife { .. }));
            assert_eq!(effs.len(), 2);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_granted_trigger_may_do_two_things() {
    let face = parse(
        "Test Lash",
        Some("{2}"),
        "Artifact - Equipment",
        "Equipped creature gets +1/+0 and has \"Whenever this creature attacks alone, you draw a card and lose 1 life.\"\nEquip {1}",
        None,
    )
    .expect("parse");
    let s = static_of(&face, 0);
    match &s.modifications[1] {
        ContinuousModification::AddAbility(ab) => match ab.as_ref() {
            Ability::Triggered(t) => assert_eq!(t.effects.len(), 2),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dangling_and_without_a_clause_is_rejected() {
    assert!(sorcery("You draw a card and banana.").is_err());
}

// ---------------------------------------------------------------------------------------------
// Counters and damage that do not name a target
// ---------------------------------------------------------------------------------------------

#[test]
fn counters_on_the_source_are_not_targeted() {
    let face = creature("When this creature attacks, put a +1/+1 counter on this creature.")
        .expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => match &t.effects[0] {
            Effect::PutCounters {
                target, counter, ..
            } => {
                assert_eq!(*target, Affected::Ref(ObjRef::Source));
                assert_eq!(*counter, CounterKind::P1P1);
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn counters_on_each_matching_permanent_are_a_filter() {
    let face = sorcery("Put three +1/+1 counters on each creature you control.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => assert!(matches!(
            &effs[0],
            Effect::PutCounters {
                target: Affected::Filtered(_),
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn damage_to_you_and_to_each_opponent() {
    let face =
        sorcery("~ deals 3 damage to each opponent.\n~ deals 1 damage to you.").expect("parse");
    match &face.abilities[..] {
        [Ability::Spell(a), Ability::Spell(b)] => {
            assert!(matches!(
                &a[0],
                Effect::DealDamage {
                    target: Affected::Players(PlayerRef::Each(_)),
                    ..
                }
            ));
            assert!(matches!(
                &b[0],
                Effect::DealDamage {
                    target: Affected::Players(PlayerRef::You),
                    ..
                }
            ));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn damage_to_each_creature_is_a_filter() {
    let face = sorcery("~ deals 2 damage to each other creature.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => assert!(matches!(
            &effs[0],
            Effect::DealDamage {
                target: Affected::Filtered(_),
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_chosen_target_still_gets_a_target_slot() {
    let face = sorcery("~ deals 2 damage to target creature.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => {
            assert!(effs[0].target_spec().is_some());
        }
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// A targeted player as the subject
// ---------------------------------------------------------------------------------------------

#[test]
fn target_player_is_the_subject_of_a_verb() {
    let face = sorcery("Target player draws two cards.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::Draw { player, .. } => {
                assert_eq!(
                    *player,
                    PlayerRef::Target(TargetSpec::single(TargetFilter::Player))
                );
                assert!(effs[0].target_spec().is_some());
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn target_opponent_loses_life() {
    let face = sorcery("Target opponent loses 4 life.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => assert_eq!(
            effs[0].target_spec(),
            Some(&TargetSpec::single(TargetFilter::Opponent))
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_targeted_player_cannot_be_the_subject_of_two_clauses() {
    // Each clause would pick a target of its own, so the sentence is not read.
    assert!(sorcery("Target player draws a card and loses 2 life.").is_err());
}

// ---------------------------------------------------------------------------------------------
// Setting or adding what an object is
// ---------------------------------------------------------------------------------------------

fn aura(text: &str) -> Result<CardFace, ParseError> {
    parse(
        "Test Aura",
        Some("{1}{U}"),
        "Enchantment - Aura",
        &format!("Enchant creature\n{text}"),
        None,
    )
}

#[test]
fn an_aura_sets_color_types_and_base_power_and_toughness() {
    let face = aura(
        "Enchanted creature loses all abilities and is a green Newt creature with base power and toughness 1/1.",
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.modifications.len(), 5);
    assert_eq!(s.modifications[0], ContinuousModification::LoseAllAbilities);
    assert_eq!(
        s.modifications[1],
        ContinuousModification::SetColors(vec![Color::Green])
    );
    assert_eq!(
        s.modifications[2],
        ContinuousModification::SetType(CardType::Creature)
    );
    assert_eq!(
        s.modifications[3],
        ContinuousModification::SetSubtype("Newt".to_string())
    );
    assert!(matches!(
        s.modifications[4],
        ContinuousModification::SetPt { .. }
    ));
}

#[test]
fn an_aura_adds_a_type_in_addition() {
    let face =
        aura("Enchanted creature gets +1/+1 and is a Seraph in addition to its other types.")
            .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(
        s.modifications,
        vec![
            ContinuousModification::ModifyPt {
                power: 1,
                toughness: 1
            },
            ContinuousModification::AddSubtype("Seraph".to_string()),
        ]
    );
}

#[test]
fn a_set_without_a_card_type_is_rejected() {
    assert!(aura("Enchanted creature is a Seraph.").is_err());
}

#[test]
fn equipment_grants_ward() {
    let face = parse(
        "Test Boots",
        Some("{1}"),
        "Artifact - Equipment",
        "Equipped creature has flying and ward {2}.\nEquip {1}",
        None,
    )
    .expect("parse");
    let s = static_of(&face, 0);
    assert_eq!(s.modifications.len(), 2);
    assert!(matches!(
        &s.modifications[1],
        ContinuousModification::AddAbility(a) if matches!(a.as_ref(), Ability::Ward(_))
    ));
}

// ---------------------------------------------------------------------------------------------
// Filters and conditions: damage this turn, attached to it, toughness, an opponent's lands
// ---------------------------------------------------------------------------------------------

#[test]
fn a_creature_that_was_dealt_damage_this_turn() {
    let face = instant(
        "This spell costs {2} less to cast if it targets a creature that was dealt damage this turn.\nDestroy target creature.",
    )
    .expect("parse");
    match &static_of(&face, 0).condition {
        Some(Condition::TargetsMatch(Filter::And(parts))) => {
            assert!(parts.contains(&Filter::DealtDamageThisTurn));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_opponent_controls_no_basic_lands() {
    let face = instant(
        "This spell costs {2} less to cast if an opponent controls no basic lands.\nDestroy target creature.",
    )
    .expect("parse");
    match &static_of(&face, 0).condition {
        Some(Condition::ControlCount {
            filter: Filter::And(parts),
            cmp: Cmp::Equal,
            ..
        }) => {
            assert!(parts.contains(&Filter::Controller(TargetController::Opponent)));
            assert!(parts.contains(&Filter::HasSupertype(SuperType::Basic)));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn power_and_toughness_scale_with_what_is_attached() {
    mtg_text::registry::register_subtype("Aura");
    let face = creature("This creature gets +1/+2 for each Aura attached to it.").expect("parse");
    match static_of(&face, 0).modifications.as_slice() {
        [ContinuousModification::ModifyPtValue { .. }] => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_creature_with_toughness_at_least_four() {
    let face = instant("Destroy target creature with toughness 5 or greater.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => assert!(effs[0].target_spec().is_some()),
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// "enters with ..." sentences, counted from what happened this turn
// ---------------------------------------------------------------------------------------------

#[test]
fn enters_with_counters_equal_to_the_most_cards_an_opponent_drew() {
    let face = creature(
        "This creature enters with a number of +1/+1 counters equal to the greatest number of cards an opponent has drawn this turn.",
    )
    .expect("parse");
    let repl = static_of(&face, 0)
        .replacement
        .as_ref()
        .expect("replacement");
    match &repl.kind {
        mtg_ir::ReplacementKind::EntersWithCounters { count, .. } => assert!(matches!(
            count,
            mtg_ir::obj_ref::Value::CardsDrawnThisTurn(PlayerRef::Each(_))
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_static_sentences_on_one_line_are_two_abilities() {
    let face = parse(
        "Test Plant",
        Some("{X}{G}"),
        "Creature - Plant",
        "This creature enters with a number of stun counters on it equal to four minus X. If X is 2 or less, it enters tapped.",
        Some(("5", "5")),
    )
    .expect("parse");
    assert_eq!(face.abilities.len(), 2);
    let tapped = static_of(&face, 1)
        .replacement
        .as_ref()
        .expect("replacement");
    assert!(tapped.condition.is_some());
}

// ---------------------------------------------------------------------------------------------
// "unless you pay" and damage to a player or planeswalker
// ---------------------------------------------------------------------------------------------

#[test]
fn an_effect_that_happens_unless_its_controller_pays_life() {
    let face =
        creature("At the beginning of your upkeep, sacrifice this creature unless you pay 2 life.")
            .expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => match &t.effects[0] {
            Effect::UnlessPays { cost, effect, .. } => {
                assert_eq!(cost.len(), 1);
                assert!(matches!(**effect, Effect::Sacrifice { .. }));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_effect_that_happens_unless_its_controller_pays_mana() {
    let face =
        creature("When this creature enters, draw a card unless you pay {1}{G}.").expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => assert!(matches!(t.effects[0], Effect::UnlessPays { .. })),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unless_an_opponent_pays_is_not_read() {
    assert!(
        creature("When this creature enters, draw a card unless that player pays {1}.").is_err()
    );
}

#[test]
fn a_damage_trigger_for_a_player_or_planeswalker() {
    let face = creature(
        "Whenever this creature deals damage to a player or planeswalker, create that many Treasure tokens.",
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Triggered(t) => match &t.trigger {
            mtg_ir::trigger::Trigger::Event {
                event: mtg_ir::trigger::EventPattern::DealsDamage { target, .. },
                ..
            } => assert_eq!(
                *target,
                mtg_ir::trigger::DamageTargetFilter::PlayerOrPlaneswalker
            ),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Milling, discarding and returning cards from a graveyard
// ---------------------------------------------------------------------------------------------

#[test]
fn each_player_mills_x_cards() {
    let face = parse(
        "Test Churn",
        Some("{X}{U}"),
        "Sorcery",
        "Each player mills X cards.",
        None,
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => assert!(matches!(
            &effs[0],
            Effect::Mill {
                player: PlayerRef::Each(_),
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_targeted_opponent_discards_cards() {
    let face = sorcery("Target opponent discards two cards.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => {
            assert!(matches!(&effs[0], Effect::Discard { .. }));
            assert_eq!(
                effs[0].target_spec(),
                Some(&TargetSpec::single(TargetFilter::Opponent))
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_player_discarding_is_read_as_one_discard_for_all() {
    // The players choose in turn order and discard together (rule 608.2e).
    let face = sorcery("Each player discards a card.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::Discard { player, .. } => {
                assert!(matches!(player, mtg_ir::PlayerRef::Each(_)));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_player_sacrificing_a_creature_is_read() {
    let face = sorcery("Each player sacrifices a creature.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::SacrificeChoice { player, filter, .. } => {
                assert_eq!(*player, PlayerRef::Each(Filter::And(vec![])));
                assert_eq!(*filter, Filter::HasType(CardType::Creature));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn opening_hand_actions_parse() {
    let f1 = mtg_text::parse_single_face(
        "Test Powder",
        Some("{3}"),
        "Artifact",
        Some("Any time you could mulligan, you may exile your hand and draw that many cards."),
        None,
        None,
        None,
        None,
    )
    .expect("parse 103.5b");
    assert!(matches!(
        f1.abilities[0],
        Ability::OpeningHand(mtg_ir::OpeningHandAbility::MulliganExileAndDraw)
    ));

    let f2 = mtg_text::parse_single_face(
        "Test Leyline",
        Some("{2}{G}{G}"),
        "Enchantment",
        Some("If ~ is in your opening hand, you may begin the game with it on the battlefield."),
        None,
        None,
        None,
        None,
    )
    .expect("parse 103.6a");
    assert!(matches!(
        f2.abilities[0],
        Ability::OpeningHand(mtg_ir::OpeningHandAbility::BeginOnBattlefield)
    ));

    let f3 = mtg_text::parse_single_face(
        "Test Chancellor",
        Some("{4}{W}{W}"),
        "Creature - Angel",
        Some("You may reveal ~ from your opening hand. If you do, at the beginning of the first upkeep, you gain 5 life."),
        Some("5"),
        Some("5"),
        None,
        None,
    )
    .expect("parse 103.6b");
    assert!(matches!(
        f3.abilities[0],
        Ability::OpeningHand(mtg_ir::OpeningHandAbility::Reveal { .. })
    ));
}

#[test]
fn a_creature_card_returns_from_the_graveyard() {
    let face = sorcery("Return target artifact creature card from your graveyard to your hand.")
        .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::ReturnCard { target, to, .. } => {
                assert!(matches!(
                    target.filter,
                    TargetFilter::CardInYourGraveyard(_)
                ));
                assert_eq!(*to, mtg_ir::zone::ZoneKind::Hand);
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn up_to_two_cards_returning_is_not_read() {
    assert!(
        sorcery("Return up to three target artifact cards from your graveyard to your hand.")
            .is_err()
    );
}

// ---------------------------------------------------------------------------------------------
// Delayed copies, copy exceptions, and effects that last for the turn
// ---------------------------------------------------------------------------------------------

#[test]
fn copy_the_next_spell_cast_this_turn() {
    let face =
        instant("When you cast your next instant or sorcery spell this turn, copy that spell.")
            .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::CreateDelayedTrigger {
                ability,
                one_shot,
                until_end_of_turn,
            } => {
                assert!(*one_shot && *until_end_of_turn);
                assert!(matches!(
                    ability.effects[0],
                    Effect::CopySpell {
                        target: Affected::Ref(ObjRef::Triggering),
                        ..
                    }
                ));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_token_copy_with_an_added_type() {
    let face = sorcery(
        "Create a token that's a copy of target creature, except it's an enchantment in addition to its other types.",
    )
    .expect("parse");
    match &face.abilities[0] {
        Ability::Spell(effs) => match &effs[0] {
            Effect::CreateTokenCopy { exceptions, .. } => assert_eq!(
                exceptions,
                &vec![ContinuousModification::AddType(CardType::Enchantment)]
            ),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn counter_all_other_spells_and_turn_long_restrictions() {
    let face = instant("Counter all other spells.").expect("parse");
    assert!(matches!(
        &face.abilities[0],
        Ability::Spell(e) if matches!(e[0], Effect::CounterAllSpells { except_source: true })
    ));
    let face = sorcery("Creatures can't be blocked this turn.").expect("parse");
    match &face.abilities[0] {
        Ability::Spell(e) => assert!(matches!(
            &e[0],
            Effect::Continuous { modifications, .. }
                if modifications == &vec![ContinuousModification::CantBeBlocked]
        )),
        other => panic!("{other:?}"),
    }
    let face =
        instant("Switch each creature's power and toughness until end of turn.").expect("parse");
    assert!(matches!(
        &face.abilities[0],
        Ability::Spell(e) if matches!(&e[0], Effect::Continuous { modifications, .. }
            if modifications == &vec![ContinuousModification::SwitchPt])
    ));
}

#[test]
fn triggered_ability_with_unparsed_effect_reports_failing_clause() {
    let result = creature("Whenever ~ attacks, perform unparseable synthetic action.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "perform unparseable synthetic action.");
        }
        other => panic!("expected unparsed effect clause, got {other:?}"),
    }
}

#[test]
fn activated_ability_with_unparsed_effect_reports_only_effect_clause() {
    let result = creature("{T}: Perform unparseable synthetic action.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "Perform unparseable synthetic action.");
        }
        other => panic!("expected unparsed effect clause, got {other:?}"),
    }
}

#[test]
fn unparsed_clause_not_truncated_to_six_words() {
    // 9 words up to period
    let result = creature("Spend this synthetic mana only to cast creature spells.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(
                span,
                "Spend this synthetic mana only to cast creature spells."
            );
        }
        other => panic!("expected unparsed clause, got {other:?}"),
    }

    // 10 words up to comma
    let result = creature(
        "InventedWord - Whenever a synthetic artifact enters the battlefield under your control, draw a card.",
    );
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(
                span,
                "a synthetic artifact enters the battlefield under your control,"
            );
        }
        other => panic!("expected unparsed trigger clause, got {other:?}"),
    }
}

#[test]
fn as_enters_choose_reports_effect_choice_clause() {
    let result = creature("As ~ enters, choose a synthetic gizmo flavor.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "choose a synthetic gizmo flavor.");
        }
        other => panic!("expected unparsed choice clause, got {other:?}"),
    }
}

#[test]
fn diagnostic_pump_without_until_end_of_turn_shows_clause() {
    let result = instant("Target creature gets +2/+2.");
    match result {
        Err(ParseError::Unparsed(msg)) => {
            assert_eq!(
                msg,
                "pump without \"until end of turn\": \"Target creature gets +2/+2\""
            );
        }
        other => panic!("expected pump duration diagnostic, got {other:?}"),
    }
}

#[test]
fn diagnostic_keyword_filter_shows_clause() {
    let result = instant("Destroy target creature with flying.");
    match result {
        Err(ParseError::Unparsed(msg)) => {
            assert_eq!(msg, "keyword filter: \"creature with flying\"");
        }
        other => panic!("expected keyword filter diagnostic, got {other:?}"),
    }
}

#[test]
fn diagnostic_noun_as_object_filter_shows_clause() {
    // "Destroy each player." - "player" cannot be an object filter on the battlefield
    let result = sorcery("Destroy each player.");
    match result {
        Err(ParseError::Unparsed(msg)) => {
            assert_eq!(msg, "noun as an object filter: \"player\"");
        }
        other => panic!("expected noun filter diagnostic, got {other:?}"),
    }
}

#[test]
fn activated_ability_cost_parses_effect_fails_reports_effect() {
    let result = creature("{T}, Pay 2 life: Perform unsupported synthetic effect.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "Perform unsupported synthetic effect.");
        }
        other => panic!("expected unparsed effect clause, got {other:?}"),
    }
}

#[test]
fn triggered_ability_condition_parses_reports_effect_clause() {
    // With intervening "if" and optional "you may"
    let result = creature(
        "At the beginning of your end step, if you control three or more artifacts, you may perform unsupported synthetic effect.",
    );
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "perform unsupported synthetic effect.");
        }
        other => panic!("expected unparsed effect clause, got {other:?}"),
    }

    // Only when trigger condition itself fails is the span the trigger clause
    let result = creature("Whenever a creature jumps, draw a card.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "Whenever a creature jumps,");
        }
        other => panic!("expected trigger clause, got {other:?}"),
    }
}

#[test]
fn duration_prefixed_sentence_reports_clause_after_duration() {
    let result = instant("Until end of turn, perform unsupported synthetic effect.");
    match result {
        Err(ParseError::Unparsed(span)) => {
            assert_eq!(span, "perform unsupported synthetic effect.");
        }
        other => panic!("expected clause after duration, got {other:?}"),
    }
}

#[test]
fn an_additional_land_play_is_a_static_ability_of_the_permanent() {
    let face = parse(
        "Test Field",
        Some("{1}{G}"),
        "Enchantment",
        "You may play an additional land each turn.",
        None,
    )
    .expect("parse");
    assert!(matches!(
        static_of(&face, 0).modifications.as_slice(),
        [ContinuousModification::AdditionalLandPlays(1)]
    ));
}

#[test]
fn setting_a_land_type_until_end_of_turn_parses_as_set_subtype() {
    let face = parse(
        "Test Shift",
        Some("{U}"),
        "Instant",
        "Target land becomes an Island until end of turn.",
        None,
    )
    .expect("parse");
    assert!(matches!(
        &face.abilities[0],
        Ability::Spell(effs) if matches!(
            effs.as_slice(),
            [Effect::Continuous {
                modifications,
                duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
                ..
            }] if matches!(modifications.as_slice(), [ContinuousModification::SetSubtype(st)] if st == "Island")
        )
    ));
}

#[test]
fn return_attached_and_token_copy_attached_emit_attach_entering() {
    let _ = parse("Test Gear", Some("{1}"), "Artifact - Equipment", "", None).expect("equipment");
    let ret = sorcery(
        "Return target Equipment card from your graveyard to the battlefield attached to target permanent.",
    )
    .expect("parse return attached");
    assert!(matches!(
        &ret.abilities[0],
        Ability::Spell(effs) if matches!(
            effs.as_slice(),
            [
                Effect::ReturnCard { .. },
                Effect::AttachEntering {
                    object: mtg_ir::obj_ref::ObjRef::Result(0),
                    ..
                }
            ]
        )
    ));

    let copy =
        sorcery("Create a token that's a copy of target Equipment, attached to target permanent.")
            .expect("parse copy attached");
    assert!(matches!(
        &copy.abilities[0],
        Ability::Spell(effs) if matches!(
            effs.as_slice(),
            [
                Effect::CreateTokenCopy { .. },
                Effect::AttachEntering {
                    object: mtg_ir::obj_ref::ObjRef::Result(0),
                    ..
                }
            ]
        )
    ));
}

#[test]
fn venture_into_the_dungeon_parses_as_an_effect() {
    let face = sorcery("Venture into the dungeon.").expect("parse venture");
    assert!(matches!(
        &face.abilities[0],
        Ability::Spell(effs) if matches!(effs.as_slice(), [Effect::Venture])
    ));
}

#[test]
fn a_dungeon_card_parses_its_rooms_and_arrows() {
    let face = parse(
        "Test Crypt",
        None,
        "Dungeon",
        "Test Top -> Test Left, Test Right: You gain 1 life.\nTest Left: You gain 2 life.\nTest Right: You gain 3 life.",
        None,
    )
    .expect("parse dungeon");
    assert_eq!(face.rooms.len(), 3);
    assert_eq!(face.rooms[0].exits, vec![1, 2]);
    assert!(face.rooms[2].exits.is_empty());
    assert_eq!(face.rooms[1].effects.len(), 1);
}

#[test]
fn dungeon_arrows_can_follow_the_effect_and_an_unread_room_keeps_its_place() {
    let face = parse(
        "Test Depths",
        None,
        "Dungeon - Undercity",
        "You can't enter this dungeon unless you \"venture into Undercity.\"\nTest Top \u{2014} You gain 1 life. (Leads to: Test Odd, Test End)\nTest Odd \u{2014} Wobble the sprockets. (Leads to: Test End)\nTest End \u{2014} You gain 3 life.",
        None,
    )
    .expect("parse dungeon");
    assert_eq!(face.rooms.len(), 3);
    assert_eq!(face.rooms[0].exits, vec![1, 2]);
    assert_eq!(face.rooms[1].exits, vec![2]);
    assert!(face.rooms[1].effects.is_empty());
    assert_eq!(face.rooms[2].effects.len(), 1);
}
