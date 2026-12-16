use crate::ast::*;
use crate::error::ParseError;
use mtg_ir::Ability;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::controlled_by::{rewrite_controlled_by, rewrite_controlled_by_in_static};
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::mana::ManaColor;
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::replacement::{AsEntersChoice, ReplacementEffect, ReplacementKind};
use mtg_ir::target::{TargetFilter, TargetSpec};

fn replace_that_player(steps: &mut [Effect], player: &PlayerRef) {
    fn replace(value: &mut serde_json::Value, from: &serde_json::Value, to: &serde_json::Value) {
        if value == from {
            *value = to.clone();
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                for inner in map.values_mut() {
                    replace(inner, from, to);
                }
            }
            serde_json::Value::Array(items) => {
                for inner in items {
                    replace(inner, from, to);
                }
            }
            _ => {}
        }
    }
    let (Ok(from), Ok(to)) = (
        serde_json::to_value(PlayerRef::TriggeringPlayer),
        serde_json::to_value(player),
    ) else {
        return;
    };
    for step in steps {
        let Ok(mut value) = serde_json::to_value(&*step) else {
            continue;
        };
        replace(&mut value, &from, &to);
        if let Ok(named) = serde_json::from_value(value) {
            *step = named;
        }
    }
}

fn unsupported(what: &str) -> ParseError {
    ParseError::Unparsed(format!("{what} not supported"))
}

pub(crate) fn infer_trigger_zones(
    trigger: &mtg_ir::trigger::Trigger,
    effects: &[Effect],
    intervening_if: Option<&mtg_ir::trigger::Condition>,
) -> Option<mtg_ir::trigger::TriggerZones> {
    use mtg_ir::trigger::{Condition, EventPattern, Trigger, TriggerZones};
    if let Trigger::Event {
        event:
            EventPattern::SpellCast {
                filter: Filter::SelfRef,
                ..
            },
        ..
    } = trigger
    {
        return Some(TriggerZones::Only(mtg_ir::ZoneKind::Stack));
    }
    match intervening_if {
        Some(Condition::SourceInZone(zone)) => return Some(TriggerZones::Only(*zone)),
        Some(Condition::SourceNotInZones(excluded)) => {
            return Some(TriggerZones::Except(excluded.clone()));
        }
        _ => {}
    }
    effects.iter().find_map(|e| match e {
        Effect::ReturnSource { from, .. } => Some(TriggerZones::Only(*from)),
        _ => None,
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LowerScope {
    pub card_has_x: bool,
    pub in_granted_ability: bool,
}

impl LowerScope {
    pub fn for_card(card_has_x: bool) -> Self {
        Self {
            card_has_x,
            in_granted_ability: false,
        }
    }

    fn granted(self) -> Self {
        Self {
            in_granted_ability: true,
            ..self
        }
    }
}

#[derive(Default)]
pub struct LoweringContext {
    pub steps: Vec<Effect>,
    pub target_count: usize,
    pub x_binding: Option<Value>,
    pub is_triggered: bool,
    pub x_is_chosen: bool,
    pub its_is_source: bool,
    /// "its" in a condition names the object the source is attached to: the ability is about
    /// "enchanted creature" or "equipped creature" and not about the Aura or Equipment itself.
    pub its_is_attached: bool,
    pub scope: LowerScope,
}

impl LoweringContext {
    pub fn new() -> Self {
        Self::with_scope(LowerScope::default())
    }

    pub fn with_scope(scope: LowerScope) -> Self {
        Self {
            x_is_chosen: !scope.in_granted_ability && scope.card_has_x,
            scope,
            ..Self::default()
        }
    }

    fn sub_context(&self) -> Self {
        Self::with_scope(self.scope)
    }

    fn exile_step(&self) -> Option<usize> {
        self.steps.iter().rposition(|e| {
            matches!(
                e,
                Effect::Exile { .. }
                    | Effect::ExileFaceDown { .. }
                    | Effect::ExileTopOfLibrary { .. }
            )
        })
    }

    pub fn resolve_ref(&self, head: &HeadNounAst) -> Result<ObjRef, ParseError> {
        if self.its_is_source && matches!(head, HeadNounAst::Its) {
            return Ok(if self.its_is_attached {
                ObjRef::AttachedTo
            } else {
                ObjRef::Source
            });
        }
        match head {
            HeadNounAst::SelfToken => Ok(ObjRef::Source),
            HeadNounAst::GranterToken => Ok(ObjRef::Granter),
            HeadNounAst::It
            | HeadNounAst::Its
            | HeadNounAst::ThatCreature
            | HeadNounAst::ThatPermanent
            | HeadNounAst::ThatSpell
            | HeadNounAst::ThoseCreatures => {
                if self.target_count > 0 {
                    Ok(ObjRef::Target(0))
                } else if !self.steps.is_empty() {
                    Ok(ObjRef::Result(self.steps.len() - 1))
                } else if self.is_triggered {
                    Ok(ObjRef::Triggering)
                } else {
                    Err(unsupported("Reference without an earlier step"))
                }
            }
            _ => Err(unsupported("Reference to this noun")),
        }
    }

    pub fn resolve_this_way(&self, action: &ActionQualifier) -> Result<ObjRef, ParseError> {
        let found = self.steps.iter().rposition(|step| match action {
            ActionQualifier::DestroyedThisWay => matches!(step, Effect::Destroy { .. }),
            ActionQualifier::ExiledThisWay => matches!(step, Effect::Exile { .. }),
            ActionQualifier::SacrificedThisWay => false,
        });
        found
            .map(ObjRef::Result)
            .ok_or_else(|| unsupported("\"this way\" without a matching earlier step"))
    }

    pub fn resolve_player(&mut self, subject: &SubjectAst) -> Result<PlayerRef, ParseError> {
        match subject {
            SubjectAst::You => Ok(PlayerRef::You),
            SubjectAst::SelfToken | SubjectAst::GranterToken => {
                Err(unsupported("The card itself as a player"))
            }
            SubjectAst::ItsController => {
                let r = self.resolve_ref(&HeadNounAst::Its)?;
                Ok(PlayerRef::Controller(r))
            }
            SubjectAst::ThatPlayer => Ok(PlayerRef::TriggeringPlayer),
            SubjectAst::DefendingPlayer => Ok(PlayerRef::DefendingPlayer(if self.is_triggered {
                ObjRef::Triggering
            } else {
                ObjRef::Source
            })),
            SubjectAst::TargetPlayer(_) => {
                self.target_count += 1;
                Ok(PlayerRef::Target(TargetSpec::single(TargetFilter::Player)))
            }
            SubjectAst::TargetOpponent => {
                self.target_count += 1;
                Ok(PlayerRef::Target(TargetSpec::single(
                    TargetFilter::Opponent,
                )))
            }
            SubjectAst::EachPlayer => Ok(PlayerRef::Each(Filter::And(vec![]))),
            SubjectAst::EachOpponent => Ok(PlayerRef::Each(Filter::Controller(
                TargetController::Opponent,
            ))),
            SubjectAst::NounPhrase(_) => Err(unsupported("A noun phrase as the subject")),
        }
    }
}

fn lower_triggered_ability(
    ta: &TriggeredAbilityAst,
    scope: LowerScope,
    infer_zones: bool,
) -> Result<mtg_ir::trigger::TriggeredAbility, ParseError> {
    let mut ctx = LoweringContext::with_scope(scope);
    ctx.is_triggered = true;
    let (sentences, optional) = match &ta.effects {
        TriggeredEffectsAst::Mandatory(sentences) => (sentences.as_slice(), false),
        TriggeredEffectsAst::Optional(sentence) => (std::slice::from_ref(sentence), true),
    };
    for sentence in sentences {
        lower_sentence(sentence, &mut ctx)?;
    }
    let trigger = lower_trigger(&ta.trigger, &mut ctx)?;
    let intervening_if = ta
        .intervening_if
        .as_ref()
        .map(|c| lower_condition(c, &mut ctx))
        .transpose()?;
    let functions_in = if infer_zones {
        infer_trigger_zones(&trigger, &ctx.steps, intervening_if.as_ref())
    } else {
        None
    };
    Ok(mtg_ir::trigger::TriggeredAbility {
        trigger,
        effects: ctx.steps,
        optional,
        intervening_if,
        limit: ta.limit,
        functions_in,
    })
}

pub fn lower_ability(
    ast: &AbilityAst,
    scope: LowerScope,
    _additional_costs: &mut Vec<Cost>,
) -> Result<Ability, ParseError> {
    match ast {
        AbilityAst::SpellEffect(sentences) => {
            let mut ctx = LoweringContext::with_scope(scope);
            for sentence in sentences {
                lower_sentence(sentence, &mut ctx)?;
            }
            Ok(Ability::Spell(ctx.steps))
        }
        AbilityAst::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
        } => {
            let mut ctx = LoweringContext::with_scope(scope);
            let mut ir_costs = Vec::new();
            for c in costs {
                ir_costs.push(lower_cost(c, &mut ctx)?);
            }
            if ir_costs
                .iter()
                .any(|c| matches!(c, Cost::Mana(mc) if mc.x > 0))
            {
                ctx.x_is_chosen = true;
            }
            for sentence in effects {
                lower_sentence(sentence, &mut ctx)?;
            }
            let has_target = ctx.steps.iter().any(|e| e.target_spec().is_some());
            let is_loyalty = ir_costs.iter().any(|c| matches!(c, Cost::Loyalty(_)));
            Ok(Ability::Activated {
                costs: ir_costs,
                effects: ctx.steps,
                is_mana_ability: *is_mana_ability && !has_target && !is_loyalty,
                restrictions: restrictions.clone(),
            })
        }
        AbilityAst::Triggered(ta) => Ok(Ability::Triggered(lower_triggered_ability(
            ta, scope, true,
        )?)),
        AbilityAst::Static(sa) => {
            let mut ctx = LoweringContext::with_scope(scope);
            let spell_mods = sa.modifications.iter().any(|m| {
                matches!(
                    m,
                    ContinuousModificationAst::CostReduction(_)
                        | ContinuousModificationAst::CostIncrease(_)
                        | ContinuousModificationAst::CantCastSpells(_)
                        | ContinuousModificationAst::CastAsThoughFlash
                        | ContinuousModificationAst::SpendManaAsAnyType
                        | ContinuousModificationAst::SpellsCastGainKeyword(_)
                        | ContinuousModificationAst::CastFromGraveyard { .. }
                        | ContinuousModificationAst::CastOnlyDuring(_)
                        | ContinuousModificationAst::CastFromFaceDownExile
                        | ContinuousModificationAst::DelayedWhenCastFromFaceDownExile(_)
                )
            });
            let filter = if spell_mods {
                lower_spell_filter(&sa.filter)?
            } else if sa.filter.head == HeadNounAst::Spell {
                Filter::SpellCast(Box::new(lower_spell_filter(&sa.filter)?))
            } else {
                lower_filter(&sa.filter)?
            };
            let mut mods = Vec::new();
            for m in &sa.modifications {
                mods.push(lower_continuous_modification(m, &mut ctx)?);
            }
            ctx.its_is_attached = names_attached_object(&filter);
            let condition = sa
                .condition
                .as_ref()
                .map(|c| lower_condition(c, &mut ctx))
                .transpose()?;
            ctx.its_is_attached = false;
            let replacement = sa
                .replacement
                .as_ref()
                .map(|r| lower_replacement(r, &mut ctx))
                .transpose()?;
            Ok(Ability::Static(mtg_ir::StaticAbility {
                filter,
                modifications: mods,
                condition,
                replacement,
            }))
        }
        AbilityAst::Enchant(np) => {
            let filter = lower_filter(np)?;
            Ok(Ability::Static(mtg_ir::StaticAbility {
                filter,
                modifications: Vec::new(),
                condition: None,
                replacement: None,
            }))
        }
        AbilityAst::Ward(costs) => {
            let mut ctx = LoweringContext::with_scope(scope);
            let mut ir = Vec::new();
            for c in costs {
                ir.push(lower_cost(c, &mut ctx)?);
            }
            Ok(Ability::Ward(ir))
        }
        AbilityAst::CastOnlyAtCombatTiming(timing) => Ok(Ability::CastOnlyAtCombatTiming(*timing)),
        AbilityAst::CastOnlyAfterUpkeep { opponents_turn } => Ok(Ability::CastOnlyAfterUpkeep {
            opponents_turn: *opponents_turn,
        }),
        AbilityAst::OpeningHand(oh) => match oh {
            OpeningHandAst::MulliganExileAndDraw => Ok(Ability::OpeningHand(
                mtg_ir::OpeningHandAbility::MulliganExileAndDraw,
            )),
            OpeningHandAst::BeginOnBattlefield => Ok(Ability::OpeningHand(
                mtg_ir::OpeningHandAbility::BeginOnBattlefield,
            )),
            OpeningHandAst::Reveal { effects } => {
                let mut ctx = LoweringContext::with_scope(scope);
                for s in effects {
                    lower_sentence(s, &mut ctx)?;
                }
                Ok(Ability::OpeningHand(mtg_ir::OpeningHandAbility::Reveal {
                    effects: ctx.steps,
                }))
            }
        },
        AbilityAst::ColorIndicator(colors) => Ok(Ability::ColorIndicator(colors.clone())),
        AbilityAst::SpecialAction(action) => Ok(Ability::SpecialAction(match action {
            SpecialActionAst::DiscardSelf => mtg_ir::SpecialAction::DiscardSelf,
            SpecialActionAst::IgnorePreviousStatic { cost, any_player } => {
                let mut ctx = LoweringContext::with_scope(scope);
                let mut lowered = Vec::new();
                for c in cost {
                    lowered.push(lower_cost(c, &mut ctx)?);
                }
                mtg_ir::SpecialAction::IgnorePreviousStatic {
                    cost: lowered,
                    any_player: *any_player,
                }
            }
        })),
        AbilityAst::Multiple(_) => Err(unsupported(
            "Multiple abilities must be flattened before lowering",
        )),
    }
}

pub fn lower_trigger(
    trigger: &TriggerAst,
    ctx: &mut LoweringContext,
) -> Result<mtg_ir::trigger::Trigger, ParseError> {
    match trigger {
        TriggerAst::When(ep) => Ok(mtg_ir::trigger::Trigger::Event {
            event: lower_event_pattern(ep, ctx)?,
            one_or_more: false,
        }),
        TriggerAst::Whenever {
            pattern,
            one_or_more,
        } => Ok(mtg_ir::trigger::Trigger::Event {
            event: lower_event_pattern(pattern, ctx)?,
            one_or_more: *one_or_more,
        }),
        TriggerAst::At { step, whose } => Ok(mtg_ir::trigger::Trigger::Phase {
            step: *step,
            whose: whose.clone(),
        }),
        TriggerAst::State(cond) => Ok(mtg_ir::trigger::Trigger::State(lower_condition(cond, ctx)?)),
    }
}

pub fn lower_event_pattern(
    pattern: &EventPatternAst,
    _ctx: &mut LoweringContext,
) -> Result<mtg_ir::trigger::EventPattern, ParseError> {
    match pattern {
        EventPatternAst::ZoneChange { filter, from, to } => {
            Ok(mtg_ir::trigger::EventPattern::ZoneChange {
                filter: lower_filter(filter)?,
                from: *from,
                to: *to,
            })
        }
        EventPatternAst::Dies { filter } => Ok(mtg_ir::trigger::EventPattern::Dies {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::SpellCast {
            filter,
            caster,
            order,
            from_zone,
        } => Ok(mtg_ir::trigger::EventPattern::SpellCast {
            filter: lower_spell_filter(filter)?,
            caster: caster.clone(),
            order: *order,
            from_zone: *from_zone,
        }),
        EventPatternAst::SpellCopied { filter } => Ok(mtg_ir::trigger::EventPattern::SpellCopied {
            filter: lower_spell_filter(filter)?,
        }),
        EventPatternAst::AbilityActivated { filter, not_mana } => {
            Ok(mtg_ir::trigger::EventPattern::AbilityActivated {
                filter: lower_spell_filter(filter)?,
                not_mana: *not_mana,
            })
        }
        EventPatternAst::Attacks { filter, alone } => Ok(mtg_ir::trigger::EventPattern::Attacks {
            filter: lower_filter(filter)?,
            alone: *alone,
        }),
        EventPatternAst::AttacksTarget { attacker, target } => {
            Ok(mtg_ir::trigger::EventPattern::AttacksTarget {
                attacker: lower_filter(attacker)?,
                target: target.clone(),
            })
        }
        EventPatternAst::Blocks { blocker, attacker } => {
            let att = attacker.as_ref().map(lower_filter).transpose()?;
            Ok(mtg_ir::trigger::EventPattern::Blocks {
                blocker: lower_filter(blocker)?,
                attacker: att,
            })
        }
        EventPatternAst::BecomesBlocked {
            attacker,
            blocker,
            count,
        } => {
            let blk = blocker.as_ref().map(lower_filter).transpose()?;
            Ok(mtg_ir::trigger::EventPattern::BecomesBlocked {
                attacker: lower_filter(attacker)?,
                blocker: blk,
                count: *count,
            })
        }
        EventPatternAst::DealsDamage {
            source,
            target,
            combat_only,
        } => Ok(mtg_ir::trigger::EventPattern::DealsDamage {
            source: lower_filter(source)?,
            target: target.clone(),
            combat_only: *combat_only,
        }),
        EventPatternAst::DealtDamage {
            target,
            combat_only,
            excess_only,
        } => Ok(mtg_ir::trigger::EventPattern::DealtDamage {
            target: lower_filter(target)?,
            combat_only: *combat_only,
            excess_only: *excess_only,
        }),
        EventPatternAst::DamagePrevented { target } => {
            Ok(mtg_ir::trigger::EventPattern::DamagePrevented {
                target: target.clone(),
            })
        }
        EventPatternAst::LifeGained { player } => Ok(mtg_ir::trigger::EventPattern::LifeGained {
            player: player.clone(),
        }),
        EventPatternAst::LifeLost { player } => Ok(mtg_ir::trigger::EventPattern::LifeLost {
            player: player.clone(),
        }),
        EventPatternAst::DrawCard { player, order } => {
            Ok(mtg_ir::trigger::EventPattern::DrawCard {
                player: player.clone(),
                order: *order,
            })
        }
        EventPatternAst::Discards { player } => Ok(mtg_ir::trigger::EventPattern::Discards {
            player: player.clone(),
        }),
        EventPatternAst::BecomesTapped { filter } => {
            Ok(mtg_ir::trigger::EventPattern::BecomesTapped {
                filter: lower_filter(filter)?,
            })
        }
        EventPatternAst::BecomesUntapped { filter } => {
            Ok(mtg_ir::trigger::EventPattern::BecomesUntapped {
                filter: lower_filter(filter)?,
            })
        }
        EventPatternAst::CounterAdded {
            filter,
            counter,
            nth,
        } => Ok(mtg_ir::trigger::EventPattern::CounterAdded {
            filter: lower_filter(filter)?,
            counter: *counter,
            nth: *nth,
        }),
        EventPatternAst::CounterRemoved { filter, counter } => {
            Ok(mtg_ir::trigger::EventPattern::CounterRemoved {
                filter: lower_filter(filter)?,
                counter: *counter,
            })
        }
        EventPatternAst::TokenCreated { filter, player } => {
            Ok(mtg_ir::trigger::EventPattern::TokenCreated {
                filter: lower_filter(filter)?,
                player: player.clone(),
            })
        }
        EventPatternAst::Sacrificed { filter } => Ok(mtg_ir::trigger::EventPattern::Sacrificed {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::LandPlayed { player } => Ok(mtg_ir::trigger::EventPattern::LandPlayed {
            player: player.clone(),
        }),
        EventPatternAst::BecomesTarget { target, targeter } => {
            let trg = targeter.as_ref().map(lower_filter).transpose()?;
            Ok(mtg_ir::trigger::EventPattern::BecomesTarget {
                target: lower_filter(target)?,
                targeter: trg,
            })
        }
        EventPatternAst::AttackDeclared { attacker, defender } => {
            Ok(mtg_ir::trigger::EventPattern::AttackDeclared {
                attacker: attacker.clone(),
                defender: defender.clone(),
            })
        }
        EventPatternAst::Unblocked { attacker } => Ok(mtg_ir::trigger::EventPattern::Unblocked {
            attacker: lower_filter(attacker)?,
        }),
        EventPatternAst::CounterSpell { target } => {
            Ok(mtg_ir::trigger::EventPattern::CounterSpell {
                target: lower_spell_filter(target)?,
            })
        }
        EventPatternAst::SearchesLibrary { player } => {
            Ok(mtg_ir::trigger::EventPattern::SearchesLibrary {
                player: player.clone(),
            })
        }
        EventPatternAst::Shuffles { player } => Ok(mtg_ir::trigger::EventPattern::Shuffles {
            player: player.clone(),
        }),
        EventPatternAst::LosesGame { player } => Ok(mtg_ir::trigger::EventPattern::LosesGame {
            player: player.clone(),
        }),
        EventPatternAst::Transforms { filter } => Ok(mtg_ir::trigger::EventPattern::Transforms {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::ClassLevelUp { level } => {
            Ok(mtg_ir::trigger::EventPattern::ClassLevelUp { level: *level })
        }
        EventPatternAst::UnlocksDoor { fully } => {
            Ok(mtg_ir::trigger::EventPattern::UnlocksDoor { fully: *fully })
        }
        EventPatternAst::Mutates { filter } => Ok(mtg_ir::trigger::EventPattern::Mutates {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::TurnedFaceUp { filter } => {
            Ok(mtg_ir::trigger::EventPattern::TurnedFaceUp {
                filter: lower_filter(filter)?,
            })
        }
        EventPatternAst::Attached { attachment, target } => {
            let trg = target.as_ref().map(lower_filter).transpose()?;
            Ok(mtg_ir::trigger::EventPattern::Attached {
                attachment: lower_filter(attachment)?,
                target: trg,
            })
        }
        EventPatternAst::Unattached { attachment } => {
            Ok(mtg_ir::trigger::EventPattern::Unattached {
                attachment: lower_filter(attachment)?,
            })
        }
        EventPatternAst::ControlLost { filter } => Ok(mtg_ir::trigger::EventPattern::ControlLost {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::SpellResolved => Ok(mtg_ir::trigger::EventPattern::SpellResolved),
        EventPatternAst::SagaChapter { saga, chapter } => {
            Ok(mtg_ir::trigger::EventPattern::SagaChapter {
                saga: lower_filter(saga)?,
                chapter: *chapter,
            })
        }
        EventPatternAst::BattleDefeated { filter } => {
            Ok(mtg_ir::trigger::EventPattern::BattleDefeated {
                filter: lower_filter(filter)?,
            })
        }
        EventPatternAst::Scry { player } => Ok(mtg_ir::trigger::EventPattern::Scry {
            player: player.clone(),
        }),
        EventPatternAst::Surveil { player } => Ok(mtg_ir::trigger::EventPattern::Surveil {
            player: player.clone(),
        }),
        EventPatternAst::Explore { filter } => Ok(mtg_ir::trigger::EventPattern::Explore {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::Cycle { player, filter } => Ok(mtg_ir::trigger::EventPattern::Cycle {
            player: player.clone(),
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::Crew { vehicle } => Ok(mtg_ir::trigger::EventPattern::Crew {
            vehicle: lower_filter(vehicle)?,
        }),
        EventPatternAst::Equip { equipment } => Ok(mtg_ir::trigger::EventPattern::Equip {
            equipment: lower_filter(equipment)?,
        }),
        EventPatternAst::Fight { filter } => Ok(mtg_ir::trigger::EventPattern::Fight {
            filter: lower_filter(filter)?,
        }),
        EventPatternAst::Proliferate { player } => Ok(mtg_ir::trigger::EventPattern::Proliferate {
            player: player.clone(),
        }),
        EventPatternAst::AnyOf(patterns) => {
            let mut out = Vec::with_capacity(patterns.len());
            for p in patterns {
                out.push(lower_event_pattern(p, _ctx)?);
            }
            Ok(mtg_ir::trigger::EventPattern::AnyOf(out))
        }
        EventPatternAst::CommitsCrime { player } => {
            Ok(mtg_ir::trigger::EventPattern::CommitsCrime {
                player: player.clone(),
            })
        }
        EventPatternAst::Expends { player, amount } => Ok(mtg_ir::trigger::EventPattern::Expends {
            player: player.clone(),
            amount: *amount,
        }),
        EventPatternAst::RollsToVisit { player, numbers } => {
            Ok(mtg_ir::trigger::EventPattern::RollsToVisit {
                player: player.clone(),
                numbers: numbers.clone(),
            })
        }
        EventPatternAst::FacesDilemma { player } => {
            Ok(mtg_ir::trigger::EventPattern::FacesDilemma {
                player: player.clone(),
            })
        }
        EventPatternAst::FlipsCoin { player } => Ok(mtg_ir::trigger::EventPattern::FlipsCoin {
            player: player.clone(),
        }),
        EventPatternAst::WinsCoinFlip { player } => {
            Ok(mtg_ir::trigger::EventPattern::WinsCoinFlip {
                player: player.clone(),
            })
        }
        EventPatternAst::LosesCoinFlip { player } => {
            Ok(mtg_ir::trigger::EventPattern::LosesCoinFlip {
                player: player.clone(),
            })
        }
        EventPatternAst::RollsDie { player, result } => {
            Ok(mtg_ir::trigger::EventPattern::RollsDie {
                player: player.clone(),
                result: *result,
            })
        }
        EventPatternAst::CardRevealed { filter } => {
            Ok(mtg_ir::trigger::EventPattern::CardRevealed {
                filter: lower_spell_filter(filter)?,
                player: mtg_ir::trigger::PlayerFilter::You,
            })
        }
        EventPatternAst::TappedForMana { filter, player } => {
            Ok(mtg_ir::trigger::EventPattern::TappedForMana {
                filter: lower_filter(filter)?,
                player: player.clone(),
            })
        }
    }
}

/// Whether a filter picks out the object that its source is attached to.
fn names_attached_object(filter: &Filter) -> bool {
    match filter {
        Filter::AttachedToSelf => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(names_attached_object),
        _ => false,
    }
}

pub fn lower_condition(
    cond: &ConditionAst,
    ctx: &mut LoweringContext,
) -> Result<mtg_ir::trigger::Condition, ParseError> {
    match cond {
        ConditionAst::YourTurn => Ok(mtg_ir::trigger::Condition::YourTurn),
        ConditionAst::YouControl(np) => {
            Ok(mtg_ir::trigger::Condition::YouControl(lower_filter(np)?))
        }
        ConditionAst::ControlCount { filter, cmp, count } => {
            Ok(mtg_ir::trigger::Condition::ControlCount {
                filter: lower_filter(filter)?,
                cmp: *cmp,
                count: lower_value(count, ctx)?,
            })
        }
        ConditionAst::Compare { lhs, cmp, rhs } => {
            let previous = std::mem::replace(&mut ctx.its_is_source, true);
            let lowered = lower_value(lhs, ctx).and_then(|lhs| {
                lower_value(rhs, ctx).map(|rhs| mtg_ir::trigger::Condition::Compare {
                    lhs,
                    cmp: *cmp,
                    rhs,
                })
            });
            ctx.its_is_source = previous;
            lowered
        }
        ConditionAst::LifeTotal { cmp, value } => Ok(mtg_ir::trigger::Condition::LifeTotal {
            player: PlayerRef::You,
            cmp: *cmp,
            value: lower_value(value, ctx)?,
        }),
        ConditionAst::SourceInZone(zone) => Ok(mtg_ir::trigger::Condition::SourceInZone(*zone)),
        ConditionAst::SourceNotInZones(zones) => {
            Ok(mtg_ir::trigger::Condition::SourceNotInZones(zones.clone()))
        }
        ConditionAst::All(parts) => parts
            .iter()
            .map(|part| lower_condition(part, ctx))
            .collect::<Result<_, _>>()
            .map(mtg_ir::trigger::Condition::All),
        ConditionAst::HasCounter { counter } => Ok(mtg_ir::trigger::Condition::HasCounter {
            target: ObjRef::Source,
            counter: *counter,
        }),
        ConditionAst::TargetsMatch(np) => {
            Ok(mtg_ir::trigger::Condition::TargetsMatch(lower_filter(np)?))
        }
        ConditionAst::Not(inner) => Ok(mtg_ir::trigger::Condition::Not(Box::new(lower_condition(
            inner, ctx,
        )?))),
        ConditionAst::AttackedThisTurn => Ok(mtg_ir::trigger::Condition::AttackedThisTurn),
        ConditionAst::HadToAttack => Ok(mtg_ir::trigger::Condition::HadToAttack),
        ConditionAst::AllTriggerConditionsThisTurn => {
            Ok(mtg_ir::trigger::Condition::AllTriggerConditionsThisTurn)
        }
        ConditionAst::WasKicked => Ok(mtg_ir::trigger::Condition::WasKicked),
        ConditionAst::PaidAsEntered => Ok(mtg_ir::trigger::Condition::PaidAsEntered),
        ConditionAst::ChoseWord(word) => Ok(mtg_ir::trigger::Condition::ChoseWord(word.clone())),
        ConditionAst::AbilityResolvedThisTurn(n) => {
            Ok(mtg_ir::trigger::Condition::AbilityResolvedThisTurn(*n))
        }
    }
}

pub fn lower_cost(cost: &CostAst, ctx: &mut LoweringContext) -> Result<Cost, ParseError> {
    match cost {
        CostAst::Tap => Ok(Cost::Tap),
        CostAst::Untap => Ok(Cost::Untap),
        CostAst::Mana(mc) => Ok(Cost::Mana(mc.clone())),
        CostAst::SacrificeSelf => Ok(Cost::SacrificeSelf),
        CostAst::SacrificeGranter => Ok(Cost::SacrificeGranter),
        CostAst::ExileSelfFromGraveyard => Ok(Cost::ExileSelfFromGraveyard),
        CostAst::MayExileFromGraveyard { cards, max } => Ok(Cost::MayExileFromGraveyard {
            filter: lower_card_filter(cards)?,
            max: *max,
        }),
        CostAst::Sacrifice(np) => {
            let filter = lower_filter(np)?;
            let count = match np.determiner {
                Some(DeterminerAst::NTarget(n)) | Some(DeterminerAst::UpToTarget(n)) => {
                    Qty::from(n)
                }
                _ => Qty::ONE,
            };
            Ok(Cost::Sacrifice {
                filter,
                count: Value::Fixed(count),
            })
        }
        CostAst::PayLife(val) => {
            let v = lower_value(val, ctx)?;
            Ok(Cost::PayLife(v))
        }
        CostAst::Loyalty(amt) => Ok(Cost::Loyalty(*amt)),
        CostAst::Crew(power) => Ok(Cost::Crew(*power)),
        CostAst::Discard(val) => {
            let v = lower_value(val, ctx)?;
            Ok(Cost::DiscardCard(v))
        }
        CostAst::Kicker(mc) => Ok(Cost::Kicker(mc.clone())),
        CostAst::Flashback(mc) => Ok(Cost::Flashback(mc.clone())),
        CostAst::Morph(mc) => Ok(Cost::Morph(mc.clone())),
        CostAst::Megamorph(mc) => Ok(Cost::Megamorph(mc.clone())),
        CostAst::Disguise(mc) => Ok(Cost::Disguise(mc.clone())),
        CostAst::Mutate(mc) => Ok(Cost::Mutate(mc.clone())),
        CostAst::Alternative(mc) => Ok(Cost::Mana(mc.clone())),
        CostAst::PayPlayerCounters(kind, val) => Ok(Cost::PayPlayerCounters {
            kind: *kind,
            count: lower_value(val, ctx)?,
        }),
        CostAst::ManaCostOf(np) => Ok(Cost::ManaCostOf(ctx.resolve_ref(&np.head)?)),
    }
}

pub fn lower_sentence(sentence: &SentenceAst, ctx: &mut LoweringContext) -> Result<(), ParseError> {
    if let Some(ForEachAst::Leading(subject)) = &sentence.for_each {
        match subject {
            SubjectAst::EachOpponent => {
                let has_target = sentence.verbs.iter().any(|v| {
                    matches!(
                        v,
                        VerbAst::Destroy { .. }
                            | VerbAst::Exile { .. }
                            | VerbAst::ExileFaceDown { .. }
                            | VerbAst::Tap { .. }
                            | VerbAst::Untap { .. }
                            | VerbAst::DealDamage { .. }
                            | VerbAst::DealDamageDivided { .. }
                            | VerbAst::PutCounters { .. }
                            | VerbAst::PumpAndKeywords { .. }
                            | VerbAst::PumpByX { .. }
                            | VerbAst::ChangeText { .. }
                            | VerbAst::SetName { .. }
                            | VerbAst::Restrict { .. }
                            | VerbAst::BecomeTypes { .. }
                            | VerbAst::ExchangeText { .. }
                            | VerbAst::GainControl { .. }
                            | VerbAst::Transform { .. }
                            | VerbAst::UnlockDoor { .. }
                            | VerbAst::LockDoor { .. }
                            | VerbAst::TurnFaceDown { .. }
                            | VerbAst::TurnFaceUp { .. }
                            | VerbAst::RevealFaceDown { .. }
                            | VerbAst::ReturnToHand { .. }
                            | VerbAst::PutOnTopOfLibrary { .. }
                            | VerbAst::BecomeCopy { .. }
                            | VerbAst::Flip { .. }
                    )
                });
                if !has_target {
                    return Err(unsupported("\"For each opponent\" repetition"));
                }
                ctx.x_binding = match &sentence.where_x {
                    Some(value) => Some(lower_value(value, ctx)?),
                    None => None,
                };
                for verb in &sentence.verbs {
                    let mut eff = lower_verb(verb, sentence, ctx)?;
                    rewrite_controlled_by(&mut eff, |player| {
                        (*player == PlayerRef::TriggeringPlayer)
                            .then_some(Filter::Controller(TargetController::Opponent))
                    });
                    if let Some(spec) = eff.target_spec_mut() {
                        spec.filter = TargetFilter::PerOpponent(Box::new(spec.filter.clone()));
                    }
                    ctx.steps.push(eff);
                }
                ctx.x_binding = None;
                return Ok(());
            }
            _ => return Err(unsupported("\"For each player\" repetition")),
        }
    }

    ctx.x_binding = match &sentence.where_x {
        Some(value) => Some(lower_value(value, ctx)?),
        None => None,
    };

    let result = sentence.verbs.iter().try_for_each(|verb| {
        let step_idx = ctx.steps.len();
        if let VerbAst::SpendManaOnlyOnSpells { spells, forbid } = verb {
            let Some(Effect::AddMana { player, mana }) = ctx.steps.pop() else {
                return Err(unsupported("A mana restriction without mana before it"));
            };
            ctx.steps.push(Effect::AddRestrictedMana {
                player,
                mana,
                restriction: if *forbid {
                    mtg_ir::mana_production::ManaRestriction::NotCastSpells {
                        filter: lower_spell_filter(spells)?,
                    }
                } else {
                    mtg_ir::mana_production::ManaRestriction::CastSpells {
                        filter: lower_spell_filter(spells)?,
                    }
                },
            });
            return Ok(());
        }
        if let VerbAst::EndEffectFor { cost } = verb {
            let mut lowered = Vec::new();
            for c in cost {
                lowered.push(lower_cost(c, ctx)?);
            }
            let Some(Effect::BecomeAura { end_cost }) = ctx
                .steps
                .iter_mut()
                .rev()
                .find(|e| matches!(e, Effect::BecomeAura { .. }))
            else {
                return Err(unsupported("Ending an effect that did not start"));
            };
            *end_cost = lowered;
            return Ok(());
        }
        if matches!(verb, VerbAst::ExcessDamageToController) {
            let Some(Effect::DealDamage { target, amount }) = ctx.steps.pop() else {
                return Err(unsupported("Excess damage without damage before it"));
            };
            ctx.steps
                .push(Effect::DealDamageExcessToController { target, amount });
            return Ok(());
        }
        let eff = lower_verb(verb, sentence, ctx)?;
        ctx.steps.push(eff);
        let attach_to = match verb {
            VerbAst::ReturnFromGraveyard { attach_to, .. }
            | VerbAst::CreateTokenCopy { attach_to, .. } => attach_to.as_ref(),
            _ => None,
        };
        let combat = match verb {
            VerbAst::ReturnFromGraveyard { combat, .. } | VerbAst::CreateToken { combat, .. } => {
                combat.as_ref()
            }
            _ => None,
        };
        if let Some(entry) = combat {
            let entry = lower_combat_entry(entry, ctx)?;
            ctx.steps.push(Effect::EnterCombat {
                object: Affected::Ref(ObjRef::Result(step_idx)),
                entry,
            });
        }
        if let Some(attach_np) = attach_to {
            if !is_targeted(attach_np) {
                return Err(unsupported("Attaching to a non-targeted permanent"));
            }
            let attach_target = lower_target_spec(attach_np, ctx)?;
            ctx.steps.push(Effect::AttachEntering {
                object: ObjRef::Result(step_idx),
                target: attach_target,
            });
        }
        if let VerbAst::CreateToken {
            attach_to: Some(np),
            ..
        } = verb
        {
            let target = lower_target_spec(np, ctx)?;
            ctx.steps.push(Effect::AttachCreatedToken { target });
        }
        Ok(())
    });
    ctx.x_binding = None;
    result
}

fn lower_combat_entry(
    entry: &CombatEntryAst,
    ctx: &mut LoweringContext,
) -> Result<mtg_ir::effect::CombatEntry, ParseError> {
    use mtg_ir::effect::{CombatEntry, DefenderSpec};
    match entry {
        CombatEntryAst::Attacking { tapped, defender } => Ok(CombatEntry::Attacking {
            tapped: *tapped,
            defender: match defender {
                None => DefenderSpec::Choose,
                Some(subject) => DefenderSpec::Player(ctx.resolve_player(subject)?),
            },
        }),
        CombatEntryAst::Blocking(np) => {
            if !is_targeted(np) {
                return Err(unsupported("Blocking something that is not targeted"));
            }
            Ok(CombatEntry::Blocking {
                attacker: lower_target_spec(np, ctx)?,
            })
        }
    }
}

fn takes_for_each(verb: &VerbAst) -> bool {
    matches!(
        verb,
        VerbAst::Draw { .. }
            | VerbAst::GainLife { .. }
            | VerbAst::LoseLife { .. }
            | VerbAst::GivePlayerCounters { .. }
            | VerbAst::DealDamage { .. }
            | VerbAst::DealDamageDivided { .. }
            | VerbAst::CreateToken { .. }
            | VerbAst::PutCounters { .. }
            | VerbAst::AddMana { .. }
    )
}

fn amount_with_for_each(
    value: &ValueAst,
    sentence: &SentenceAst,
    ctx: &LoweringContext,
) -> Result<Value, ParseError> {
    let base = lower_value(value, ctx)?;
    match &sentence.for_each {
        Some(for_each) => apply_for_each(base, for_each, ctx),
        None => Ok(base),
    }
}

pub fn lower_verb(
    verb: &VerbAst,
    sentence: &SentenceAst,
    ctx: &mut LoweringContext,
) -> Result<Effect, ParseError> {
    if matches!(sentence.for_each, Some(ForEachAst::Trailing(_))) && !takes_for_each(verb) {
        return Err(unsupported("\"for each\" on this effect"));
    }
    match verb {
        VerbAst::Destroy { target, .. } => Ok(Effect::Destroy {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Exile {
            target,
            until: None,
        } if is_targeted(target) && target.head == HeadNounAst::Card => {
            let filter = lower_card_target_filter(target)?;
            ctx.target_count += 1;
            Ok(Effect::ReturnCard {
                target: TargetSpec::single(TargetFilter::CardInYourGraveyard(filter)),
                to: mtg_ir::zone::ZoneKind::Exile,
                transformed: false,
            })
        }
        VerbAst::Exile { target, until } => Ok(Effect::Exile {
            target: lower_affected(target, ctx)?,
            until: *until,
        }),
        VerbAst::ExileFaceDown { target } => Ok(Effect::ExileFaceDown {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::MayCastExiled => {
            let Some(previous) = ctx.steps.len().checked_sub(1) else {
                return Err(unsupported("That card with nothing before it"));
            };
            Ok(Effect::MayCastExiled {
                object: ObjRef::Result(previous),
            })
        }
        VerbAst::ReturnExiledWith { to } => Ok(Effect::ReturnExiledWith { to: *to }),
        VerbAst::ReturnToHand { target } => Ok(Effect::ReturnToHand {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::PutOnTopOfLibrary { target } => Ok(Effect::PutOnTopOfLibrary {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Tap { target } => Ok(Effect::Tap {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Untap { target } => Ok(Effect::Untap {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Retarget {
            target,
            must_change,
            limit,
        } => {
            if !is_targeted(target) || target.head != HeadNounAst::Spell {
                return Err(unsupported(
                    "Changing targets of something but a target spell",
                ));
            }
            let spec = lower_target_spec(target, ctx)?;
            Ok(Effect::Retarget {
                target: spec,
                must_change: *must_change,
                limit: *limit,
            })
        }
        VerbAst::CounterSpell { target } => {
            if !is_targeted(target)
                || !matches!(target.head, HeadNounAst::Spell | HeadNounAst::Ability)
            {
                return Err(unsupported(
                    "Countering something other than a target spell or ability",
                ));
            }
            let spec = lower_target_spec(target, ctx)?;
            Ok(Effect::CounterSpell { target: spec })
        }
        VerbAst::DrawRevealDiscardUnlessLand { player } => {
            Ok(Effect::DrawRevealDiscardUnlessLand {
                player: ctx.resolve_player(player)?,
            })
        }
        VerbAst::Draw { player, count } => {
            let p_ref = ctx.resolve_player(player)?;
            Ok(Effect::Draw {
                player: p_ref,
                count: amount_with_for_each(count, sentence, ctx)?,
            })
        }
        VerbAst::SetLife { player, value } => Ok(Effect::SetLife {
            player: ctx.resolve_player(player)?,
            value: lower_value(value, ctx)?,
        }),
        VerbAst::GainLife { player, amount } => {
            let p_ref = ctx.resolve_player(player)?;
            Ok(Effect::GainLife {
                player: p_ref,
                amount: amount_with_for_each(amount, sentence, ctx)?,
            })
        }
        VerbAst::LoseLife { player, amount } => {
            let p_ref = ctx.resolve_player(player)?;
            Ok(Effect::LoseLife {
                player: p_ref,
                amount: amount_with_for_each(amount, sentence, ctx)?,
            })
        }
        VerbAst::DealDamageDivided { amount, target, .. } => {
            let amount = amount_with_for_each(amount, sentence, ctx)?;
            match lower_affected(target, ctx)? {
                Affected::Target(spec) if spec.count >= 2 => Ok(Effect::DealDamageDivided {
                    target: spec,
                    amount,
                }),
                _ => Err(ParseError::Unparsed(Default::default())),
            }
        }
        VerbAst::GameResult { player, result } => Ok(Effect::GameResult {
            player: ctx.resolve_player(player)?,
            result: *result,
        }),
        VerbAst::TakeFromOutsideGame { player, card } => Ok(Effect::TakeFromOutsideGame {
            filter: lower_card_filter(card)?,
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::CreateNamedToken { name, player } => Ok(Effect::CreateNamedToken {
            name: name.clone(),
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::CreateEmblem { player, abilities } => {
            let granted_scope = ctx.scope.granted();
            let mut lowered = Vec::new();
            for ab in abilities {
                let mut sub_costs = Vec::new();
                lowered.push(lower_ability(ab, granted_scope, &mut sub_costs)?);
            }
            Ok(Effect::CreateEmblem {
                player: ctx.resolve_player(player)?,
                abilities: lowered,
            })
        }
        VerbAst::GivePlayerCounters {
            player,
            counter,
            count,
        } => Ok(Effect::GivePlayerCounters {
            player: ctx.resolve_player(player)?,
            counter: *counter,
            count: amount_with_for_each(count, sentence, ctx)?,
        }),
        VerbAst::DealDamage {
            source,
            amount,
            target,
        } => {
            let amount = amount_with_for_each(amount, sentence, ctx)?;
            let target = lower_damage_target(target, ctx)?;
            Ok(if *source == SubjectAst::GranterToken {
                Effect::DealDamageFrom {
                    source: ObjRef::Granter,
                    target,
                    amount,
                }
            } else {
                Effect::DealDamage { target, amount }
            })
        }
        VerbAst::CreateToken {
            attach_to: _,
            supertypes,
            count,
            power,
            toughness,
            colors,
            subtypes,
            card_types,
            keywords,
            abilities,
            name,
            player,
            combat: _,
        } => {
            let p_ref = ctx.resolve_player(player)?;
            let mut token_abilities = Vec::new();
            for ability in abilities {
                let mut ignored_costs = Vec::new();
                token_abilities.push(lower_ability(ability, ctx.scope, &mut ignored_costs)?);
            }
            Ok(Effect::CreateToken {
                count: amount_with_for_each(count, sentence, ctx)?,
                power: *power,
                toughness: *toughness,
                colors: colors.clone(),
                subtypes: subtypes.clone(),
                card_types: card_types.clone(),
                keywords: keywords.clone(),
                abilities: token_abilities,
                player: p_ref,
                name: name.clone(),
                supertypes: supertypes.clone(),
            })
        }
        VerbAst::PutCounters {
            target,
            counter,
            count,
        } => {
            let count = amount_with_for_each(count, sentence, ctx)?;
            let target = lower_affected(target, ctx)?;
            Ok(Effect::PutCounters {
                target,
                counter: *counter,
                count,
            })
        }
        VerbAst::RemoveCounters {
            target,
            counter,
            count,
        } => {
            let count = amount_with_for_each(count, sentence, ctx)?;
            let target = lower_affected(target, ctx)?;
            Ok(Effect::RemoveCounters {
                target,
                counter: *counter,
                count,
            })
        }
        VerbAst::PutSticker { class, target } => Ok(Effect::PutSticker {
            class: *class,
            filter: lower_filter(target)?,
        }),
        VerbAst::MoveAllCounters { to } => Ok(Effect::MoveAllCounters {
            from: mtg_ir::obj_ref::ObjRef::Source,
            to: lower_affected(to, ctx)?,
        }),
        VerbAst::MoveCounters {
            from,
            to,
            counter,
            count,
        } => {
            let count = amount_with_for_each(count, sentence, ctx)?;
            let from = lower_affected(from, ctx)?;
            let to = lower_affected(to, ctx)?;
            Ok(Effect::MoveCounters {
                from,
                to,
                counter: *counter,
                count,
            })
        }
        VerbAst::SpendManaOnlyOnSpells { .. } => Err(unsupported("A mana restriction here")),
        VerbAst::ExcessDamageToController => Err(unsupported("Excess damage here")),
        VerbAst::BecomeAura => Ok(Effect::BecomeAura {
            end_cost: Vec::new(),
        }),
        VerbAst::EndEffectFor { .. } => Err(unsupported("Ending an effect here")),
        VerbAst::AddMana { player, production } => {
            let p_ref = ctx.resolve_player(player)?;
            let mana = lower_mana(production, sentence, ctx)?;
            Ok(Effect::AddMana {
                player: p_ref,
                mana,
            })
        }
        VerbAst::ChangeText { target, kind, to } => Ok(Effect::ChangeText {
            target: lower_affected(target, ctx)?,
            kind: *kind,
            from: None,
            to: to.clone(),
        }),
        VerbAst::ExchangeText { target } => Ok(Effect::ExchangeText {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::SetName {
            target,
            name,
            until_end_of_turn,
        } => Ok(Effect::Continuous {
            affected: lower_affected(target, ctx)?,
            modifications: vec![ContinuousModification::SetName(name.clone())],
            duration: if *until_end_of_turn {
                mtg_ir::continuous::EffectDuration::UntilEndOfTurn
            } else {
                mtg_ir::continuous::EffectDuration::Indefinite
            },
        }),
        VerbAst::NextSpellCostReduction { reduction } => Ok(Effect::NextSpellCostReduction {
            reduction: reduction.clone(),
        }),
        VerbAst::PumpByX {
            target,
            power,
            power_is_x,
            toughness,
            toughness_is_x,
        } => {
            let part = |value: i32, is_x: bool| -> Value {
                match (is_x, value < 0) {
                    (true, false) => Value::X,
                    (true, true) => {
                        Value::Difference(Box::new(Value::Fixed(Qty::ZERO)), Box::new(Value::X))
                    }
                    (false, _) => Value::Fixed(Qty::from(value as i64)),
                }
            };
            Ok(Effect::PumpByValue {
                affected: lower_affected(target, ctx)?,
                power: part(*power, *power_is_x),
                toughness: part(*toughness, *toughness_is_x),
            })
        }
        VerbAst::PumpAndKeywords {
            target,
            power_mod,
            toughness_mod,
            keywords,
            ..
        } => Ok(Effect::ContinuousMod {
            affected: lower_affected(target, ctx)?,
            power_mod: *power_mod,
            toughness_mod: *toughness_mod,
            keywords: keywords.clone(),
        }),
        VerbAst::Sacrifice { player, target } => {
            if matches!(
                target.head,
                HeadNounAst::SelfToken | HeadNounAst::GranterToken
            ) || is_reference(target)
            {
                if !matches!(
                    *player,
                    SubjectAst::You | SubjectAst::SelfToken | SubjectAst::GranterToken
                ) {
                    return Err(unsupported("Sacrifice by another player"));
                }
                return Ok(Effect::Sacrifice {
                    target: lower_affected(target, ctx)?,
                });
            }
            if is_targeted(target)
                || matches!(
                    target.determiner,
                    Some(DeterminerAst::All | DeterminerAst::Each)
                )
            {
                return Err(unsupported("Sacrifice of a chosen permanent"));
            }
            let player_ref = ctx.resolve_player(player)?;
            let filter = lower_filter(target)?;
            Ok(Effect::SacrificeChoice {
                player: player_ref,
                filter,
                count: Value::Fixed(Qty::ONE),
            })
        }
        VerbAst::CreateDelayedTrigger {
            ability,
            one_shot,
            until_end_of_turn,
        } => Ok(Effect::CreateDelayedTrigger {
            ability: Box::new(lower_triggered_ability(ability, ctx.scope, false)?),
            one_shot: *one_shot,
            until_end_of_turn: *until_end_of_turn,
        }),
        VerbAst::GrantTrigger {
            target,
            ability,
            until_end_of_turn,
        } => Ok(Effect::GrantTrigger {
            target: lower_affected(target, ctx)?,
            ability: Box::new(lower_triggered_ability(ability, ctx.scope, false)?),
            until_end_of_turn: *until_end_of_turn,
        }),
        VerbAst::PayAnyNumberOfTimes { cost } => {
            let mut ir_cost = Vec::new();
            for c in cost {
                ir_cost.push(lower_cost(c, ctx)?);
            }
            Ok(Effect::PayAnyNumberOfTimes { cost: ir_cost })
        }
        VerbAst::Conditional {
            condition,
            sentence: inner,
            instead,
        } => {
            let cond = lower_condition(condition, ctx)?;
            let mut sub_ctx = ctx.sub_context();
            sub_ctx.is_triggered = ctx.is_triggered;
            lower_sentence(inner, &mut sub_ctx)?;
            if *instead {
                let Some(previous) = ctx.steps.pop() else {
                    return Err(unsupported("\"instead\" with nothing to replace"));
                };
                if let Effect::DealDamage {
                    target: replaced, ..
                } = &previous
                {
                    for step in &mut sub_ctx.steps {
                        if let Effect::DealDamage { target, .. } = step
                            && matches!(target, Affected::Players(PlayerRef::TriggeringPlayer))
                        {
                            *target = replaced.clone();
                        }
                    }
                } else if let Some(spec) = previous.target_spec().filter(|spec| {
                    matches!(spec.filter, TargetFilter::Player | TargetFilter::Opponent)
                }) {
                    replace_that_player(&mut sub_ctx.steps, &PlayerRef::Target(spec.clone()));
                }
                return Ok(Effect::SelfReplacement {
                    condition: cond,
                    replacement: sub_ctx.steps,
                    replaced: Box::new(previous),
                });
            }
            Ok(Effect::Conditional {
                condition: cond,
                effects: sub_ctx.steps,
            })
        }
        VerbAst::ChooseColor => Ok(Effect::ChooseColor),
        VerbAst::PreventFromChosenSource {
            source_filter,
            target,
            amount,
        } => Ok(Effect::PreventDamageFromChosenSource {
            source_filter: source_filter.clone(),
            target: target.clone(),
            amount: amount.as_ref().map(|v| lower_value(v, ctx)).transpose()?,
        }),
        VerbAst::NoteAmount { value } => Ok(Effect::NoteAmount {
            value: lower_value(value, ctx)?,
        }),
        VerbAst::ReflexiveTrigger { ability } => Ok(Effect::ReflexiveTrigger {
            ability: Box::new(lower_triggered_ability(ability, ctx.scope, false)?),
        }),
        VerbAst::CreateReplacement {
            replacement,
            duration,
        } => {
            let repl = lower_replacement(replacement, ctx)?;
            let dur = lower_duration(duration);
            Ok(Effect::CreateReplacement {
                replacement: Box::new(repl),
                duration: dur,
            })
        }
        VerbAst::CreateTokenCopy {
            target,
            count,
            exceptions,
            player,
            attach_to: _,
        } => {
            if is_reference(target) {
                let mut exc_ir = Vec::new();
                for ex in exceptions {
                    exc_ir.push(lower_continuous_modification(ex, ctx)?);
                }
                return Ok(Effect::CreateTokenCopyOfLastTarget {
                    count: lower_value(count, ctx)?,
                    exceptions: exc_ir,
                    player: ctx.resolve_player(player)?,
                });
            }
            if !is_targeted(target) {
                return Err(unsupported("A copy of something that is not a target"));
            }
            let target_spec = lower_target_spec(target, ctx)?;
            let cnt = lower_value(count, ctx)?;
            let p_ref = ctx.resolve_player(player)?;
            let mut exc_ir = Vec::new();
            for ex in exceptions {
                exc_ir.push(lower_continuous_modification(ex, ctx)?);
            }
            Ok(Effect::CreateTokenCopy {
                target: target_spec,
                count: cnt,
                exceptions: exc_ir,
                player: p_ref,
            })
        }
        VerbAst::CopySpell {
            target,
            choose_new_targets,
        } => {
            if !is_targeted(target) && !is_reference(target) {
                return Err(unsupported("A copy of something that is not a target"));
            }
            Ok(Effect::CopySpell {
                target: lower_affected(target, ctx)?,
                choose_new_targets: *choose_new_targets,
            })
        }
        VerbAst::CopyForEachCouldTarget { target, candidates } => {
            if !is_reference(target) {
                return Err(unsupported("Copying something that is not \"that spell\""));
            }
            let mut plain = candidates.clone();
            plain.determiner = None;
            let filter = target_filter_of(&plain, false)?;
            Ok(Effect::CopyForEachCouldTarget {
                spell: lower_affected(target, ctx)?,
                candidates: filter,
            })
        }
        VerbAst::CopyWithTarget { target, new_target } => {
            if !is_reference(target) || !is_targeted(new_target) {
                return Err(unsupported("A copy with a new target of that kind"));
            }
            Ok(Effect::CopyWithTarget {
                spell: lower_affected(target, ctx)?,
                new_target: lower_target_spec(new_target, ctx)?,
            })
        }
        VerbAst::NoteCardName { target } => Ok(Effect::NoteCardName {
            card: lower_graveyard_card_target(target, ctx)?,
        }),
        VerbAst::CastNotedCopy { without_paying } => Ok(Effect::CastNotedCopy {
            without_paying: *without_paying,
        }),
        VerbAst::CastCopy {
            target,
            without_paying,
            transformed,
        } => {
            let cards = if is_reference(target) {
                lower_affected(target, ctx)?
            } else {
                lower_graveyard_card_target(target, ctx)?
            };
            Ok(Effect::CastCopy {
                cards,
                without_paying: *without_paying,
                transformed: *transformed,
            })
        }
        VerbAst::CopyAbility {
            target,
            choose_new_targets,
        } => {
            if !is_targeted(target) && !is_reference(target) {
                return Err(unsupported("A copy of something that is not a target"));
            }
            Ok(Effect::CopyAbility {
                target: lower_affected(target, ctx)?,
                choose_new_targets: *choose_new_targets,
            })
        }
        VerbAst::Attach { target } => {
            let target_spec = lower_target_spec(target, ctx)?;
            Ok(Effect::Attach {
                target: target_spec,
            })
        }
        VerbAst::Unattach => Ok(Effect::Unattach),
        VerbAst::Venture => Ok(Effect::Venture),
        VerbAst::VentureInto { subtype } => Ok(Effect::VentureInto {
            subtype: subtype.clone(),
        }),
        VerbAst::EnterCombat { target, entry } => Ok(Effect::EnterCombat {
            object: lower_affected(target, ctx)?,
            entry: lower_combat_entry(entry, ctx)?,
        }),
        VerbAst::ReselectAttack { target } => Ok(Effect::ReselectAttack {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::BecomeCopy {
            becomers,
            target,
            duration,
        } => {
            if !is_targeted(target) {
                return Err(unsupported("A copy of something that is not a target"));
            }
            let becomers = match becomers {
                Some(np) => Some(lower_filter(np)?),
                None => None,
            };
            Ok(Effect::BecomeCopy {
                becomers,
                target: lower_target_spec(target, ctx)?,
                duration: lower_duration(duration),
            })
        }
        VerbAst::Transform { target } => Ok(Effect::Transform {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::UnlockDoor { target } => Ok(Effect::UnlockDoor {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::LockDoor { target } => Ok(Effect::LockDoor {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Manifest { kind } => Ok(Effect::Manifest {
            player: mtg_ir::obj_ref::PlayerRef::You,
            kind: *kind,
        }),
        VerbAst::TurnFaceDown { target } => Ok(Effect::TurnFaceDown {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::TurnFaceUp { target } => Ok(Effect::TurnFaceUp {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::RevealFaceDown {
            target,
            if_type,
            optional,
        } => Ok(Effect::RevealFaceDown {
            target: lower_affected(target, ctx)?,
            if_type: *if_type,
            optional: *optional,
        }),
        VerbAst::PutExiledToGraveyard { owner } => Ok(Effect::PutExiledToGraveyard {
            owner: owner.clone(),
        }),
        VerbAst::Flicker {
            target,
            under_your_control,
        } => Ok(Effect::Flicker {
            under_your_control: *under_your_control,
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::OpenAttraction => Ok(Effect::OpenAttraction),
        VerbAst::RestartGame {
            leave_in_exile,
            then_battlefield,
        } => Ok(Effect::RestartGame {
            leave_in_exile: leave_in_exile.clone(),
            then_battlefield: *then_battlefield,
        }),
        VerbAst::BecomeDayNight { night, from_other } => Ok(Effect::BecomeDayNight {
            night: *night,
            from_other: *from_other,
        }),
        VerbAst::BecomeMonarch { player } => Ok(Effect::BecomeMonarch {
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::TakeInitiative { player } => Ok(Effect::TakeInitiative {
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::ControlPlayer { player } => Ok(Effect::ControlPlayer {
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::EndTurnOrPhase { combat_only } => Ok(Effect::EndTurnOrPhase {
            combat_only: *combat_only,
        }),
        VerbAst::SetPrepared { target, prepared } => Ok(Effect::SetPrepared {
            target: lower_affected(target, ctx)?,
            prepared: *prepared,
        }),
        VerbAst::Flip { target } => Ok(Effect::Flip {
            target: lower_affected(target, ctx)?,
        }),
        VerbAst::Mill { player, count } => {
            let player = ctx.resolve_player(player)?;
            Ok(Effect::Mill {
                count: amount_with_for_each(count, sentence, ctx)?,
                player,
            })
        }
        VerbAst::PutTopIntoHand { player, count } => {
            let player = ctx.resolve_player(player)?;
            Ok(Effect::PutTopIntoHand {
                count: amount_with_for_each(count, sentence, ctx)?,
                player,
            })
        }
        VerbAst::Discard { player, count } => {
            let player = ctx.resolve_player(player)?;
            Ok(Effect::Discard {
                count: amount_with_for_each(count, sentence, ctx)?,
                player,
            })
        }
        VerbAst::TurnStructure { change } => Ok(Effect::TurnStructure { change: *change }),
        VerbAst::DiscardHand { player } => {
            if matches!(player, SubjectAst::EachPlayer | SubjectAst::EachOpponent) {
                return Err(unsupported("Several players discarding"));
            }
            Ok(Effect::DiscardHand {
                player: ctx.resolve_player(player)?,
            })
        }
        VerbAst::PutInLibrary { target, position } => {
            if !is_targeted(target) || !matches!(target.head, HeadNounAst::Card) {
                return Err(unsupported("Putting something that is not a targeted card"));
            }
            let count = match target.determiner {
                Some(DeterminerAst::Target) => 1,
                Some(DeterminerAst::NTarget(n)) => n as u32,
                _ => return Err(unsupported("\"up to N target\"")),
            };
            let filter = lower_card_target_filter(target)?;
            ctx.target_count += 1;
            Ok(Effect::PutInLibrary {
                target: TargetSpec::new(TargetFilter::CardInYourGraveyard(filter), count),
                position: *position,
            })
        }
        VerbAst::ReturnFromGraveyard {
            target,
            from: mtg_ir::zone::ZoneKind::Graveyard,
            to,
            any_graveyard: false,
            attach_to: None,
            combat: None,
            transformed: false,
        } if matches!(
            target.determiner,
            Some(DeterminerAst::All | DeterminerAst::Each)
        ) && matches!(target.head, HeadNounAst::Card) =>
        {
            Ok(Effect::ReturnAllFromGraveyard {
                filter: lower_card_filter(target)?,
                to: *to,
            })
        }
        VerbAst::ReturnFromGraveyard {
            target,
            from,
            to,
            any_graveyard,
            attach_to: _,
            combat: _,
            transformed,
        } => {
            if matches!(target.head, HeadNounAst::GranterToken) {
                return Ok(Effect::ReturnGranter {
                    from: *from,
                    to: *to,
                });
            }
            if *from != mtg_ir::zone::ZoneKind::Graveyard {
                return Err(unsupported("Returning a card from exile"));
            }
            if matches!(target.head, HeadNounAst::SelfToken) {
                return Ok(Effect::ReturnSource {
                    from: mtg_ir::zone::ZoneKind::Graveyard,
                    to: *to,
                });
            }
            if !is_targeted(target) || !matches!(target.head, HeadNounAst::Card) {
                return Err(unsupported(
                    "Returning something that is not a targeted card",
                ));
            }
            if !matches!(target.determiner, Some(DeterminerAst::Target)) {
                return Err(unsupported("\"up to N target\""));
            }
            let filter = lower_card_target_filter(target)?;
            ctx.target_count += 1;
            Ok(Effect::ReturnCard {
                target: TargetSpec::single(if *any_graveyard {
                    TargetFilter::CardInAnyGraveyard(filter)
                } else {
                    TargetFilter::CardInYourGraveyard(filter)
                }),
                to: *to,
                transformed: *transformed,
            })
        }
        VerbAst::CounterAllSpells { except_source } => Ok(Effect::CounterAllSpells {
            except_source: *except_source,
        }),
        VerbAst::SwitchPt { target } => Ok(Effect::Continuous {
            affected: lower_affected(target, ctx)?,
            modifications: vec![ContinuousModification::SwitchPt],
            duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
        }),
        VerbAst::BecomeTypes {
            target,
            modifications,
        } => {
            let mut mods = Vec::new();
            for m in modifications {
                mods.push(lower_continuous_modification(m, ctx)?);
            }
            Ok(Effect::Continuous {
                affected: lower_affected(target, ctx)?,
                modifications: mods,
                duration: mtg_ir::continuous::EffectDuration::Indefinite,
            })
        }
        VerbAst::Restrict {
            target,
            modifications,
            duration,
        } => {
            let mut mods = Vec::new();
            for m in modifications {
                mods.push(lower_continuous_modification(m, ctx)?);
            }
            Ok(Effect::Continuous {
                affected: lower_affected(target, ctx)?,
                modifications: mods,
                duration: lower_duration(duration),
            })
        }
        VerbAst::UnlessPays {
            cost,
            verb,
            if_paid,
        } => {
            let inner = lower_verb(verb, sentence, ctx)?;
            let mut ir_cost = Vec::new();
            for c in cost {
                ir_cost.push(lower_cost(c, ctx)?);
            }
            Ok(Effect::UnlessPays {
                cost: ir_cost,
                effect: Box::new(inner),
                if_paid: *if_paid,
            })
        }
        VerbAst::BecomesArtifactCreatureUntilEndOfTurn => Ok(Effect::Continuous {
            affected: mtg_ir::effect::Affected::Ref(ObjRef::Source),
            modifications: vec![mtg_ir::continuous::ContinuousModification::AddType(
                mtg_ir::card_type::CardType::Creature,
            )],
            duration: mtg_ir::continuous::EffectDuration::UntilEndOfTurn,
        }),
        VerbAst::GainControl { target, duration } => {
            let affected = lower_affected(target, ctx)?;
            let dur = lower_duration(duration);
            Ok(Effect::Continuous {
                affected,
                modifications: vec![
                    mtg_ir::continuous::ContinuousModification::ChangeController(0),
                ],
                duration: dur,
            })
        }
        VerbAst::PreventAllDamageFrom { target, duration } => {
            let dur = lower_duration(duration);
            Ok(Effect::PreventAllDamageFrom {
                target: lower_target_spec(target, ctx)?,
                duration: dur,
            })
        }
        VerbAst::ExileTopOfLibrary {
            count,
            player,
            face_down,
            look,
        } => {
            let p_ref = ctx.resolve_player(player)?;
            Ok(Effect::ExileTopOfLibrary {
                count: lower_value(count, ctx)?,
                player: p_ref,
                face_down: *face_down,
                look: *look,
            })
        }
        VerbAst::PutTopOntoBattlefield { player } => Ok(Effect::PutTopOntoBattlefield {
            player: ctx.resolve_player(player)?,
        }),
        VerbAst::MayCastResult { without_paying } => {
            let step = ctx
                .steps
                .iter()
                .rposition(|e| matches!(e, Effect::ExileTopOfLibrary { .. }))
                .ok_or_else(|| unsupported("May cast without an earlier exile-top step"))?;
            Ok(Effect::MayCastResult {
                step,
                without_paying: *without_paying,
            })
        }
        VerbAst::FlipCoin {
            player,
            check_face_only,
            on_win,
            on_lose,
            on_heads,
            on_tails,
        } => {
            let p_ref = ctx.resolve_player(player)?;
            let lower_branch = |sentences: &[SentenceAst]| -> Result<Vec<Effect>, ParseError> {
                let mut sub = ctx.sub_context();
                for s in sentences {
                    lower_sentence(s, &mut sub)?;
                }
                Ok(sub.steps)
            };
            Ok(Effect::FlipCoin {
                player: p_ref,
                check_face_only: *check_face_only,
                on_win: lower_branch(on_win)?,
                on_lose: lower_branch(on_lose)?,
                on_heads: lower_branch(on_heads)?,
                on_tails: lower_branch(on_tails)?,
            })
        }
        VerbAst::RollDie {
            player,
            dice,
            modifier,
            ignore_lowest,
            on_doubles,
            store_on_source,
        } => {
            let p_ref = ctx.resolve_player(player)?;
            let mut sub = ctx.sub_context();
            for s in on_doubles {
                lower_sentence(s, &mut sub)?;
            }
            Ok(Effect::RollDie {
                player: p_ref,
                dice: dice.clone(),
                modifier: *modifier,
                ignore_lowest: *ignore_lowest,
                results_table: Vec::new(),
                effects: Vec::new(),
                on_doubles: sub.steps,
                store_on_source: *store_on_source,
            })
        }
        VerbAst::RerollStoredDice { any_number } => Ok(Effect::RerollStoredDice {
            any_number: *any_number,
        }),
    }
}

fn lower_duration(duration: &DurationAst) -> mtg_ir::continuous::EffectDuration {
    use mtg_ir::continuous::EffectDuration;
    match duration {
        DurationAst::UntilEndOfTurn => EffectDuration::UntilEndOfTurn,
        DurationAst::UntilEndOfCombat => EffectDuration::UntilEndOfCombat,
        DurationAst::UntilYourNextTurn => EffectDuration::UntilYourNextTurn,
        DurationAst::WhileSourceOnBattlefield => EffectDuration::WhileSourceOnBattlefield,
        DurationAst::Indefinite => EffectDuration::Indefinite,
    }
}

fn lower_damage_target(
    np: &NounPhraseAst,
    ctx: &mut LoweringContext,
) -> Result<Affected, ParseError> {
    let plain = np.adjectives.is_empty() && np.qualifiers.is_empty();
    match np.head {
        HeadNounAst::You if plain => Ok(Affected::Players(PlayerRef::You)),
        HeadNounAst::ThatPlayer if plain => Ok(Affected::Players(PlayerRef::TriggeringPlayer)),
        HeadNounAst::DefendingPlayer if plain => Ok(Affected::Players(
            ctx.resolve_player(&SubjectAst::DefendingPlayer)?,
        )),
        HeadNounAst::ItsController if plain => {
            let r = ctx.resolve_ref(&HeadNounAst::Its)?;
            Ok(Affected::Players(PlayerRef::Controller(r)))
        }
        HeadNounAst::Opponent | HeadNounAst::Player
            if plain && matches!(np.determiner, Some(DeterminerAst::Each)) =>
        {
            Ok(Affected::Players(if np.head == HeadNounAst::Opponent {
                PlayerRef::Each(Filter::Controller(TargetController::Opponent))
            } else {
                PlayerRef::Each(Filter::And(vec![]))
            }))
        }
        _ => lower_affected(np, ctx),
    }
}

pub fn lower_replacement(
    r: &ReplacementEffectAst,
    ctx: &mut LoweringContext,
) -> Result<mtg_ir::replacement::ReplacementEffect, ParseError> {
    let kind = match &r.kind {
        ReplacementKindAst::EntersTapped { filter } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            mtg_ir::replacement::ReplacementKind::EntersTapped { filter: f }
        }
        ReplacementKindAst::EntersWithCounters {
            filter,
            counter,
            count,
        } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            let cnt = lower_value(count, ctx)?;
            mtg_ir::replacement::ReplacementKind::EntersWithCounters {
                filter: f,
                counter: *counter,
                count: cnt,
            }
        }
        ReplacementKindAst::AsTurnedFaceUp { counter, count } => {
            mtg_ir::replacement::ReplacementKind::AsTurnedFaceUp {
                counter: *counter,
                count: lower_value(count, ctx)?,
            }
        }
        ReplacementKindAst::AsTurnedFaceUpAttach { filter, optional } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            mtg_ir::replacement::ReplacementKind::AsTurnedFaceUpAttach {
                filter: f,
                optional: *optional,
            }
        }
        ReplacementKindAst::AsEntersChoose { choice } => {
            mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                choice: choice.clone(),
            }
        }
        ReplacementKindAst::AsEntersExileFromGraveyard { cards } => {
            mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                choice: mtg_ir::replacement::AsEntersChoice::ExileFromGraveyard {
                    filter: lower_card_filter(cards)?,
                },
            }
        }
        ReplacementKindAst::AsEntersChoosePermanent { filter } => {
            mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                choice: mtg_ir::replacement::AsEntersChoice::Permanent {
                    filter: lower_filter(filter)?,
                },
            }
        }
        ReplacementKindAst::EntersAsCopy { filter, exceptions } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            let mut exc_ir = Vec::new();
            for ex in exceptions {
                exc_ir.push(lower_continuous_modification(ex, ctx)?);
            }
            mtg_ir::replacement::ReplacementKind::EntersAsCopy {
                filter: f,
                exceptions: exc_ir,
            }
        }
        ReplacementKindAst::ZoneChange {
            filter,
            from,
            to,
            replacement_to,
            delayed,
        } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            let delayed = match delayed {
                Some(ability) => Some(Box::new(lower_triggered_ability(
                    ability, ctx.scope, false,
                )?)),
                None => None,
            };
            mtg_ir::replacement::ReplacementKind::ZoneChange {
                filter: f,
                from: *from,
                to: *to,
                replacement_to: *replacement_to,
                delayed,
            }
        }
        ReplacementKindAst::SkipPart {
            everyone,
            part,
            optional,
            then,
        } => {
            let mut sub_ctx = ctx.sub_context();
            for sentence in then {
                lower_sentence(sentence, &mut sub_ctx)?;
            }
            mtg_ir::replacement::ReplacementKind::SkipPart {
                player: if *everyone {
                    mtg_ir::trigger::PlayerFilter::Any
                } else {
                    mtg_ir::trigger::PlayerFilter::You
                },
                part: *part,
                optional: *optional,
                then: sub_ctx.steps,
            }
        }
        ReplacementKindAst::PreventDamageFromSources { filter } => {
            mtg_ir::replacement::ReplacementKind::Damage {
                source_filter: Some(filter.clone()),
                target_filter: Some(mtg_ir::DamageTargetFilter::Player(
                    mtg_ir::trigger::PlayerFilter::You,
                )),
                is_combat: None,
                modification: mtg_ir::replacement::DamageModification::PreventAll,
            }
        }
        ReplacementKindAst::Draw {
            player,
            step,
            action,
        } => {
            let p = lower_player_filter(player)?;
            mtg_ir::replacement::ReplacementKind::Draw {
                player: p,
                step: *step,
                action: *action,
            }
        }
        ReplacementKindAst::Damage {
            source_filter,
            target_filter,
            is_combat,
            modification,
        } => {
            let sf = source_filter.as_ref().map(lower_filter).transpose()?;
            let tf = target_filter
                .as_ref()
                .map(|t| match t {
                    DamageTargetFilterAst::Any => Ok(mtg_ir::DamageTargetFilter::Any),
                    DamageTargetFilterAst::Player(p) => {
                        Ok(mtg_ir::DamageTargetFilter::Player(lower_player_filter(p)?))
                    }
                    DamageTargetFilterAst::Creature(opt_np) => {
                        let opt_f = opt_np.as_ref().map(lower_filter).transpose()?;
                        Ok(mtg_ir::DamageTargetFilter::Creature(opt_f))
                    }
                    DamageTargetFilterAst::Planeswalker => {
                        Ok(mtg_ir::DamageTargetFilter::Planeswalker)
                    }
                    DamageTargetFilterAst::Battle => Ok(mtg_ir::DamageTargetFilter::Battle),
                })
                .transpose()?;
            let modif = match modification {
                DamageModificationAst::Double => mtg_ir::replacement::DamageModification::Double,
                DamageModificationAst::Add(v) => {
                    mtg_ir::replacement::DamageModification::Add(lower_value(v, ctx)?)
                }
                DamageModificationAst::PreventAllThenGainLife => {
                    mtg_ir::replacement::DamageModification::PreventAllThenGainLife
                }
                DamageModificationAst::RedirectToSource => {
                    mtg_ir::replacement::DamageModification::RedirectToSource
                }
                DamageModificationAst::PreventAll => {
                    mtg_ir::replacement::DamageModification::PreventAll
                }
                DamageModificationAst::PreventNext(v) => {
                    mtg_ir::replacement::DamageModification::PreventNext(lower_value(v, ctx)?)
                }
                DamageModificationAst::Reduce(v) => {
                    mtg_ir::replacement::DamageModification::Reduce(lower_value(v, ctx)?)
                }
            };
            mtg_ir::replacement::ReplacementKind::Damage {
                source_filter: sf,
                target_filter: tf,
                is_combat: *is_combat,
                modification: modif,
            }
        }
        ReplacementKindAst::EntersUnderYourControl { filter } => {
            let f = filter.as_ref().map(lower_filter).transpose()?;
            mtg_ir::replacement::ReplacementKind::EntersUnderControl {
                filter: f,
                from: mtg_ir::trigger::PlayerFilter::Opponent,
            }
        }
        ReplacementKindAst::DamageCantBePrevented => {
            mtg_ir::replacement::ReplacementKind::DamageCantBePrevented
        }
        ReplacementKindAst::ManaProduction {
            player,
            filter,
            multiplier,
        } => mtg_ir::replacement::ReplacementKind::ManaProduction {
            player: lower_player_filter(player)?,
            filter: Some(lower_filter(filter)?),
            multiplier: *multiplier,
        },
        ReplacementKindAst::TokenCreation { player, multiplier } => {
            let p = lower_player_filter(player)?;
            mtg_ir::replacement::ReplacementKind::TokenCreation {
                player: p,
                multiplier: *multiplier,
            }
        }
        ReplacementKindAst::PayLifeExileTop { player } => {
            mtg_ir::replacement::ReplacementKind::PayLifeExileTop {
                player: lower_player_filter(player)?,
            }
        }
        ReplacementKindAst::CantHappen { player, event } => {
            mtg_ir::replacement::ReplacementKind::CantHappen {
                player: lower_player_filter(player)?,
                event: *event,
            }
        }
        ReplacementKindAst::Counters {
            player,
            modification,
        } => mtg_ir::replacement::ReplacementKind::Counters {
            player: lower_player_filter(player)?,
            modification: *modification,
        },
        ReplacementKindAst::LifeGain {
            player,
            modification,
        } => {
            let p = lower_player_filter(player)?;
            let modif = match modification {
                LifeGainModificationAst::Add(v) => {
                    mtg_ir::replacement::LifeGainModification::Add(lower_value(v, ctx)?)
                }
                LifeGainModificationAst::DrawThatMany => {
                    mtg_ir::replacement::LifeGainModification::DrawThatMany
                }
                LifeGainModificationAst::Double => {
                    mtg_ir::replacement::LifeGainModification::Double
                }
            };
            mtg_ir::replacement::ReplacementKind::LifeGain {
                player: p,
                modification: modif,
            }
        }
        ReplacementKindAst::RadiationGain => mtg_ir::replacement::ReplacementKind::RadiationGain,
        ReplacementKindAst::CoinFlip {
            player,
            result,
            win,
        } => {
            let p = lower_player_filter(player)?;
            mtg_ir::replacement::ReplacementKind::CoinFlip {
                player: p,
                result: *result,
                win: *win,
            }
        }
        ReplacementKindAst::DieRoll {
            player,
            modifier,
            optional,
            cost,
        } => {
            let p = lower_player_filter(player)?;
            let mut c_ir = Vec::new();
            for c in cost {
                c_ir.push(lower_cost(c, ctx)?);
            }
            mtg_ir::replacement::ReplacementKind::DieRoll {
                player: p,
                modifier: *modifier,
                optional: *optional,
                cost: c_ir,
            }
        }
    };
    let condition = r
        .condition
        .as_ref()
        .map(|c| lower_condition(c, ctx))
        .transpose()?;
    Ok(mtg_ir::replacement::ReplacementEffect {
        is_self: r.is_self,
        condition,
        kind,
    })
}

fn lower_player_filter(subj: &SubjectAst) -> Result<mtg_ir::trigger::PlayerFilter, ParseError> {
    match subj {
        SubjectAst::You => Ok(mtg_ir::trigger::PlayerFilter::You),
        SubjectAst::TargetOpponent | SubjectAst::EachOpponent => {
            Ok(mtg_ir::trigger::PlayerFilter::Opponent)
        }
        SubjectAst::EachPlayer | SubjectAst::TargetPlayer(_) => {
            Ok(mtg_ir::trigger::PlayerFilter::Any)
        }
        SubjectAst::ItsController => Ok(mtg_ir::trigger::PlayerFilter::ControllerOf(
            mtg_ir::obj_ref::ObjRef::Triggering,
        )),
        _ => Ok(mtg_ir::trigger::PlayerFilter::You),
    }
}

fn single_symbol(cost: &mtg_ir::mana::ManaCost) -> Option<ManaColor> {
    if cost.generic != 0 || cost.x != 0 || !cost.hybrid.is_empty() {
        return None;
    }
    let mut found = Vec::new();
    for (qty, color) in [
        (cost.white, ManaColor::White),
        (cost.blue, ManaColor::Blue),
        (cost.black, ManaColor::Black),
        (cost.red, ManaColor::Red),
        (cost.green, ManaColor::Green),
        (cost.colorless, ManaColor::Colorless),
    ] {
        if qty > 0 {
            found.push((qty, color));
        }
    }
    match found.as_slice() {
        [(1, color)] => Some(*color),
        _ => None,
    }
}

fn lower_mana(
    production: &ManaProductionAst,
    sentence: &SentenceAst,
    ctx: &LoweringContext,
) -> Result<ManaProduction, ParseError> {
    match production {
        ManaProductionAst::Fixed(cost) => {
            if cost.x != 0 {
                return Err(unsupported("Mana that is not a concrete color symbol"));
            }
            if let [(a, b)] = cost.hybrid.as_slice()
                && *cost
                    == (mtg_ir::mana::ManaCost {
                        hybrid: vec![(*a, *b)],
                        ..Default::default()
                    })
            {
                return Ok(ManaProduction::any_combination(
                    Value::Fixed(Qty::ONE),
                    vec![*a, *b],
                ));
            }
            if !cost.hybrid.is_empty() {
                return Err(unsupported("Mana that is not a concrete color symbol"));
            }
            let cost = &mtg_ir::mana::ManaCost {
                generic: 0,
                colorless: cost.colorless + cost.generic + cost.snow,
                snow: 0,
                ..cost.clone()
            };
            match &sentence.for_each {
                None => Ok(ManaProduction::Fixed(cost.clone())),
                Some(for_each) => {
                    let color = single_symbol(cost)
                        .ok_or_else(|| unsupported("\"for each\" with several mana symbols"))?;
                    let amount = apply_for_each(Value::Fixed(Qty::ONE), for_each, ctx)?;
                    Ok(ManaProduction::same_color(amount, vec![color]))
                }
            }
        }
        ManaProductionAst::ChosenColor { amount } => Ok(ManaProduction::ChosenColor {
            amount: amount_with_for_each(amount, sentence, ctx)?,
        }),
        ManaProductionAst::Circled => Ok(ManaProduction::Circled),
        ManaProductionAst::CouldProduce { filter, any_type } => Ok(ManaProduction::CouldProduce {
            filter: lower_filter(filter)?,
            any_type: *any_type,
        }),
        ManaProductionAst::Flexible {
            amount,
            options,
            mode,
        } => {
            let amount = amount_with_for_each(amount, sentence, ctx)?;
            Ok(ManaProduction::flexible(amount, options.clone(), *mode))
        }
        ManaProductionAst::CommanderColorIdentity { amount, mode } => {
            let amount = amount_with_for_each(amount, sentence, ctx)?;
            Ok(ManaProduction::CommanderColorIdentity {
                amount,
                mode: *mode,
            })
        }
    }
}

fn lower_graveyard_card_target(
    target: &NounPhraseAst,
    ctx: &mut LoweringContext,
) -> Result<Affected, ParseError> {
    if !is_targeted(target) || !matches!(target.head, HeadNounAst::Card) {
        return Err(unsupported(
            "Reading something that is not a targeted card in a graveyard",
        ));
    }
    let count = match target.determiner {
        Some(DeterminerAst::NTarget(n)) => n as u32,
        Some(DeterminerAst::Target) => 1,
        _ => return Err(unsupported("\"up to N target\"")),
    };
    let filter = lower_card_target_filter(target)?;
    ctx.target_count += 1;
    Ok(Affected::Target(TargetSpec::new(
        TargetFilter::CardInYourGraveyard(filter),
        count,
    )))
}

pub fn lower_affected(
    np: &NounPhraseAst,
    ctx: &mut LoweringContext,
) -> Result<Affected, ParseError> {
    if is_targeted(np) {
        Ok(Affected::Target(lower_target_spec(np, ctx)?))
    } else if is_reference(np) {
        Ok(Affected::Ref(ctx.resolve_ref(&np.head)?))
    } else if np.head == HeadNounAst::SelfToken
        && np.adjectives.is_empty()
        && np.qualifiers.is_empty()
    {
        Ok(Affected::Ref(ObjRef::Source))
    } else if np.head == HeadNounAst::GranterToken
        && np.adjectives.is_empty()
        && np.qualifiers.is_empty()
    {
        Ok(Affected::Ref(ObjRef::Granter))
    } else {
        Ok(Affected::Filtered(lower_filter(np)?))
    }
}

pub fn is_reference(np: &NounPhraseAst) -> bool {
    matches!(
        np.head,
        HeadNounAst::It
            | HeadNounAst::Its
            | HeadNounAst::ThatCreature
            | HeadNounAst::ThatPermanent
            | HeadNounAst::ThatSpell
            | HeadNounAst::ThoseCreatures
    ) && np.adjectives.is_empty()
        && np.qualifiers.is_empty()
}

pub fn is_targeted(np: &NounPhraseAst) -> bool {
    matches!(
        np.determiner,
        Some(DeterminerAst::Target)
            | Some(DeterminerAst::AnotherTarget)
            | Some(DeterminerAst::UpToTarget(_))
            | Some(DeterminerAst::NTarget(_))
    ) || matches!(np.head, HeadNounAst::AnyTarget)
}

pub fn lower_target_spec(
    np: &NounPhraseAst,
    ctx: &mut LoweringContext,
) -> Result<TargetSpec, ParseError> {
    let count = match np.determiner {
        Some(DeterminerAst::NTarget(n)) => n as u32,
        Some(DeterminerAst::UpToTarget(n)) => n as u32,
        _ => 1,
    };

    let plain = np.adjectives.is_empty() && np.qualifiers.is_empty();
    let filter = target_filter_of(np, plain)?;

    ctx.target_count += 1;
    let chooser = if np.qualifiers.contains(&QualifierAst::OfAnOpponentsChoice) {
        mtg_ir::target::TargetChooser::Opponent
    } else {
        mtg_ir::target::TargetChooser::Controller
    };
    let spec = if matches!(np.determiner, Some(DeterminerAst::UpToTarget(_))) {
        TargetSpec::up_to(filter, count)
    } else {
        TargetSpec::new(filter, count)
    };
    Ok(spec.chosen_by(chooser))
}

fn target_filter_of(np: &NounPhraseAst, plain: bool) -> Result<TargetFilter, ParseError> {
    let spell_target = FilterPolicy {
        domain: HeadDomain::SpellOrAbility,
        allow_target: true,
    };
    let permanent_target = FilterPolicy {
        domain: HeadDomain::Permanent,
        allow_target: true,
    };
    let filter = match np.head {
        HeadNounAst::AnyTarget => TargetFilter::AnyTarget,
        HeadNounAst::Player if plain => TargetFilter::Player,
        HeadNounAst::Opponent if plain => TargetFilter::Opponent,
        HeadNounAst::Spell => TargetFilter::Spell(lower_filter_with(np, spell_target)?),
        HeadNounAst::Ability => TargetFilter::Ability(lower_filter_with(np, spell_target)?),
        HeadNounAst::Permanent
        | HeadNounAst::Creature
        | HeadNounAst::Artifact
        | HeadNounAst::Enchantment
        | HeadNounAst::Land
        | HeadNounAst::Planeswalker
        | HeadNounAst::Battle
        | HeadNounAst::Commander
        | HeadNounAst::Subtype(_)
        | HeadNounAst::CompoundOr(_) => {
            TargetFilter::Permanent(lower_filter_with(np, permanent_target)?)
        }
        _ => return Err(unsupported("This kind of target")),
    };
    Ok(filter)
}

fn head_filter(head: &HeadNounAst, domain: HeadDomain) -> Result<Option<Filter>, ParseError> {
    Ok(match head {
        HeadNounAst::Permanent => None,
        HeadNounAst::Card if matches!(domain, HeadDomain::CardOrPermanent) => None,
        HeadNounAst::Spell | HeadNounAst::Ability | HeadNounAst::Card
            if matches!(domain, HeadDomain::SpellOrAbility) =>
        {
            None
        }
        HeadNounAst::Spell | HeadNounAst::Ability | HeadNounAst::Card => {
            return Err(unsupported(
                "A spell, ability or card where a permanent is meant",
            ));
        }
        HeadNounAst::SelfToken => Some(Filter::SelfRef),
        HeadNounAst::Creature | HeadNounAst::ThatCreature | HeadNounAst::ThoseCreatures => {
            Some(Filter::HasType(CardType::Creature))
        }
        HeadNounAst::Artifact => Some(Filter::HasType(CardType::Artifact)),
        HeadNounAst::Enchantment => Some(Filter::HasType(CardType::Enchantment)),
        HeadNounAst::Land => Some(Filter::HasType(CardType::Land)),
        HeadNounAst::Planeswalker => Some(Filter::HasType(CardType::Planeswalker)),
        HeadNounAst::Battle => Some(Filter::HasType(CardType::Battle)),
        HeadNounAst::Commander => Some(Filter::Commander),
        HeadNounAst::Subtype(st) => Some(Filter::HasSubtype(st.clone())),
        HeadNounAst::ThatPermanent
        | HeadNounAst::ThatSpell
        | HeadNounAst::It
        | HeadNounAst::Its => None,
        HeadNounAst::CompoundOr(heads) => {
            let mut parts = Vec::new();
            for h in heads {
                match head_filter(h, domain)? {
                    Some(f) => parts.push(f),
                    None => return Ok(None),
                }
            }
            Some(Filter::Or(parts))
        }
        _ => {
            return Err(ParseError::Unparsed(format!(
                "noun as an object filter: \"{}\"",
                head_noun_to_string(head)
            )));
        }
    })
}

pub fn head_noun_to_string(head: &HeadNounAst) -> String {
    match head {
        HeadNounAst::Permanent => "permanent".to_string(),
        HeadNounAst::Creature => "creature".to_string(),
        HeadNounAst::Artifact => "artifact".to_string(),
        HeadNounAst::Enchantment => "enchantment".to_string(),
        HeadNounAst::Land => "land".to_string(),
        HeadNounAst::Planeswalker => "planeswalker".to_string(),
        HeadNounAst::Battle => "battle".to_string(),
        HeadNounAst::Spell => "spell".to_string(),
        HeadNounAst::Ability => "ability".to_string(),
        HeadNounAst::Card => "card".to_string(),
        HeadNounAst::Player => "player".to_string(),
        HeadNounAst::Opponent => "opponent".to_string(),
        HeadNounAst::You => "you".to_string(),
        HeadNounAst::ThatPlayer => "that player".to_string(),
        HeadNounAst::DefendingPlayer => "defending player".to_string(),
        HeadNounAst::ItsController => "its controller".to_string(),
        HeadNounAst::AnyTarget => "any target".to_string(),
        HeadNounAst::It => "it".to_string(),
        HeadNounAst::Its => "its".to_string(),
        HeadNounAst::ThatCreature => "that creature".to_string(),
        HeadNounAst::ThatPermanent => "that permanent".to_string(),
        HeadNounAst::ThatSpell => "that spell".to_string(),
        HeadNounAst::ThoseCreatures => "those creatures".to_string(),
        HeadNounAst::SelfToken => "~".to_string(),
        HeadNounAst::Commander => "commander".to_string(),
        HeadNounAst::GranterToken => crate::normalize::GRANTER_PLACEHOLDER.to_string(),
        HeadNounAst::Subtype(st) => st.clone(),
        HeadNounAst::CompoundOr(parts) => parts
            .iter()
            .map(head_noun_to_string)
            .collect::<Vec<_>>()
            .join(" or "),
    }
}

pub fn adjective_to_string(adj: &AdjectiveAst) -> String {
    match adj {
        AdjectiveAst::Color(c) => format!("{c:?}").to_lowercase(),
        AdjectiveAst::Colorless => "colorless".to_string(),
        AdjectiveAst::Multicolored => "multicolored".to_string(),
        AdjectiveAst::Non(inner) => format!("non{}", adjective_to_string(inner)),
        AdjectiveAst::Tapped => "tapped".to_string(),
        AdjectiveAst::Stickered => "stickered".to_string(),
        AdjectiveAst::Untapped => "untapped".to_string(),
        AdjectiveAst::Token => "token".to_string(),
        AdjectiveAst::Nontoken => "nontoken".to_string(),
        AdjectiveAst::Attacking => "attacking".to_string(),
        AdjectiveAst::Blocking => "blocking".to_string(),
        AdjectiveAst::Enchanted => "enchanted".to_string(),
        AdjectiveAst::Equipped => "equipped".to_string(),
        AdjectiveAst::Activated => "activated".to_string(),
        AdjectiveAst::Triggered => "triggered".to_string(),
        AdjectiveAst::Modified => "modified".to_string(),
        AdjectiveAst::Historic => "historic".to_string(),
        AdjectiveAst::FaceDown => "face-down".to_string(),
        AdjectiveAst::Worthy => "worthy".to_string(),
        AdjectiveAst::Commander => "commander".to_string(),
        AdjectiveAst::CardType(ct) => format!("{ct:?}").to_lowercase(),
        AdjectiveAst::SuperType(st) => format!("{st:?}").to_lowercase(),
        AdjectiveAst::Subtype(st) => st.clone(),
        AdjectiveAst::Batch(b) => format!("{b:?}").to_lowercase(),
        AdjectiveAst::PowerToughness(p, t) => format!("{p}/{t}"),
        AdjectiveAst::Or(adjs) => adjs
            .iter()
            .map(adjective_to_string)
            .collect::<Vec<_>>()
            .join(" or "),
        AdjectiveAst::And(adjs) => adjs
            .iter()
            .map(adjective_to_string)
            .collect::<Vec<_>>()
            .join(" and "),
    }
}

pub fn qualifier_to_string(q: &QualifierAst) -> String {
    match q {
        QualifierAst::YouControl => "you control".to_string(),
        QualifierAst::YouOwn => "you own".to_string(),
        QualifierAst::AnOpponentControls => "an opponent controls".to_string(),
        QualifierAst::ThatPlayerControls => "that player controls".to_string(),
        QualifierAst::YouDontControl => "you don't control".to_string(),
        QualifierAst::OfAnOpponentsChoice => "of an opponent's choice".to_string(),
        QualifierAst::WithKeyword(kw) => format!("with {}", kw.name()),
        QualifierAst::WithoutKeyword(kw) => format!("without {}", kw.name()),
        QualifierAst::AttachedToIt => "attached to it".to_string(),
        QualifierAst::DealtDamageThisTurn => "that was dealt damage this turn".to_string(),
        QualifierAst::OfTheChosenColor => "of the chosen color".to_string(),
        QualifierAst::WithTheChosenName => "with the chosen name".to_string(),
        QualifierAst::OfTheChosenType => "of the chosen type".to_string(),
        QualifierAst::CreatedWithSource => "created with this".to_string(),
        QualifierAst::ActivatedThisTurn => "that was activated this turn".to_string(),
        QualifierAst::HasAdventure => "that has an Adventure".to_string(),
        QualifierAst::HasOmen => "that has an Omen".to_string(),
        QualifierAst::HasPrepareSpell => "that has a prepare spell".to_string(),
        QualifierAst::Targets { .. } => "that targets something".to_string(),
        QualifierAst::TargetCount(n) => format!("with {n} targets"),
        QualifierAst::SameName => "with the same name".to_string(),
        QualifierAst::DifferentName => "with a different name".to_string(),
        QualifierAst::PropertyCompare { prop, cmp, value } => {
            format!("{prop:?} {cmp:?} {value:?}")
        }
        QualifierAst::Action(_) => "\"this way\"".to_string(),
    }
}

pub fn np_to_string(np: &NounPhraseAst) -> String {
    let mut parts = Vec::new();
    if matches!(
        np.determiner,
        Some(DeterminerAst::Other | DeterminerAst::Another | DeterminerAst::AnotherTarget)
    ) {
        parts.push("other".to_string());
    }
    for adj in &np.adjectives {
        parts.push(adjective_to_string(adj));
    }
    parts.push(head_noun_to_string(&np.head));
    for q in &np.qualifiers {
        parts.push(qualifier_to_string(q));
    }
    parts.join(" ")
}

#[derive(Clone, Copy)]
enum HeadDomain {
    Permanent,
    SpellOrAbility,
    CardOrPermanent,
}

#[derive(Clone, Copy)]
struct FilterPolicy {
    domain: HeadDomain,
    allow_target: bool,
}

pub fn lower_filter(np: &NounPhraseAst) -> Result<Filter, ParseError> {
    lower_filter_with(
        np,
        FilterPolicy {
            domain: HeadDomain::Permanent,
            allow_target: false,
        },
    )
}

pub fn lower_spell_filter(np: &NounPhraseAst) -> Result<Filter, ParseError> {
    lower_filter_with(
        np,
        FilterPolicy {
            domain: HeadDomain::SpellOrAbility,
            allow_target: false,
        },
    )
}

fn lower_card_filter(np: &NounPhraseAst) -> Result<Filter, ParseError> {
    lower_filter_with(
        np,
        FilterPolicy {
            domain: HeadDomain::CardOrPermanent,
            allow_target: false,
        },
    )
}

fn lower_card_target_filter(np: &NounPhraseAst) -> Result<Filter, ParseError> {
    lower_filter_with(
        np,
        FilterPolicy {
            domain: HeadDomain::CardOrPermanent,
            allow_target: true,
        },
    )
}

fn lower_filter_with(np: &NounPhraseAst, policy: FilterPolicy) -> Result<Filter, ParseError> {
    if is_targeted(np) && !policy.allow_target {
        return Err(unsupported("A target where a filter is meant"));
    }
    let mut parts = Vec::new();

    if matches!(
        np.determiner,
        Some(DeterminerAst::Other | DeterminerAst::Another | DeterminerAst::AnotherTarget)
    ) {
        parts.push(Filter::Not(Box::new(Filter::SelfRef)));
    }

    if let Some(f) = head_filter(&np.head, policy.domain)? {
        parts.push(f);
    }
    for adj in &np.adjectives {
        parts.push(lower_adjective(adj)?);
    }

    for q in &np.qualifiers {
        match q {
            QualifierAst::YouControl => parts.push(Filter::Controller(TargetController::You)),
            QualifierAst::YouOwn => parts.push(Filter::Owner(TargetController::You)),
            QualifierAst::AnOpponentControls => {
                parts.push(Filter::Controller(TargetController::Opponent));
            }
            QualifierAst::ThatPlayerControls => {
                parts.push(Filter::ControlledBy(Box::new(PlayerRef::TriggeringPlayer)));
            }
            QualifierAst::YouDontControl => {
                parts.push(Filter::Not(Box::new(Filter::Controller(
                    TargetController::You,
                ))));
            }
            QualifierAst::OfAnOpponentsChoice => {
                if !policy.allow_target {
                    return Err(unsupported("\"of an opponent's choice\" outside a target"));
                }
            }
            QualifierAst::PropertyCompare { prop, cmp, value } => {
                let ValueAst::Fixed(n) = value else {
                    return Err(unsupported("A computed value in a comparison"));
                };
                parts.push(Filter::PropertyCompare {
                    prop: prop.clone(),
                    cmp: *cmp,
                    value: Box::new(Value::Fixed(Qty::from(*n))),
                });
            }
            QualifierAst::WithKeyword(_) | QualifierAst::WithoutKeyword(_) => {
                return Err(ParseError::Unparsed(format!(
                    "keyword filter: \"{}\"",
                    np_to_string(np)
                )));
            }
            QualifierAst::Action(_) => return Err(unsupported("\"this way\" as a filter")),
            QualifierAst::AttachedToIt => parts.push(Filter::AttachedToSelf),
            QualifierAst::DealtDamageThisTurn => parts.push(Filter::DealtDamageThisTurn),
            QualifierAst::OfTheChosenColor => parts.push(Filter::ChosenColor),
            QualifierAst::WithTheChosenName => parts.push(Filter::ChosenName),
            QualifierAst::OfTheChosenType => parts.push(Filter::ChosenType),
            QualifierAst::CreatedWithSource => parts.push(Filter::CreatedWithSource),
            QualifierAst::ActivatedThisTurn => parts.push(Filter::ActivatedThisTurn),
            QualifierAst::HasAdventure => parts.push(Filter::HasAdventure),
            QualifierAst::HasOmen => parts.push(Filter::HasOmen),
            QualifierAst::HasPrepareSpell => parts.push(Filter::HasPrepareSpell),
            QualifierAst::Targets { only, what } => {
                let inner = Box::new(lower_filter(what)?);
                parts.push(if *only {
                    Filter::TargetsOnly(inner)
                } else {
                    Filter::Targets(inner)
                });
            }
            QualifierAst::TargetCount(n) => parts.push(Filter::TargetCount(*n)),
            QualifierAst::SameName => parts.push(Filter::SameNameAsSelf),
            QualifierAst::DifferentName => parts.push(Filter::DifferentNameThanSelf),
        }
    }

    Ok(match parts.len() {
        0 => Filter::And(vec![]),
        1 => parts.remove(0),
        _ => Filter::And(parts),
    })
}

const ALL_COLORS: [mtg_ir::mana::Color; 5] = [
    mtg_ir::mana::Color::White,
    mtg_ir::mana::Color::Blue,
    mtg_ir::mana::Color::Black,
    mtg_ir::mana::Color::Red,
    mtg_ir::mana::Color::Green,
];

fn lower_adjective(adj: &AdjectiveAst) -> Result<Filter, ParseError> {
    Ok(match adj {
        AdjectiveAst::Color(c) => Filter::Color(*c),
        AdjectiveAst::Tapped => Filter::Tapped,
        AdjectiveAst::Stickered => Filter::Stickered,
        AdjectiveAst::Untapped => Filter::Not(Box::new(Filter::Tapped)),
        AdjectiveAst::Enchanted | AdjectiveAst::Equipped => Filter::AttachedToSelf,
        AdjectiveAst::Activated => Filter::ActivatedAbility,
        AdjectiveAst::Triggered => Filter::TriggeredAbility,
        AdjectiveAst::Modified => Filter::Modified,
        AdjectiveAst::Historic => Filter::Historic,
        AdjectiveAst::FaceDown => Filter::FaceDown,
        AdjectiveAst::Worthy => Filter::Worthy,
        AdjectiveAst::CardType(ct) => Filter::HasType(*ct),
        AdjectiveAst::SuperType(st) => Filter::HasSupertype(*st),
        AdjectiveAst::Subtype(s) => Filter::HasSubtype(s.clone()),
        AdjectiveAst::Batch(b) => Filter::SubtypeBatch(*b),
        AdjectiveAst::Non(inner) => Filter::Not(Box::new(lower_adjective(inner)?)),
        AdjectiveAst::Or(adjs) => {
            Filter::Or(adjs.iter().map(lower_adjective).collect::<Result<_, _>>()?)
        }
        AdjectiveAst::And(adjs) => {
            Filter::And(adjs.iter().map(lower_adjective).collect::<Result<_, _>>()?)
        }
        AdjectiveAst::PowerToughness(p, t) => Filter::And(vec![
            Filter::PropertyCompare {
                prop: mtg_ir::obj_ref::ObjProperty::Power,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                value: Box::new(Value::Fixed(Qty::from(*p))),
            },
            Filter::PropertyCompare {
                prop: mtg_ir::obj_ref::ObjProperty::Toughness,
                cmp: mtg_ir::obj_ref::Cmp::Equal,
                value: Box::new(Value::Fixed(Qty::from(*t))),
            },
        ]),
        AdjectiveAst::Colorless => Filter::Not(Box::new(Filter::Or(
            ALL_COLORS.iter().map(|c| Filter::Color(*c)).collect(),
        ))),
        AdjectiveAst::Multicolored => Filter::Or(
            (0..ALL_COLORS.len())
                .flat_map(|i| (i + 1..ALL_COLORS.len()).map(move |j| (i, j)))
                .map(|(i, j)| {
                    Filter::And(vec![
                        Filter::Color(ALL_COLORS[i]),
                        Filter::Color(ALL_COLORS[j]),
                    ])
                })
                .collect(),
        ),
        AdjectiveAst::Token => Filter::Token,
        AdjectiveAst::Commander => Filter::Commander,
        AdjectiveAst::Nontoken => Filter::Not(Box::new(Filter::Token)),
        AdjectiveAst::Attacking => Filter::Attacking,
        AdjectiveAst::Blocking => return Err(unsupported("Combat status")),
    })
}

pub fn lower_value(val: &ValueAst, ctx: &LoweringContext) -> Result<Value, ParseError> {
    Ok(match val {
        ValueAst::Fixed(n) => Value::Fixed(Qty::from(*n)),
        ValueAst::EventAmount => Value::EventAmount,
        ValueAst::Variable(_) => match (&ctx.x_binding, ctx.x_is_chosen) {
            (Some(bound), _) => bound.clone(),
            (None, true) => Value::X,
            (None, false) if ctx.scope.in_granted_ability => Value::Fixed(Qty::ZERO),
            (None, false) => return Err(unsupported("X without a \"where X is\"")),
        },
        ValueAst::ChosenX => Value::X,
        ValueAst::ColorPairs(np) => Value::ColorPairs(lower_filter(np)?),
        ValueAst::SpellsCastThisTurn => Value::OtherSpellsCastThisTurn,
        ValueAst::CreaturesAttackedThisTurn => Value::CreaturesAttackedThisTurn,
        ValueAst::ChosenAmount => Value::ChosenAmount,
        ValueAst::LinkedExiled(prop) => match ctx.exile_step() {
            Some(step) => Value::Property {
                of: ObjRef::Result(step),
                prop: prop.clone(),
            },
            None => Value::LinkedExiled(prop.clone()),
        },
        ValueAst::PlayerStat(stat) => Value::PlayerStat {
            stat: stat.clone(),
            player: PlayerRef::You,
        },
        ValueAst::DieResult => Value::DieResult,
        ValueAst::StoredDieSum => Value::StoredDieSum,
        ValueAst::CommanderProperty(prop) => Value::CommanderProperty {
            player: PlayerRef::You,
            prop: prop.clone(),
        },
        ValueAst::CommanderColorIdentityCount => Value::CommanderColorIdentityCount(PlayerRef::You),
        ValueAst::ExcessDamage => Value::ExcessDamage,
        ValueAst::CardsInHand => Value::CardsInHand,
        ValueAst::StickerStat(s) => Value::StickerStat(*s),
        ValueAst::GreatestPower(np) => Value::GreatestPower(lower_filter(np)?),
        ValueAst::CardsDrawnThisTurn { opponents } => Value::CardsDrawnThisTurn(if *opponents {
            PlayerRef::Each(Filter::Controller(TargetController::Opponent))
        } else {
            PlayerRef::You
        }),
        ValueAst::Property { of, prop } => Value::Property {
            of: ctx.resolve_ref(&of.head)?,
            prop: prop.clone(),
        },
        ValueAst::Count(np) => lower_count(np, ctx)?,
        ValueAst::Sum(a, b) => Value::Sum(
            Box::new(lower_value(a, ctx)?),
            Box::new(lower_value(b, ctx)?),
        ),
        ValueAst::Product(a, b) => Value::Product(
            Box::new(lower_value(a, ctx)?),
            Box::new(lower_value(b, ctx)?),
        ),
        ValueAst::Difference(a, b) => Value::Difference(
            Box::new(lower_value(a, ctx)?),
            Box::new(lower_value(b, ctx)?),
        ),
    })
}

fn lower_count(np: &NounPhraseAst, ctx: &LoweringContext) -> Result<Value, ParseError> {
    if let Some(QualifierAst::Action(action)) = np
        .qualifiers
        .iter()
        .find(|q| matches!(q, QualifierAst::Action(_)))
    {
        if !np.adjectives.is_empty() || np.qualifiers.len() > 1 {
            return Err(unsupported("A filtered \"this way\" count"));
        }
        return Ok(Value::Count(ctx.resolve_this_way(action)?));
    }
    Ok(Value::CountMatching(lower_filter(np)?))
}

fn apply_for_each(
    base: Value,
    for_each: &ForEachAst,
    ctx: &LoweringContext,
) -> Result<Value, ParseError> {
    match for_each {
        ForEachAst::Trailing(np) => {
            let count = lower_count(np, ctx)?;
            if base == Value::Fixed(Qty::ONE) {
                Ok(count)
            } else {
                Ok(Value::Product(Box::new(base), Box::new(count)))
            }
        }
        ForEachAst::SpellsCastThisTurn => {
            if base == Value::Fixed(Qty::ONE) {
                Ok(Value::OtherSpellsCastThisTurn)
            } else {
                Ok(Value::Product(
                    Box::new(base),
                    Box::new(Value::OtherSpellsCastThisTurn),
                ))
            }
        }
        ForEachAst::CreaturesAttackedThisTurn => {
            if base == Value::Fixed(Qty::ONE) {
                Ok(Value::CreaturesAttackedThisTurn)
            } else {
                Ok(Value::Product(
                    Box::new(base),
                    Box::new(Value::CreaturesAttackedThisTurn),
                ))
            }
        }
        ForEachAst::Leading(_) => Err(unsupported("Leading \"for each\"")),
    }
}

fn lower_continuous_modification(
    m: &ContinuousModificationAst,
    ctx: &mut LoweringContext,
) -> Result<ContinuousModification, ParseError> {
    match m {
        ContinuousModificationAst::ModifyPt { power, toughness } => {
            Ok(ContinuousModification::ModifyPt {
                power: *power,
                toughness: *toughness,
            })
        }
        ContinuousModificationAst::ModifyPtPer {
            power,
            toughness,
            per,
        } => {
            let count = lower_value(per, ctx)?;
            let scaled = |n: i32| {
                if n == 1 {
                    count.clone()
                } else {
                    Value::Product(
                        Box::new(Value::Fixed(Qty::from(n))),
                        Box::new(count.clone()),
                    )
                }
            };
            Ok(ContinuousModification::ModifyPtValue {
                power: if *power == 0 {
                    Value::Fixed(Qty::ZERO)
                } else {
                    scaled(*power)
                },
                toughness: if *toughness == 0 {
                    Value::Fixed(Qty::ZERO)
                } else {
                    scaled(*toughness)
                },
            })
        }
        ContinuousModificationAst::CostReductionGeneric(v) => Ok(
            ContinuousModification::CostReductionGeneric(lower_value(v, ctx)?),
        ),
        ContinuousModificationAst::SpellsCastGainKeyword(k) => {
            Ok(ContinuousModification::SpellsCastGainKeyword(*k))
        }
        ContinuousModificationAst::FullTextOfTopGraveyardCreature => {
            Ok(ContinuousModification::FullTextOfTopGraveyardCreature)
        }
        ContinuousModificationAst::CopyChosenObject => Ok(ContinuousModification::CopyChosenObject),
        ContinuousModificationAst::AllCreatureNames => {
            Ok(ContinuousModification::AddAllCreatureNames)
        }
        ContinuousModificationAst::AllCreatureTypes => {
            Ok(ContinuousModification::AddAllCreatureTypes)
        }
        ContinuousModificationAst::CounterLimit { counter, max } => {
            Ok(ContinuousModification::CounterLimit {
                counter: *counter,
                max: *max,
            })
        }
        ContinuousModificationAst::CantBeBlockedByMoreThanOne => {
            Ok(ContinuousModification::CantBeBlockedByMoreThanOne)
        }
        ContinuousModificationAst::CantCastSpells(scope) => {
            Ok(ContinuousModification::CantCastSpells(*scope))
        }
        ContinuousModificationAst::CastAsThoughFlash => {
            Ok(ContinuousModification::CastAsThoughFlash)
        }
        ContinuousModificationAst::CantActivateAbilities {
            except_mana,
            any_zone,
        } => Ok(ContinuousModification::CantActivateAbilities {
            except_mana: *except_mana,
            any_zone: *any_zone,
        }),
        ContinuousModificationAst::TriggersAdditionalTime { cause } => {
            Ok(ContinuousModification::TriggersAdditionalTime {
                cause: match cause {
                    TriggerCauseAst::Any => mtg_ir::continuous::TriggerCause::Any,
                    TriggerCauseAst::Enters(np) => {
                        mtg_ir::continuous::TriggerCause::Enters(lower_filter(np)?)
                    }
                    TriggerCauseAst::Dies(np) => {
                        mtg_ir::continuous::TriggerCause::Dies(lower_filter(np)?)
                    }
                },
            })
        }
        ContinuousModificationAst::ActivationCostChange {
            generic,
            increase,
            floor_one,
            except_mana,
        } => Ok(ContinuousModification::ActivationCostChange {
            generic: *generic,
            increase: *increase,
            floor_one: *floor_one,
            except_mana: *except_mana,
        }),
        ContinuousModificationAst::LoyaltyCostChange { delta } => {
            Ok(ContinuousModification::LoyaltyCostChange { delta: *delta })
        }
        ContinuousModificationAst::CantEnterBattlefield => {
            Ok(ContinuousModification::CantEnterBattlefield)
        }
        ContinuousModificationAst::SpendManaAsAnyType => {
            Ok(ContinuousModification::SpendManaAsAnyType)
        }
        ContinuousModificationAst::CastFromFaceDownExile => {
            Ok(ContinuousModification::CastFromFaceDownExile)
        }
        ContinuousModificationAst::CastFromGraveyard { gains } => {
            let mut abilities = Vec::new();
            for ability in gains {
                abilities.push(mtg_ir::Ability::Triggered(lower_triggered_ability(
                    ability, ctx.scope, false,
                )?));
            }
            Ok(ContinuousModification::CastFromGraveyard { gains: abilities })
        }
        ContinuousModificationAst::DelayedWhenCastFromFaceDownExile(ability) => {
            Ok(ContinuousModification::DelayedWhenCastFromFaceDownExile(
                Box::new(lower_triggered_ability(ability, ctx.scope, false)?),
            ))
        }
        ContinuousModificationAst::CastOnlyDuring(t) => {
            Ok(ContinuousModification::CastOnlyDuring(*t))
        }
        ContinuousModificationAst::LinkedTrigger { ability } => {
            let sentence = SentenceAst {
                verbs: Vec::new(),
                for_each: None,
                where_x: None,
            };
            let verb = VerbAst::ReflexiveTrigger {
                ability: ability.clone(),
            };
            match lower_verb(&verb, &sentence, ctx)? {
                Effect::ReflexiveTrigger { ability } => {
                    Ok(ContinuousModification::LinkedTrigger { ability })
                }
                _ => Err(unsupported("a linked triggered ability")),
            }
        }
        ContinuousModificationAst::EntersWithCounters { counter, count } => {
            Ok(ContinuousModification::EntersWithCounters {
                counter: *counter,
                count: lower_value(count, ctx)?,
            })
        }
        ContinuousModificationAst::IfCopyHasType {
            card_type,
            modifications,
        } => {
            let mut lowered = Vec::new();
            for m in modifications {
                lowered.push(lower_continuous_modification(m, ctx)?);
            }
            Ok(ContinuousModification::IfCopyHasType {
                card_type: *card_type,
                modifications: lowered,
            })
        }
        ContinuousModificationAst::SetPt { power, toughness } => {
            Ok(ContinuousModification::SetPt {
                power: lower_value(power, ctx)?,
                toughness: lower_value(toughness, ctx)?,
            })
        }
        ContinuousModificationAst::SetPtCda { power, toughness } => {
            Ok(ContinuousModification::SetPtCda {
                power: lower_value(power, ctx)?,
                toughness: lower_value(toughness, ctx)?,
            })
        }
        ContinuousModificationAst::SwitchPt => Ok(ContinuousModification::SwitchPt),
        ContinuousModificationAst::AddKeyword(kw) => Ok(ContinuousModification::AddKeyword(*kw)),
        ContinuousModificationAst::RemoveKeyword(kw) => {
            Ok(ContinuousModification::RemoveKeyword(*kw))
        }
        ContinuousModificationAst::CantHaveKeyword(kw) => {
            Ok(ContinuousModification::CantHaveKeyword(*kw))
        }
        ContinuousModificationAst::CantHaveCounters(kind) => {
            Ok(ContinuousModification::CantHaveCounters(*kind))
        }
        ContinuousModificationAst::CastableFromGraveyard => {
            Ok(ContinuousModification::CastableFromGraveyard)
        }
        ContinuousModificationAst::CantBeCopied => Ok(ContinuousModification::CantBeCopied),
        ContinuousModificationAst::CantBeCountered => Ok(ContinuousModification::CantBeCountered),
        ContinuousModificationAst::CantGainLife(scope) => {
            Ok(ContinuousModification::CantGainLife(*scope))
        }
        ContinuousModificationAst::DoubleCountersYouPut(counter) => {
            Ok(ContinuousModification::DoubleCountersYouPut(*counter))
        }
        ContinuousModificationAst::RevealFirstDraw => Ok(ContinuousModification::RevealFirstDraw),
        ContinuousModificationAst::SpendManaAsAnyColor => {
            Ok(ContinuousModification::SpendManaAsAnyColor)
        }
        ContinuousModificationAst::CantDraw(scope) => Ok(ContinuousModification::CantDraw(*scope)),
        ContinuousModificationAst::CantDrawMoreThanOne(scope) => {
            Ok(ContinuousModification::CantDrawMoreThanOne(*scope))
        }
        ContinuousModificationAst::CantLoseLife(scope) => {
            Ok(ContinuousModification::CantLoseLife(*scope))
        }
        ContinuousModificationAst::PlayerKeyword(kw) => {
            Ok(ContinuousModification::PlayerKeyword(*kw))
        }
        ContinuousModificationAst::AddAbility(ab) => {
            let granted_scope = ctx.scope.granted();
            let mut sub_costs = Vec::new();
            let lowered_ab = lower_ability(ab, granted_scope, &mut sub_costs)?;
            Ok(ContinuousModification::AddAbility(Box::new(lowered_ab)))
        }
        ContinuousModificationAst::LoseAllAbilities => Ok(ContinuousModification::LoseAllAbilities),
        ContinuousModificationAst::HasStickerAbilities => {
            Ok(ContinuousModification::HasStickerAbilities)
        }
        ContinuousModificationAst::AddType(t) => Ok(ContinuousModification::AddType(*t)),
        ContinuousModificationAst::SetType(t) => Ok(ContinuousModification::SetType(*t)),
        ContinuousModificationAst::AddSubtype(s) => {
            Ok(ContinuousModification::AddSubtype(s.clone()))
        }
        ContinuousModificationAst::SetSubtype(s) => {
            Ok(ContinuousModification::SetSubtype(s.clone()))
        }
        ContinuousModificationAst::AddColor(c) => Ok(ContinuousModification::AddColor(*c)),
        ContinuousModificationAst::SetColors(colors) => {
            Ok(ContinuousModification::SetColors(colors.clone()))
        }
        ContinuousModificationAst::ChooseColorBeforeGame => {
            Ok(ContinuousModification::ChooseColorBeforeGame)
        }
        ContinuousModificationAst::ChangeController(p) => {
            Ok(ContinuousModification::ChangeController(*p))
        }
        ContinuousModificationAst::CantAttack => Ok(ContinuousModification::CantAttack),
        ContinuousModificationAst::CantAttackAlone => Ok(ContinuousModification::CantAttackAlone),
        ContinuousModificationAst::CantAttackPlayer(subj) => Ok(
            ContinuousModification::CantAttackPlayer(ctx.resolve_player(subj)?),
        ),
        ContinuousModificationAst::CantBlock => Ok(ContinuousModification::CantBlock),
        ContinuousModificationAst::CantBeBlocked => Ok(ContinuousModification::CantBeBlocked),
        ContinuousModificationAst::DoesntUntap => Ok(ContinuousModification::DoesntUntap),
        ContinuousModificationAst::BlockTax { generic } => {
            Ok(ContinuousModification::BlockTax { generic: *generic })
        }
        ContinuousModificationAst::BlocksEachCombatIfAble => {
            Ok(ContinuousModification::BlocksEachCombatIfAble)
        }
        ContinuousModificationAst::AttackTax { generic, walkers } => {
            Ok(ContinuousModification::AttackTax {
                generic: *generic,
                walkers: *walkers,
            })
        }
        ContinuousModificationAst::AdditionalLandPlays(n) => {
            Ok(ContinuousModification::AdditionalLandPlays(*n))
        }
        ContinuousModificationAst::RevealTopOfLibrary => {
            Ok(ContinuousModification::RevealTopOfLibrary)
        }
        ContinuousModificationAst::MayCastFromLibraryTop => {
            Ok(ContinuousModification::MayCastFromLibraryTop)
        }
        ContinuousModificationAst::AttacksEachCombatIfAble => {
            Ok(ContinuousModification::AttacksEachCombatIfAble)
        }
        ContinuousModificationAst::CostReduction(mc) => {
            Ok(ContinuousModification::CostReduction(mc.clone()))
        }
        ContinuousModificationAst::CostIncrease(mc) => {
            Ok(ContinuousModification::CostIncrease(mc.clone()))
        }
    }
}

/// Names the player that "that player controls" means where no trigger names one. In a spell or
/// an activated ability it is the controller of its one target. In a static ability it is the
/// opponent the permanent chose as it entered (rule 607.2d).
pub fn name_that_player(abilities: &mut [Ability]) -> Result<(), ParseError> {
    let chose_opponent = abilities.iter().any(chooses_opponent_as_it_enters);
    let mut unnamed = false;
    for ability in abilities.iter_mut() {
        match ability {
            Ability::Spell(effects) | Ability::Activated { effects, .. } => {
                let named = has_one_object_target(effects)
                    .then_some(PlayerRef::Controller(ObjRef::Target(0)));
                for effect in effects.iter_mut() {
                    rewrite_controlled_by(effect, |player| {
                        rename_that_player(player, named.as_ref(), &mut unnamed)
                    });
                }
            }
            Ability::Static(ability) => {
                let named = chose_opponent.then_some(PlayerRef::Chosen);
                rewrite_controlled_by_in_static(ability, |player| {
                    rename_that_player(player, named.as_ref(), &mut unnamed)
                });
            }
            _ => {}
        }
    }
    if unnamed {
        return Err(unsupported("\"That player\" with no player for it to mean"));
    }
    Ok(())
}

fn rename_that_player(
    player: &PlayerRef,
    named: Option<&PlayerRef>,
    unnamed: &mut bool,
) -> Option<Filter> {
    if *player != PlayerRef::TriggeringPlayer {
        return None;
    }
    *unnamed |= named.is_none();
    named.map(|named| Filter::ControlledBy(Box::new(named.clone())))
}

fn has_one_object_target(effects: &[Effect]) -> bool {
    let specs: Vec<&TargetSpec> = effects.iter().filter_map(Effect::target_spec).collect();
    matches!(
        specs[..],
        [TargetSpec {
            filter: TargetFilter::Permanent(_),
            count: 1,
            ..
        }]
    )
}

fn chooses_opponent_as_it_enters(ability: &Ability) -> bool {
    matches!(
        ability,
        Ability::Static(StaticAbility {
            replacement: Some(ReplacementEffect {
                kind: ReplacementKind::AsEntersChoose {
                    choice: AsEntersChoice::Opponent,
                },
                ..
            }),
            ..
        })
    )
}
