use crate::catalog::CardCatalog;
use crate::continuous::{
    ComputedCharacteristics, ContinuousEffectRecord, EffectFilter, EffectId, LayerTraceStep,
};
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration, Layer};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, Value};
use mtg_ir::trigger::Condition;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

const ALL_LAYERS: [Layer; 11] = [
    Layer::Copy,
    Layer::Control,
    Layer::Text,
    Layer::Type,
    Layer::Color,
    Layer::Ability,
    Layer::Pt7aCda,
    Layer::Pt7bSet,
    Layer::Pt7cModify,
    Layer::Pt7dSwitch,
    Layer::Rules,
];

pub(crate) const ZONE_STATIC_EFFECT: EffectId = EffectId(u64::MAX - 2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordOrigin {
    Registered,
    StaticAbility,
    GraveyardText,
    KeywordCounter,
    Sticker,
}

impl RecordOrigin {
    fn is_mark(self) -> bool {
        matches!(self, Self::KeywordCounter | Self::Sticker)
    }
}

#[derive(Clone, Debug)]
struct LayerRecord {
    rec: ContinuousEffectRecord,
    origin: RecordOrigin,
    ability_copies: i32,
    ability_index: Option<usize>,
}

impl LayerRecord {
    fn unregistered(
        origin: RecordOrigin,
        timestamp: u64,
        source: GroupId,
        controller: usize,
        modification: ContinuousModification,
        filter: Filter,
        condition: Option<Condition>,
    ) -> Self {
        Self {
            rec: ContinuousEffectRecord {
                id: EffectId(0),
                timestamp,
                source,
                controller,
                duration: EffectDuration::WhileSourceOnBattlefield,
                modification,
                filter: EffectFilter::Matching(filter),
                condition,
            },
            origin,
            ability_copies: 1,
            ability_index: None,
        }
    }

    fn with_ability_index(mut self, index: Option<usize>) -> Self {
        self.ability_index = index;
        self
    }

    fn with_ability_copies(mut self, copies: i32) -> Self {
        self.ability_copies = copies.max(1);
        self
    }

    fn layer(&self) -> Layer {
        self.rec.modification.layer()
    }
}

pub type PlayerStatLookup<'a> = Box<dyn Fn(&mtg_ir::PlayerStat, usize) -> Option<i64> + 'a>;

pub type KeywordsAmongLookup<'a> =
    Box<dyn Fn(&ContinuousModification, usize, GroupId) -> Vec<ContinuousModification> + 'a>;

pub struct PlayerFacts<'a> {
    pub life: Vec<i64>,
    /// The number of cards in the hand of each seat.
    pub hands: Vec<i64>,
    pub stats: PlayerStatLookup<'a>,
    pub attacked_this_turn: &'a [usize],
    pub active_player: usize,
    pub keywords_among: KeywordsAmongLookup<'a>,
    pub reads: FactReads,
}

/// What the layers read from outside the battlefield, so that a cached result is dropped when
/// one of those facts changes and not when nothing reads it.
#[derive(Default)]
pub struct FactReads {
    pub hands: Cell<bool>,
    pub zones: Cell<bool>,
    properties: Cell<u32>,
}

fn player_stat_value(
    stat: &mtg_ir::PlayerStat,
    player: &mtg_ir::obj_ref::PlayerRef,
    controller: usize,
    players: &PlayerFacts,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> i64 {
    use mtg_ir::obj_ref::PlayerRef;
    let seat_count = players.life.len();
    let seats: Vec<usize> = match player {
        PlayerRef::You => vec![controller],
        PlayerRef::Each(Filter::Controller(mtg_ir::filter::TargetController::Opponent)) => {
            (0..seat_count).filter(|s| *s != controller).collect()
        }
        PlayerRef::Each(_) => (0..seat_count).collect(),
        _ => Vec::new(),
    };
    seats
        .into_iter()
        .map(|seat| match stat {
            mtg_ir::PlayerStat::Devotion(colors) => crate::player_stats::devotion_among(
                battlefield
                    .iter()
                    .filter_map(|g| current_chars.get(&g.id).map(|c| (&g.qty, c))),
                seat,
                colors,
            )
            .to_i64()
            .unwrap_or(0),
            other => (players.stats)(other, seat).unwrap_or(0),
        })
        .max()
        .unwrap_or(0)
}

struct LayerInputs<'a> {
    battlefield: &'a [Group],
    continuous_effects: &'a [ContinuousEffectRecord],
    graveyard_tops: &'a [Option<ComputedCharacteristics>],
    players: &'a PlayerFacts<'a>,
    /// The characteristics an earlier round of the layers left. A condition that reads a
    /// property of an object reads it here: a condition is not an effect, it looks at the game as
    /// it is (rule 611.3a), so it sees what every layer did.
    settled: Option<&'a HashMap<GroupId, ComputedCharacteristics>>,
    /// What each condition that read a property of an object found, in the order they were checked.
    property_outcomes: RefCell<Vec<bool>>,
}

impl LayerInputs<'_> {
    fn condition_holds(
        &self,
        cond: &Condition,
        controller: usize,
        source: GroupId,
        current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    ) -> bool {
        let reads_before = self.players.reads.properties.get();
        let holds = eval_condition_settled(
            cond,
            controller,
            source,
            self.players,
            self.battlefield,
            current_chars,
            self.settled,
        );
        if self.players.reads.properties.get() != reads_before {
            self.property_outcomes.borrow_mut().push(holds);
        }
        holds
    }

    fn registered_records(
        &self,
        layer: Layer,
        current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    ) -> Vec<LayerRecord> {
        self.continuous_effects
            .iter()
            .filter(|rec| rec.modification.layer() == layer)
            .filter(|rec| {
                rec.condition.as_ref().is_none_or(|cond| {
                    self.condition_holds(cond, rec.controller, rec.source, current_chars)
                })
            })
            .map(|rec| LayerRecord {
                rec: rec.clone(),
                origin: RecordOrigin::Registered,
                ability_copies: 1,
                ability_index: None,
            })
            .collect()
    }

    fn static_ability_records(
        &self,
        layer: Layer,
        current_chars: &HashMap<GroupId, ComputedCharacteristics>,
        records: &mut Vec<LayerRecord>,
        deferred: &mut Vec<LayerRecord>,
    ) {
        for src in self.battlefield {
            let Some(src_chars) = current_chars.get(&src.id) else {
                continue;
            };
            let src_ctrl = src_chars.controller;
            for (ab_idx, entry) in src_chars.abilities.iter().enumerate() {
                let Some(sa) = crate::keywords::continuous_ability(&entry.ability) else {
                    continue;
                };
                if let Some(ref cond) = sa.condition
                    && !self.condition_holds(cond, src_ctrl, src.id, current_chars)
                {
                    continue;
                }
                let idx_opt = entry.granter.is_none().then_some(ab_idx);
                let ability_stamp = src.timestamps.object.0.max(entry.stamp);
                if layer == Layer::Text
                    && sa.modifications.iter().any(|m| {
                        matches!(m, ContinuousModification::FullTextOfTopGraveyardCreature)
                    })
                    && let Some(Some(top)) = self.graveyard_tops.get(src_ctrl)
                    && top.card_types.contains(&CardType::Creature)
                {
                    let text = |modification| {
                        LayerRecord::unregistered(
                            RecordOrigin::GraveyardText,
                            ability_stamp,
                            src.id,
                            src_ctrl,
                            modification,
                            sa.filter.clone(),
                            None,
                        )
                        .with_ability_index(idx_opt)
                    };
                    push_graveyard_text(top, text, records, deferred);
                }
                for m in &sa.modifications {
                    if matches!(m, ContinuousModification::FullTextOfTopGraveyardCreature) {
                        continue;
                    }
                    if m.layer() != layer {
                        continue;
                    }
                    if matches!(m, ContinuousModification::KeywordsAmong { .. }) {
                        self.players.reads.zones.set(true);
                        let found = (self.players.keywords_among)(m, src_ctrl, src.id);
                        records.extend(found.into_iter().map(|modification| {
                            LayerRecord::unregistered(
                                RecordOrigin::StaticAbility,
                                ability_stamp,
                                src.id,
                                src_ctrl,
                                modification,
                                sa.filter.clone(),
                                sa.condition.clone(),
                            )
                            .with_ability_index(idx_opt)
                        }));
                        continue;
                    }
                    let modification = match m {
                        ContinuousModification::ChangeController(_) => {
                            ContinuousModification::ChangeController(src_ctrl)
                        }
                        ContinuousModification::CopyChosenObject => {
                            let Some(ref copy) = src.state.chosen_copy else {
                                continue;
                            };
                            copy.modification()
                        }
                        other => other.clone(),
                    };
                    records.push(
                        LayerRecord::unregistered(
                            RecordOrigin::StaticAbility,
                            ability_stamp,
                            src.id,
                            src_ctrl,
                            modification,
                            sa.filter.clone(),
                            sa.condition.clone(),
                        )
                        .with_ability_copies(entry.copies)
                        .with_ability_index(idx_opt),
                    );
                }
            }
        }
    }
}

fn push_graveyard_text(
    top: &ComputedCharacteristics,
    text: impl Fn(ContinuousModification) -> LayerRecord,
    records: &mut Vec<LayerRecord>,
    deferred: &mut Vec<LayerRecord>,
) {
    records.push(text(ContinuousModification::SetName(top.name.clone())));
    records.push(text(ContinuousModification::ReplaceRulesText(
        top.clone_abilities(),
    )));
    deferred.push(text(ContinuousModification::SetColors(top.colors.clone())));
    if let (Some(p), Some(t)) = (top.power, top.toughness) {
        deferred.push(text(ContinuousModification::SetPt {
            power: Value::Fixed(mtg_ir::Qty::from(i64::from(p))),
            toughness: Value::Fixed(mtg_ir::Qty::from(i64::from(t))),
        }));
    }
}

pub fn compute_battlefield_characteristics(
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    players: &PlayerFacts,
) -> HashMap<GroupId, ComputedCharacteristics> {
    compute_battlefield_characteristics_seeing_graveyard_tops(
        battlefield,
        continuous_effects,
        catalog,
        &[],
        players,
    )
}

pub fn compute_battlefield_characteristics_seeing_graveyard_tops(
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    graveyard_tops: &[Option<ComputedCharacteristics>],
    players: &PlayerFacts,
) -> HashMap<GroupId, ComputedCharacteristics> {
    compute_battlefield_characteristics_with_activity(
        battlefield,
        continuous_effects,
        catalog,
        graveyard_tops,
        players,
        None,
    )
}

/// How many times the layers run for conditions that read a property of an object. Most
/// battlefields have no such condition and run them once.
const SETTLING_ROUNDS: usize = 4;

pub fn compute_battlefield_characteristics_with_activity(
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    graveyard_tops: &[Option<ComputedCharacteristics>],
    players: &PlayerFacts,
    activity: Option<&mut crate::activity::LayerActivity>,
) -> HashMap<GroupId, ComputedCharacteristics> {
    // A condition that reads a property of an object, such as "as long as its power is 4 or
    // greater", looks at the characteristics every layer left, so the layers run again with
    // what the last run left until the conditions give the same answers twice. A condition that
    // answers against itself ends after `SETTLING_ROUNDS` rounds with the last result.
    let mut settled: Option<HashMap<GroupId, ComputedCharacteristics>> = None;
    let mut previous: Option<Vec<bool>> = None;
    for round in 1.. {
        let inputs = LayerInputs {
            battlefield,
            continuous_effects,
            graveyard_tops,
            players,
            settled: settled.as_ref(),
            property_outcomes: RefCell::new(Vec::new()),
        };
        let mut round_activity = activity
            .is_some()
            .then(crate::activity::LayerActivity::default);
        let chars = run_layers(&inputs, catalog, round_activity.as_mut());
        let outcomes = inputs.property_outcomes.into_inner();
        if outcomes.is_empty() || previous.as_ref() == Some(&outcomes) || round == SETTLING_ROUNDS {
            if let (Some(total), Some(last)) = (activity, round_activity) {
                total.changed_indexed.extend(last.changed_indexed);
                total.changed_unindexed.extend(last.changed_unindexed);
            }
            return chars;
        }
        previous = Some(outcomes);
        settled = Some(chars);
    }
    unreachable!("the rounds end at SETTLING_ROUNDS")
}

fn run_layers(
    inputs: &LayerInputs,
    catalog: &dyn CardCatalog,
    mut activity: Option<&mut crate::activity::LayerActivity>,
) -> HashMap<GroupId, ComputedCharacteristics> {
    let battlefield = inputs.battlefield;
    let mut current_chars = base_characteristics(battlefield, catalog);
    let mut deferred: Vec<LayerRecord> = Vec::new();
    for layer in ALL_LAYERS {
        let mut records = Vec::new();
        for g in battlefield {
            mark_records(g, layer, &current_chars, &mut records);
        }
        records.extend(inputs.registered_records(layer, &current_chars));
        inputs.static_ability_records(layer, &current_chars, &mut records, &mut deferred);
        records.extend(deferred.iter().filter(|r| r.layer() == layer).cloned());
        apply_in_dependency_order(
            records,
            &mut current_chars,
            battlefield,
            activity.as_deref_mut(),
        );
        finish_layer(layer, battlefield, &mut current_chars);
    }
    current_chars
}

fn base_characteristics(
    battlefield: &[Group],
    catalog: &dyn CardCatalog,
) -> HashMap<GroupId, ComputedCharacteristics> {
    let mut current_chars = HashMap::new();
    for g in battlefield {
        let mut chars = ComputedCharacteristics::from_base(&g.state, catalog);
        let base_summary = if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
            format!("{p}/{t}")
        } else {
            chars.name.clone()
        };
        chars.trace.push(LayerTraceStep {
            layer: Layer::Copy,
            effect_id: None,
            source_group: Some(g.id),
            source_name: Some(chars.name.clone()),
            timestamp: g.timestamps.object.0,
            characteristic: "base".to_string(),
            value_after: base_summary,
            duration: None,
            granted_keywords: Vec::new(),
        });
        current_chars.insert(g.id, chars);
    }
    current_chars
}

fn apply_in_dependency_order(
    records: Vec<LayerRecord>,
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
    mut activity: Option<&mut crate::activity::LayerActivity>,
) {
    let (defining, others): (Vec<_>, Vec<_>) =
        records.into_iter().partition(is_characteristic_defining);
    for mut remaining in [defining, others] {
        if remaining.len() == 1 {
            apply_layer_record(
                &remaining[0],
                current_chars,
                battlefield,
                activity.as_deref_mut(),
            );
            continue;
        }
        while !remaining.is_empty() {
            let independent: Vec<usize> = (0..remaining.len())
                .filter(|&i| {
                    !remaining.iter().enumerate().any(|(j, a)| {
                        i != j && effect_depends_on(&remaining[i], a, current_chars, battlefield)
                    })
                })
                .collect();

            if independent.len() == remaining.len() {
                remaining.sort_by_key(|r| r.rec.timestamp);
                for record in remaining {
                    apply_layer_record(
                        &record,
                        current_chars,
                        battlefield,
                        activity.as_deref_mut(),
                    );
                }
                break;
            }

            let candidates: Vec<usize> = if independent.is_empty() {
                // Dependency loop: break with earliest timestamp (Rule 613.8b)
                (0..remaining.len()).collect()
            } else {
                independent
            };
            let Some(chosen_idx) = candidates
                .into_iter()
                .min_by_key(|&idx| remaining[idx].rec.timestamp)
            else {
                break;
            };
            let chosen = remaining.remove(chosen_idx);
            apply_layer_record(&chosen, current_chars, battlefield, activity.as_deref_mut());
        }
    }
}

fn finish_layer(
    layer: Layer,
    battlefield: &[Group],
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
) {
    if matches!(layer, Layer::Control | Layer::Type) {
        update_modified_by_attachment(battlefield, current_chars);
    }
    if layer == Layer::Copy {
        for g in battlefield.iter().filter(|g| g.state.bestowed) {
            if let Some(chars) = current_chars.get_mut(&g.id) {
                crate::keywords::bestow(
                    &mut chars.card_types,
                    &mut chars.subtypes,
                    &mut chars.enchant,
                );
            }
        }
    }
    if layer == Layer::Type {
        for g in battlefield {
            if let Some(chars) = current_chars.get_mut(&g.id)
                && g.state.ring_bearer_for == Some(chars.controller)
                && !chars
                    .supertypes
                    .contains(&mtg_ir::card_type::SuperType::Legendary)
            {
                chars
                    .supertypes
                    .push(mtg_ir::card_type::SuperType::Legendary);
            }
        }
    }
    if layer == Layer::Ability {
        for g in battlefield {
            if g.state.suspected
                && let Some(chars) = current_chars.get_mut(&g.id)
            {
                if !chars.keywords.contains(&mtg_ir::KeywordId::Menace) {
                    chars.keywords.push(mtg_ir::KeywordId::Menace);
                }
                chars.cant_block = true;
            }
            if let Some(chars) = current_chars.get_mut(&g.id)
                && crate::keywords::unleash_stops_blocks(chars, &g.state)
            {
                chars.cant_block = true;
            }
        }
    }
    // The values the setting effects left are the base values (rule 208.4b).
    if layer == Layer::Pt7bSet {
        for chars in current_chars.values_mut() {
            if chars.card_types.contains(&CardType::Creature) {
                chars.power.get_or_insert(0);
                chars.toughness.get_or_insert(0);
            }
            chars.base_power = chars.power;
            chars.base_toughness = chars.toughness;
        }
    }
    if layer == Layer::Pt7cModify {
        apply_hone_counters(battlefield, current_chars);
        apply_pt_counters(battlefield, current_chars);
    }
}

fn apply_hone_counters(
    battlefield: &[Group],
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
) {
    for g in battlefield {
        let Some(target) = g.state.attached_to else {
            continue;
        };
        let hone = g
            .state
            .counters
            .get(&CounterKind::Hone)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        let hone = hone.saturating_mul(g.copies());
        if hone > 0
            && let Some(chars) = current_chars.get_mut(&target)
            && let Some(p) = &mut chars.power
        {
            *p += hone;
        }
    }
}

fn apply_pt_counters(
    battlefield: &[Group],
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
) {
    for g in battlefield {
        let count = |kind| {
            g.state
                .counters
                .get(&kind)
                .and_then(|q| q.to_i64())
                .unwrap_or(0) as i32
        };
        let net = count(CounterKind::P1P1) - count(CounterKind::M1M1);
        if net == 0 {
            continue;
        }
        if let Some(chars) = current_chars.get_mut(&g.id)
            && let (Some(p), Some(t)) = (&mut chars.power, &mut chars.toughness)
        {
            *p += net;
            *t += net;
            let after_str = format!("{p}/{t}");
            chars.trace.push(LayerTraceStep {
                layer: Layer::Pt7cModify,
                effect_id: None,
                source_group: Some(g.id),
                source_name: Some("Counters".to_string()),
                timestamp: g.timestamps.object.0,
                characteristic: "Counters (+1/+1 / -1/-1)".to_string(),
                value_after: after_str,
                duration: None,
                granted_keywords: Vec::new(),
            });
        }
    }
}

fn update_modified_by_attachment(
    battlefield: &[Group],
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
) {
    let mut modified_targets = std::collections::HashSet::new();
    for att in battlefield {
        let Some(target_id) = att.state.attached_to else {
            continue;
        };
        let Some(att_chars) = current_chars.get(&att.id) else {
            continue;
        };
        let Some(target_chars) = current_chars.get(&target_id) else {
            continue;
        };
        let is_equipment = att_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Equipment"));
        let is_own_aura = att_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Aura"))
            && att_chars.controller == target_chars.controller;
        if is_equipment || is_own_aura {
            modified_targets.insert(target_id);
        }
    }
    for (gid, chars) in current_chars.iter_mut() {
        chars.modified_by_attachment = modified_targets.contains(gid);
    }
}

pub fn compute_characteristics(
    group: &Group,
    battlefield: &[Group],
    continuous_effects: &[ContinuousEffectRecord],
    catalog: &dyn CardCatalog,
    players: &PlayerFacts,
) -> ComputedCharacteristics {
    if battlefield.iter().any(|g| g.id == group.id) {
        let all = compute_battlefield_characteristics_seeing_graveyard_tops(
            battlefield,
            continuous_effects,
            catalog,
            &[],
            players,
        );
        all.get(&group.id)
            .cloned()
            .unwrap_or_else(|| ComputedCharacteristics::from_base(&group.state, catalog))
    } else {
        let mut chars = ComputedCharacteristics::from_base(&group.state, catalog);
        for rec in continuous_effects {
            if group.state.applied_effects.contains(&rec.id) {
                let eval_p = match &rec.modification {
                    ContinuousModification::SetPtCda { power, .. }
                    | ContinuousModification::SetPt { power, .. }
                    | ContinuousModification::ModifyPtValue { power, .. } => Some(eval_val(
                        power,
                        chars.controller,
                        rec.source,
                        battlefield,
                        &HashMap::new(),
                    )),
                    _ => None,
                };
                let eval_t = match &rec.modification {
                    ContinuousModification::SetPtCda { toughness, .. }
                    | ContinuousModification::SetPt { toughness, .. }
                    | ContinuousModification::SetToughness(toughness)
                    | ContinuousModification::ModifyPtValue { toughness, .. } => Some(eval_val(
                        toughness,
                        chars.controller,
                        rec.source,
                        battlefield,
                        &HashMap::new(),
                    )),
                    _ => None,
                };
                apply_continuous_modification(
                    &mut chars,
                    &rec.modification,
                    eval_p,
                    eval_t,
                    Some(rec.source),
                    Some(rec.controller),
                );
            }
        }
        chars
    }
}

fn is_characteristic_defining(record: &LayerRecord) -> bool {
    record.origin == RecordOrigin::StaticAbility
        && matches!(record.rec.filter, EffectFilter::Matching(Filter::SelfRef))
        && matches!(
            record.rec.modification,
            ContinuousModification::AddAllCreatureTypes | ContinuousModification::SetColors(_)
        )
}

fn mark_records(
    g: &Group,
    layer: Layer,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    records: &mut Vec<LayerRecord>,
) {
    let blitzed = g.state.cast_for == Some(KeywordId::Blitz);
    if g.state.stickers.is_empty() && g.state.counters.is_empty() && !blitzed {
        return;
    }
    let Some(chars) = current_chars.get(&g.id) else {
        return;
    };
    let record = |origin, stamp: Option<u64>, modification| {
        LayerRecord::unregistered(
            origin,
            stamp.filter(|s| *s != 0).unwrap_or(g.timestamps.object.0),
            g.id,
            chars.controller,
            modification,
            Filter::SelfRef,
            None,
        )
    };
    if layer == Layer::Ability {
        for modification in crate::keywords::blitz::abilities_of_blitzed(&g.state) {
            records.push(record(RecordOrigin::KeywordCounter, None, modification));
        }
        for (kind, count) in &g.state.counters {
            if let CounterKind::Keyword(kw) = kind
                && count.is_positive()
            {
                let stamp = g.timestamps.counter(*kw).map(|entry| entry.stamp);
                records.push(record(
                    RecordOrigin::KeywordCounter,
                    stamp,
                    crate::keywords::gained_from_a_counter(*kw),
                ));
            }
        }
    }
    for placed in &g.state.stickers {
        use mtg_ir::sticker::StickerKind;
        let modification = match &placed.sticker.kind {
            StickerKind::Name(word) => ContinuousModification::AddNameWord {
                word: word.clone(),
                position: placed.position,
            },
            StickerKind::Ability(kw) => ContinuousModification::AddKeyword(*kw),
            StickerKind::PowerToughness(p, t) if chars.power.is_some() => {
                ContinuousModification::SetPt {
                    power: Value::Fixed(mtg_ir::Qty::from(i64::from(*p))),
                    toughness: Value::Fixed(mtg_ir::Qty::from(i64::from(*t))),
                }
            }
            _ => continue,
        };
        if modification.layer() == layer {
            records.push(record(
                RecordOrigin::Sticker,
                Some(placed.stamp.0),
                modification,
            ));
        }
    }
}

fn apply_layer_record(
    record: &LayerRecord,
    current_chars: &mut HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
    mut activity: Option<&mut crate::activity::LayerActivity>,
) {
    let chosen_rec = &record.rec;
    let still_exists = if record.origin == RecordOrigin::StaticAbility {
        if let Some(src_chars) = current_chars.get(&chosen_rec.source) {
            src_chars.iter_abilities().any(|ab| {
                if let Some(sa) = crate::keywords::continuous_ability(ab) {
                    // "You control it" names the source's controller, which the record
                    // already holds instead of the printed seat (rule 613.1b).
                    sa.modifications
                        .iter()
                        .any(|m| match (m, &chosen_rec.modification) {
                            (
                                ContinuousModification::ChangeController(_),
                                ContinuousModification::ChangeController(_),
                            )
                            | (
                                ContinuousModification::CopyChosenObject,
                                ContinuousModification::Copy { .. },
                            )
                            | (
                                ContinuousModification::KeywordsAmong { .. },
                                ContinuousModification::AddKeyword(_)
                                | ContinuousModification::AddAbility(_),
                            ) => true,
                            (a, b) => a == b,
                        })
                } else {
                    false
                }
            })
        } else {
            false
        }
    } else {
        true
    };

    if still_exists {
        let source_pile = battlefield
            .iter()
            .find(|g| g.id == chosen_rec.source)
            .map_or(1, Group::copies);
        for g in battlefield {
            // A face-down permanent that becomes a copy keeps its face-down characteristics:
            // the copy takes effect when it is turned face up (rule 708.10).
            if g.state.face_down
                && matches!(chosen_rec.modification, ContinuousModification::Copy { .. })
            {
                continue;
            }
            let copies = record_copies_on(record, source_pile, g, current_chars, battlefield)
                .saturating_mul(record.ability_copies);
            if copies > 0 {
                let src_name = match record.origin {
                    RecordOrigin::KeywordCounter => Some("Counters".to_string()),
                    RecordOrigin::Sticker => Some("Sticker".to_string()),
                    _ => current_chars
                        .get(&chosen_rec.source)
                        .map(|c| c.name.clone()),
                };
                let from_mark = record.origin.is_mark();
                let (eval_p, eval_t) = evaluated_pt(chosen_rec, g.id, current_chars, battlefield);
                let chars = current_chars.get_mut(&g.id).unwrap();
                let track = activity.is_some() && !record.origin.is_mark();
                let before_fp = track.then(|| crate::activity::CharsFingerprint::of(chars));
                let keywords_before = chars.keywords.clone();
                let modification = stacked_modification(&chosen_rec.modification, copies);
                let total = |v: Option<i32>| {
                    v.map(|v| v.saturating_mul(value_factor(&chosen_rec.modification, copies)))
                };
                let copy_link = matches!(
                    &chosen_rec.modification,
                    ContinuousModification::Copy { .. }
                )
                .then(|| {
                    if record.origin == RecordOrigin::StaticAbility {
                        chosen_rec.source.0 | (1u64 << 63)
                    } else {
                        chosen_rec.id.0
                    }
                });
                let mut granted_with = None;
                if let Some(modification) = modification {
                    let prev_len = chars.abilities.len();
                    apply_continuous_modification_with_copy(
                        chars,
                        &modification,
                        total(eval_p),
                        total(eval_t),
                        Some(chosen_rec.source),
                        Some(chosen_rec.controller),
                        copy_link,
                        copies,
                    );
                    if matches!(*modification, ContinuousModification::AddAbility(_))
                        && chars.abilities.len() > prev_len
                        && let Some(last) = chars.abilities.last_mut()
                    {
                        last.stamp = chosen_rec.timestamp;
                        if let Ability::KeywordWith(keyword) = &last.ability {
                            granted_with = Some(keyword.clone());
                        }
                    }
                }
                if matches!(
                    chosen_rec.modification,
                    ContinuousModification::HasStickerAbilities
                ) {
                    let owner = chars.controller;
                    let granted: Vec<_> = battlefield
                        .iter()
                        .filter(|o| o.id != g.id && o.state.owner.0 == owner)
                        .flat_map(|o| o.state.stickers.iter())
                        .filter_map(|p| match p.sticker.kind {
                            mtg_ir::sticker::StickerKind::Ability(kw) => Some(kw),
                            _ => None,
                        })
                        .collect();
                    for kw in granted {
                        if !chars.keywords.contains(&kw) && !chars.cant_have.contains(&kw) {
                            chars.keywords.push(kw);
                        }
                    }
                }
                if let (Some(before), Some(act)) = (before_fp, activity.as_deref_mut())
                    && crate::activity::CharsFingerprint::of(chars) != before
                {
                    act.record_change(
                        chosen_rec.source,
                        record.ability_index,
                        &chosen_rec.modification,
                    );
                }
                let granted_keywords = chars
                    .keywords
                    .iter()
                    .filter(|k| !keywords_before.contains(k))
                    .map(|k| mtg_ir::keyword::KeywordAbility::with_cost(*k, Vec::new()))
                    .chain(granted_with)
                    .collect();
                let after_summary = char_summary(chars, chosen_rec.modification.layer());
                chars.trace.push(LayerTraceStep {
                    layer: chosen_rec.modification.layer(),
                    effect_id: (record.origin == RecordOrigin::Registered).then_some(chosen_rec.id),
                    source_group: Some(chosen_rec.source),
                    source_name: src_name,
                    timestamp: chosen_rec.timestamp,
                    characteristic: characteristic_name(chosen_rec.modification.layer())
                        .to_string(),
                    value_after: after_summary,
                    duration: (!from_mark).then_some(chosen_rec.duration),
                    granted_keywords,
                });
            }
        }
    }
}

fn characteristic_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Copy => "Copiable values",
        Layer::Control => "Controller",
        Layer::Text => "Text",
        Layer::Type => "Types",
        Layer::Color => "Colors",
        Layer::Ability => "Abilities",
        Layer::Pt7aCda | Layer::Pt7bSet | Layer::Pt7cModify | Layer::Pt7dSwitch => {
            "Power and toughness"
        }
        Layer::Rules => "Rules",
    }
}

fn filter_inspects_property(
    filter: &Filter,
    prop_check: impl Fn(&ObjProperty) -> bool + Copy,
) -> bool {
    match filter {
        Filter::PropertyCompare { prop, .. } => prop_check(prop),
        Filter::TougherThanPower => {
            prop_check(&ObjProperty::Power) || prop_check(&ObjProperty::Toughness)
        }
        Filter::And(list) | Filter::Or(list) => {
            list.iter().any(|f| filter_inspects_property(f, prop_check))
        }
        Filter::Not(inner) => filter_inspects_property(inner, prop_check),
        _ => false,
    }
}

fn filter_inspects_types(filter: &Filter) -> bool {
    match filter {
        Filter::HasType(_)
        | Filter::HasSupertype(_)
        | Filter::HasSubtype(_)
        | Filter::SubtypeBatch(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_types),
        Filter::Not(inner) => filter_inspects_types(inner),
        _ => false,
    }
}

fn filter_inspects_colors(filter: &Filter) -> bool {
    match filter {
        Filter::Color(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_colors),
        Filter::Not(inner) => filter_inspects_colors(inner),
        _ => false,
    }
}

fn filter_inspects_controller(filter: &Filter) -> bool {
    match filter {
        Filter::Controller(_) => true,
        Filter::And(list) | Filter::Or(list) => list.iter().any(filter_inspects_controller),
        Filter::Not(inner) => filter_inspects_controller(inner),
        _ => false,
    }
}

fn effect_depends_on(
    b: &LayerRecord,
    a: &LayerRecord,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    in_same_layer(b, a)
        && !either_defines_pt(b, a)
        && (removes_static_ability_of(a, b, current_chars, battlefield)
            || changes_what_it_applies_to(a, b, current_chars, battlefield))
}

fn in_same_layer(b: &LayerRecord, a: &LayerRecord) -> bool {
    b.layer() == a.layer()
}

fn either_defines_pt(b: &LayerRecord, a: &LayerRecord) -> bool {
    [b, a]
        .iter()
        .any(|r| matches!(r.rec.modification, ContinuousModification::SetPtCda { .. }))
}

fn removes_static_ability_of(
    a: &LayerRecord,
    b: &LayerRecord,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    b.origin == RecordOrigin::StaticAbility
        && matches!(a.rec.modification, ContinuousModification::LoseAllAbilities)
        && battlefield
            .iter()
            .find(|g| g.id == b.rec.source)
            .is_some_and(|src| matches_record_filter(&a.rec, src, current_chars, battlefield))
}

fn could_change_filter_match(a: &ContinuousModification, b_filter: &Filter) -> bool {
    match a {
        ContinuousModification::ModifyPt { .. }
        | ContinuousModification::ModifyPtValue { .. }
        | ContinuousModification::SetPt { .. }
        | ContinuousModification::SetToughness(_)
        | ContinuousModification::SetPtCda { .. }
        | ContinuousModification::SwitchPt => filter_inspects_property(b_filter, |p| {
            matches!(p, ObjProperty::Power | ObjProperty::Toughness)
        }),
        ContinuousModification::AddType(_)
        | ContinuousModification::RemoveType(_)
        | ContinuousModification::SetType(_) => filter_inspects_types(b_filter),
        ContinuousModification::AddColor(_) | ContinuousModification::SetColors(_) => {
            filter_inspects_colors(b_filter)
        }
        ContinuousModification::ChangeController(_) => filter_inspects_controller(b_filter),
        _ => true,
    }
}

fn changes_what_it_applies_to(
    a: &LayerRecord,
    b: &LayerRecord,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    let (a, b) = (&a.rec, &b.rec);
    let EffectFilter::Matching(ref b_filter) = b.filter else {
        return false;
    };
    if !could_change_filter_match(&a.modification, b_filter) {
        return false;
    }
    let src_key = current_chars.get(&b.source).and_then(|s| s.name_key());
    battlefield.iter().any(|g| {
        if !matches_record_filter(a, g, current_chars, battlefield) {
            return false;
        }
        let Some(before) = current_chars.get(&g.id) else {
            return false;
        };
        let matched_before = matches_record_filter(b, g, current_chars, battlefield);
        let mut after = before.clone();
        let (eval_p, eval_t) = evaluated_pt(a, g.id, current_chars, battlefield);
        apply_continuous_modification(
            &mut after,
            &a.modification,
            eval_p,
            eval_t,
            Some(a.source),
            Some(a.controller),
        );
        let matched_after = chars_match_filter(
            &after,
            g,
            b_filter,
            b.source,
            src_key.as_deref(),
            b.controller,
            battlefield,
        );
        matched_before != matched_after
    })
}

fn evaluated_pt(
    rec: &ContinuousEffectRecord,
    affected: GroupId,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> (Option<i32>, Option<i32>) {
    let (power, toughness) = match &rec.modification {
        ContinuousModification::SetPtCda { power, toughness }
        | ContinuousModification::SetPt { power, toughness }
        | ContinuousModification::ModifyPtValue { power, toughness } => (Some(power), toughness),
        ContinuousModification::SetToughness(toughness) => (None, toughness),
        _ => return (None, None),
    };
    let viewer = value_viewer(rec.source, affected, current_chars);
    let eval = |value| {
        Some(eval_val(
            value,
            viewer,
            rec.source,
            battlefield,
            current_chars,
        ))
    };
    (power.and_then(eval), eval(toughness))
}

/// Applies one exception of a copy effect. A set power and toughness is a fixed value here,
/// part of what the copy is (rule 707.9b).
fn apply_copy_exception(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    source: Option<GroupId>,
) {
    if let ContinuousModification::SetPt { power, toughness } = m
        && let (Value::Fixed(p), Value::Fixed(t)) = (power, toughness)
    {
        chars.power = p.to_i64().map(|v| v as i32);
        chars.toughness = t.to_i64().map(|v| v as i32);
        return;
    }
    apply_continuous_modification(chars, m, None, None, source, None);
}

pub fn apply_continuous_modification(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    eval_p: Option<i32>,
    eval_t: Option<i32>,
    source: Option<GroupId>,
    effect_controller: Option<usize>,
) {
    apply_continuous_modification_with_copy(
        chars,
        m,
        eval_p,
        eval_t,
        source,
        effect_controller,
        None,
        1,
    );
}

fn lose_keyword(chars: &mut ComputedCharacteristics, kw: KeywordId) {
    let lost = |kind: KeywordId| {
        kind == kw || (kw == KeywordId::Banding && kind == KeywordId::BandsWithOther)
    };
    chars.keywords.retain(|k| !lost(*k));
    chars.retain_abilities(|a| {
        !matches!(a, Ability::Keyword(k) if lost(*k))
            && !matches!(a, Ability::KeywordWith(ka) if lost(ka.kind))
    });
}

#[allow(clippy::too_many_arguments)]
fn apply_continuous_modification_with_copy(
    chars: &mut ComputedCharacteristics,
    m: &ContinuousModification,
    eval_p: Option<i32>,
    eval_t: Option<i32>,
    source: Option<GroupId>,
    effect_controller: Option<usize>,
    copy_link: Option<u64>,
    ability_copies: i32,
) {
    match m {
        ContinuousModification::Copy { values, exceptions } => {
            chars.name = values.name.clone();
            chars.interchangeable_key = values.interchangeable_key.clone();
            chars.enchant = values.enchant.clone();
            chars.card_types = values.card_types.clone();
            chars.supertypes = values.supertypes.clone();
            chars.subtypes = values.subtypes.clone();
            chars.colors = values.colors.clone();
            chars.power = values.power;
            chars.toughness = values.toughness;
            chars.loyalty = values.loyalty;
            chars.defense = values.defense;
            chars.keywords = values.keywords.clone();
            chars.set_abilities_with_copy(
                values.abilities.clone(),
                values.granter.map(GroupId),
                copy_link,
            );
            chars.mana_value = values.mana_cost.as_ref().map_or(0, |c| c.mana_value());
            chars.mana_cost = values.mana_cost.clone();
            // An exception that depends on what the copy is looks at the copy with every
            // other exception already applied (rule 707.9f).
            for ex in exceptions {
                if !matches!(ex, ContinuousModification::IfCopyHasType { .. }) {
                    apply_copy_exception(chars, ex, source);
                }
            }
            for ex in exceptions {
                if let ContinuousModification::IfCopyHasType {
                    card_type,
                    modifications,
                } = ex
                    && chars.card_types.contains(card_type)
                {
                    for m in modifications {
                        apply_copy_exception(chars, m, source);
                    }
                }
            }
        }
        ContinuousModification::IfCopyHasType { .. } => {}
        ContinuousModification::ChangeController(p) => {
            chars.controller = *p;
        }
        ContinuousModification::AddNameWord { word, position } => {
            crate::stickers::add_name_word(&mut chars.name, word, *position);
            chars.interchangeable_key = None;
        }
        ContinuousModification::SetName(name) => {
            chars.name = name.clone();
            chars.all_creature_names = false;
        }
        ContinuousModification::AddAllCreatureNames => {
            chars.all_creature_names = true;
        }
        ContinuousModification::ReplaceRulesText(abilities) => {
            chars.set_abilities(abilities.clone(), source);
            chars.keywords = abilities
                .iter()
                .filter_map(|a| match a {
                    Ability::Keyword(k) => Some(*k),
                    _ => None,
                })
                .collect();
        }
        ContinuousModification::FullTextOfTopGraveyardCreature
        | ContinuousModification::SpellsCastGain(_)
        | ContinuousModification::CastFromGraveyard { .. } => {}
        ContinuousModification::TextChange { from, to } => {
            for st in &mut chars.subtypes {
                if st == from {
                    *st = to.clone();
                }
            }
            let mut raw = chars.clone_abilities();
            change_words_in_abilities(&mut raw, from, to);
            for (entry, ab) in chars.abilities.iter_mut().zip(raw) {
                entry.ability = ab;
            }
        }
        ContinuousModification::AddType(t) => {
            if !chars.card_types.contains(t) {
                chars.card_types.push(*t);
            }
        }
        ContinuousModification::RemoveType(t) => {
            chars.card_types.retain(|c| c != t);
            let left = chars.card_types.clone();
            chars
                .subtypes
                .retain(|st| mtg_ir::card_type::subtype_fits(st, &left));
        }
        ContinuousModification::SetType(t) => {
            // An instant or a sorcery keeps its type (rule 205.1a).
            let mut kept: Vec<_> = chars
                .card_types
                .iter()
                .copied()
                .filter(|c| {
                    matches!(
                        c,
                        mtg_ir::card_type::CardType::Instant | mtg_ir::card_type::CardType::Sorcery
                    )
                })
                .collect();
            if !kept.contains(t) {
                kept.push(*t);
            }
            chars.card_types = kept;
        }
        ContinuousModification::AddSubtype(st) => {
            if !chars.subtypes.contains(st)
                && mtg_ir::card_type::subtype_fits(st, &chars.card_types)
            {
                chars.subtypes.push(st.clone());
                if chars.card_types.contains(&CardType::Land)
                    && let Some(ability) = mtg_ir::basic_land_mana_ability(st)
                {
                    chars.push_ability(ability, None);
                }
            }
        }
        ContinuousModification::AddAllCreatureTypes => {
            let all = mtg_ir::continuous::ALL_CREATURE_TYPES.to_string();
            if !chars.subtypes.contains(&all) {
                chars.subtypes.push(all);
            }
        }
        ContinuousModification::SetCreatureType(st) => {
            let only_planeswalker = chars.card_types.contains(&CardType::Planeswalker)
                && !chars.card_types.contains(&CardType::Creature);
            if !only_planeswalker {
                chars
                    .subtypes
                    .retain(|old| !mtg_ir::card_type::subtype_fits(old, &[CardType::Creature]));
            }
            chars.subtypes.push(st.clone());
        }
        ContinuousModification::SetSubtype(st) => {
            chars.subtypes = vec![st.clone()];
            // Setting a land's type to a basic land type removes the abilities of its rules
            // text and its old land types, and gives it that type's mana ability (rule 305.7).
            if chars.card_types.contains(&CardType::Land)
                && let Some(ability) = mtg_ir::basic_land_mana_ability(st)
            {
                chars.set_abilities(vec![ability], None);
                chars.keywords.clear();
            }
        }
        ContinuousModification::AddColor(c) => {
            if !chars.colors.contains(c) {
                chars.colors.push(*c);
            }
        }
        ContinuousModification::SetColors(colors) => {
            chars.colors = colors.clone();
        }
        ContinuousModification::AddKeyword(kw) => {
            if !chars.keywords.contains(kw) && !chars.cant_have.contains(kw) {
                chars.keywords.push(*kw);
                if *kw == KeywordId::Changeling {
                    crate::keywords::add_every_creature_type(&mut chars.subtypes);
                }
            }
        }
        ContinuousModification::CantHaveKeyword(kw) => {
            if !chars.cant_have.contains(kw) {
                chars.cant_have.push(*kw);
            }
            lose_keyword(chars, *kw);
        }
        ContinuousModification::KeywordsAmong { .. }
        | ContinuousModification::PlayerKeyword(_)
        | ContinuousModification::PlayerKeywordWith(_)
        | ContinuousModification::CantBeCountered
        | ContinuousModification::CantBeCopied
        | ContinuousModification::CastableFromGraveyard
        | ContinuousModification::CastableFromGraveyardFor(_)
        | ContinuousModification::CantHaveCounters(_)
        | ContinuousModification::DoubleCountersYouPut(_)
        | ContinuousModification::CantGainLife(_)
        | ContinuousModification::SpendManaAsAnyColor
        | ContinuousModification::PutLandAsYouCascade
        | ContinuousModification::RevealFirstDraw
        | ContinuousModification::CantDraw(_)
        | ContinuousModification::CantDrawMoreThanOne(_)
        | ContinuousModification::CantLoseLife(_) => {}
        ContinuousModification::RemoveKeyword(kw) => {
            lose_keyword(chars, *kw);
        }
        ContinuousModification::AddAbility(ab) => {
            if let Ability::Keyword(kw) = ab.as_ref() {
                if chars.cant_have.contains(kw) {
                    return;
                }
                if !chars.keywords.contains(kw) {
                    chars.keywords.push(*kw);
                }
            } else if let Ability::KeywordWith(ka) = ab.as_ref()
                && chars.cant_have.contains(&ka.kind)
            {
                return;
            }
            let granted_copies = match ab.as_ref() {
                Ability::Keyword(_) | Ability::Activated { .. } => 1,
                _ => ability_copies.max(1),
            };
            chars.push_ability_copies(*ab.clone(), source, granted_copies);
        }
        ContinuousModification::ProtectionKeep(keep) => {
            if let Some(last) = chars.abilities.iter_mut().rev().find(|entry| {
                entry.granter == source
                    && entry.keeps_attachment.is_none()
                    && matches!(
                        entry.ability,
                        Ability::KeywordWith(ref ka)
                            if ka.kind == mtg_ir::keyword::KeywordId::Protection
                    )
            }) {
                last.keeps_attachment = Some(*keep);
            }
        }
        ContinuousModification::LoseTapActivatedAbilities => {
            chars.retain_abilities(|a| {
                !matches!(a, Ability::Activated { costs, .. }
                    if costs.contains(&mtg_ir::cost::Cost::Tap))
            });
        }
        ContinuousModification::HasStickerAbilities => {}
        ContinuousModification::LoseAllAbilities => {
            chars.clear_abilities();
            chars.keywords.clear();
            chars.lost_all_abilities = true;
        }
        ContinuousModification::SetPtCda { .. }
        | ContinuousModification::SetPt { .. }
        | ContinuousModification::SetToughness(_) => {
            if let Some(p) = eval_p {
                chars.power = Some(p);
            }
            if let Some(t) = eval_t {
                chars.toughness = Some(t);
            }
        }
        ContinuousModification::ModifyPt { power, toughness } => {
            if let Some(ref mut p) = chars.power {
                *p += power;
            }
            if let Some(ref mut t) = chars.toughness {
                *t += toughness;
            }
        }
        ContinuousModification::ModifyPtValue { .. } => {
            if let (Some(p), Some(dp)) = (chars.power.as_mut(), eval_p) {
                *p += dp;
            }
            if let (Some(t), Some(dt)) = (chars.toughness.as_mut(), eval_t) {
                *t += dt;
            }
        }
        ContinuousModification::SwitchPt => {
            std::mem::swap(&mut chars.power, &mut chars.toughness);
        }
        ContinuousModification::CantAttack => {
            chars.cant_attack = true;
        }
        ContinuousModification::CantAttackAlone => {
            chars.cant_attack_alone = true;
        }
        ContinuousModification::CantAttackPlayer(pref) => {
            let seat = match pref {
                mtg_ir::obj_ref::PlayerRef::You => effect_controller,
                _ => None,
            };
            if let Some(s) = seat
                && !chars.cant_attack_players.contains(&s)
            {
                chars.cant_attack_players.push(s);
            }
        }
        ContinuousModification::CantCrew => {
            chars.crewing.cant = true;
        }
        ContinuousModification::CrewsAs(power) => {
            chars.crewing.count_as(power);
        }
        ContinuousModification::CantBlock => {
            chars.cant_block = true;
        }
        ContinuousModification::DoesntUntap => {
            chars.doesnt_untap = true;
        }
        ContinuousModification::BlockTax { generic } => {
            chars.block_tax += generic;
        }
        ContinuousModification::BlocksEachCombatIfAble => {
            chars.blocks_each_combat_if_able = true;
        }
        ContinuousModification::BlocksSourceIfAble => {
            if let Some(attacker) = source {
                chars.must_block.push(attacker);
            }
        }
        ContinuousModification::AttackTax { generic, walkers } => {
            chars.attack_tax_players += generic;
            if *walkers {
                chars.attack_tax_walkers += generic;
            }
        }
        ContinuousModification::AdditionalLandPlays(n) => {
            chars.extra_land_plays += n;
        }
        ContinuousModification::RevealTopOfLibrary
        | ContinuousModification::LookAtTopOfLibrary
        | ContinuousModification::PlotOnLibraryTop
        | ContinuousModification::DiscardToLibraryTop
        | ContinuousModification::MayPlotFromLibraryTop
        | ContinuousModification::MayCastFromLibraryTop => {}
        ContinuousModification::MayBlockCreaturesWith(kind) => {
            if !chars.may_block_creatures_with.contains(kind) {
                chars.may_block_creatures_with.push(*kind);
            }
        }
        ContinuousModification::AsThoughWithout { keyword, for_you } => {
            let entry = (keyword.clone(), effect_controller.filter(|_| *for_you));
            if !chars.as_though_without.contains(&entry) {
                chars.as_though_without.push(entry);
            }
        }
        ContinuousModification::CantBeBlocked => {
            chars.cant_be_blocked = true;
        }
        ContinuousModification::AttacksEachCombatIfAble => {
            chars.attacks_each_combat_if_able = true;
        }
        ContinuousModification::AttacksPlayerIfAble(player) => {
            chars.attacks_players_if_able.push(*player);
        }
        ContinuousModification::GoadedBy(goader) => {
            chars.attacks_each_combat_if_able = true;
            if !chars.goaded_by.contains(goader) {
                chars.goaded_by.push(*goader);
            }
        }
        ContinuousModification::Detained => {
            chars.detained = true;
            chars.cant_attack = true;
            chars.cant_block = true;
        }
        ContinuousModification::CantBeRegenerated => {
            chars.cant_be_regenerated = true;
        }
        ContinuousModification::CantTransform => {
            chars.cant_transform = true;
        }
        ContinuousModification::CantBeBeamedUp => {
            chars.cant_be_beamed_up = true;
        }
        ContinuousModification::StaticRegenerate => {
            chars.static_regenerate = true;
        }
        ContinuousModification::CantPhaseIn
        | ContinuousModification::CostReduction(_)
        | ContinuousModification::CostIncrease(_)
        | ContinuousModification::CostReductionGeneric(_)
        | ContinuousModification::CantCastSpells(_)
        | ContinuousModification::CastAsThoughFlash
        | ContinuousModification::CastOnlyDuring(_)
        | ContinuousModification::CastFromFaceDownExile
        | ContinuousModification::DelayedWhenCastFromFaceDownExile(_)
        | ContinuousModification::ActivationCostChange { .. }
        | ContinuousModification::LoyaltyCostChange { .. }
        | ContinuousModification::CantEnterBattlefield
        | ContinuousModification::SpendManaAsAnyType
        | ContinuousModification::TriggersAdditionalTime { .. }
        | ContinuousModification::CardsHave { .. }
        | ContinuousModification::KeywordCostChange { .. }
        | ContinuousModification::ActivateAgain { .. }
        | ContinuousModification::CantActivateAbilities { .. } => {}
        ContinuousModification::CounterLimit { .. } => {}
        ContinuousModification::EntersWithCounters { .. }
        | ContinuousModification::LinkedTrigger { .. } => {}
        ContinuousModification::CantBeBlockedByMoreThanOne => {
            chars.cant_be_blocked_by_more_than_one = true;
        }
        ContinuousModification::ChooseColorBeforeGame
        | ContinuousModification::CopyChosenObject
        | ContinuousModification::SurveilBonus(_)
        | ContinuousModification::ExtraVotes { .. }
        | ContinuousModification::ExtraVillainousChoice(_)
        | ContinuousModification::MayExertAsItAttacks => {}
    }
}

fn value_viewer(
    source: GroupId,
    affected: GroupId,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> usize {
    current_chars
        .get(&source)
        .or_else(|| current_chars.get(&affected))
        .map(|c| c.controller)
        .unwrap_or(0)
}

fn eval_val(
    val: &Value,
    controller: usize,
    source: GroupId,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> i32 {
    match val {
        Value::Fixed(q) => q.to_i64().unwrap_or(0) as i32,
        Value::Product(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                * eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::Sum(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                + eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::Difference(a, b) => {
            eval_val(a, controller, source, battlefield, current_chars)
                - eval_val(b, controller, source, battlefield, current_chars)
        }
        Value::CountMatching(filter) => {
            let src_key = current_chars.get(&source).and_then(|s| s.name_key());
            let mut count = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id) {
                    let matching = FilterSource::count_in(g, source, |seen_from| {
                        chars_match_filter(
                            gc,
                            g,
                            filter,
                            seen_from,
                            src_key.as_deref(),
                            controller,
                            battlefield,
                        )
                    });
                    count += matching.to_i64().unwrap_or(1) as i32;
                }
            }
            count
        }
        Value::GreatestPower(filter) => {
            let src_key = current_chars.get(&source).and_then(|s| s.name_key());
            let mut best = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id)
                    && FilterSource::count_in(g, source, |seen_from| {
                        chars_match_filter(
                            gc,
                            g,
                            filter,
                            seen_from,
                            src_key.as_deref(),
                            controller,
                            battlefield,
                        )
                    })
                    .is_positive()
                {
                    best = best.max(gc.power.unwrap_or(0));
                }
            }
            best
        }
        Value::Count(_) => {
            let mut count = 0i32;
            for g in battlefield {
                if let Some(gc) = current_chars.get(&g.id) {
                    if gc.controller == controller && gc.card_types.contains(&CardType::Creature) {
                        count += g.qty.to_i64().unwrap_or(1) as i32;
                    }
                }
            }
            count
        }
        Value::X
        | Value::EventAmount
        | Value::Property { .. }
        | Value::OtherSpellsCastThisTurn
        | Value::ColorsSpentToCast
        | Value::SpellsCastBefore
        | Value::PermanentsBuriedThisTurn
        | Value::CreaturesAttackedThisTurn
        | Value::VotesFor(_)
        | Value::CommanderProperty { .. }
        | Value::CommanderColorIdentityCount(_)
        | Value::PlayerStat { .. }
        | Value::CardsDrawnThisTurn(_)
        | Value::DieResult
        | Value::CardsInHand
        | Value::StickerStat(_)
        | Value::CreaturesBlocking { .. }
        | Value::ExcessDamage
        | Value::LifeLostThisWay
        | Value::OpponentsAttackedThisCombat
        | Value::ColorPairs(_)
        | Value::LinkedExiled(_) => 0,
        Value::TimesKicked { with } => i32::try_from(crate::game::Game::static_times_kicked(
            source,
            with.as_deref(),
            battlefield,
        ))
        .unwrap_or(i32::MAX),
        Value::ChosenAmount => battlefield
            .iter()
            .find(|g| g.id == source)
            .and_then(|g| match &g.state.chosen {
                Some(mtg_ir::ChosenValue::Amount { amount }) => Some(*amount as i32),
                _ => None,
            })
            .unwrap_or(0),
        Value::Devoured(filter) => battlefield
            .iter()
            .find(|g| g.id == source)
            .map(|g| crate::keywords::devour::count(&g.state.devoured, filter))
            .and_then(|devoured| devoured.to_i64())
            .and_then(|devoured| i32::try_from(devoured).ok())
            .unwrap_or(0),
        Value::StoredDieSum => battlefield
            .iter()
            .find(|g| g.id == source)
            .map(|g| {
                g.state
                    .stored_die_rolls
                    .iter()
                    .map(|(_, r)| *r as i32)
                    .sum()
            })
            .unwrap_or(0),
    }
}

pub fn matches_record_filter(
    rec: &ContinuousEffectRecord,
    group: &Group,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    record_filter_matches(
        rec,
        FilterSource::Object(rec.source),
        group,
        current_chars,
        battlefield,
    )
}

fn record_filter_matches(
    rec: &ContinuousEffectRecord,
    source: FilterSource,
    group: &Group,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> bool {
    match &rec.filter {
        EffectFilter::Matching(filter) => {
            if let Some(chars) = current_chars.get(&group.id) {
                let src_key = current_chars
                    .get(&source.group())
                    .and_then(|s| s.name_key());
                chars_match_filter(
                    chars,
                    group,
                    filter,
                    source,
                    src_key.as_deref(),
                    rec.controller,
                    battlefield,
                )
            } else {
                false
            }
        }
        EffectFilter::AppliedObjects => group.state.applied_effects.contains(&rec.id),
    }
}

/// How many of the `source_pile` permanents that make up the source of an effect affect one
/// object of `group`. Each permanent of a pile has its own static ability, and for one permanent
/// of that same pile the others are other permanents: two creatures with "other creatures you
/// control get +1/+1" give each other the bonus (rule 611.3a).
fn record_copies_on(
    record: &LayerRecord,
    source_pile: i32,
    group: &Group,
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    battlefield: &[Group],
) -> i32 {
    let rec = &record.rec;
    let matches = matches_record_filter(rec, group, current_chars, battlefield);
    if record.origin != RecordOrigin::StaticAbility || source_pile <= 1 {
        return i32::from(matches);
    }
    if group.id != rec.source {
        return if matches { source_pile } else { 0 };
    }
    let others = if record_filter_matches(
        rec,
        FilterSource::OtherOfPile(rec.source),
        group,
        current_chars,
        battlefield,
    ) {
        source_pile - 1
    } else {
        0
    };
    i32::from(matches) + others
}

pub(crate) fn name_filter_matches(
    filter: &Filter,
    object_name_key: Option<&str>,
    source_name_key: Option<&str>,
) -> bool {
    let (Some(object), Some(source)) = (object_name_key, source_name_key) else {
        return false;
    };
    (object == source) == matches!(filter, Filter::SameNameAsSelf)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterSource {
    Object(GroupId),
    OtherOfPile(GroupId),
}

impl FilterSource {
    pub fn group(self) -> GroupId {
        match self {
            Self::Object(id) | Self::OtherOfPile(id) => id,
        }
    }

    /// How many members of `group` match, seen from one member of the pile `source`. The pile of
    /// the source itself holds that member and the others, which "another" tells apart.
    pub(crate) fn count_in(group: &Group, source: GroupId, matches: impl Fn(Self) -> bool) -> Qty {
        let itself = matches(Self::Object(source));
        if group.id != source || group.qty <= Qty::ONE {
            return if itself { group.qty.clone() } else { Qty::ZERO };
        }
        match (itself, matches(Self::OtherOfPile(source))) {
            (true, true) => group.qty.clone(),
            (true, false) => Qty::ONE,
            (false, true) => &group.qty - &Qty::ONE,
            (false, false) => Qty::ZERO,
        }
    }
}

impl From<GroupId> for FilterSource {
    fn from(id: GroupId) -> Self {
        Self::Object(id)
    }
}

fn stacked_modification(
    modification: &ContinuousModification,
    copies: i32,
) -> Option<std::borrow::Cow<'_, ContinuousModification>> {
    use std::borrow::Cow;
    match modification {
        ContinuousModification::ModifyPt { power, toughness } if copies > 1 => {
            Some(Cow::Owned(ContinuousModification::ModifyPt {
                power: power.saturating_mul(copies),
                toughness: toughness.saturating_mul(copies),
            }))
        }
        ContinuousModification::SwitchPt if copies % 2 == 0 => None,
        _ => Some(Cow::Borrowed(modification)),
    }
}

fn value_factor(modification: &ContinuousModification, copies: i32) -> i32 {
    if matches!(modification, ContinuousModification::ModifyPtValue { .. }) {
        copies
    } else {
        1
    }
}

pub fn chars_match_filter(
    chars: &ComputedCharacteristics,
    group: &Group,
    filter: &Filter,
    source: impl Into<FilterSource>,
    source_name_key: Option<&str>,
    viewer: usize,
    battlefield: &[Group],
) -> bool {
    let source = source.into();
    let source_id = source.group();
    match filter {
        Filter::SelfRef => source == FilterSource::Object(group.id),
        Filter::Attacking => group.state.attacking.is_some(),
        Filter::Unblocked => group.state.attacking.is_some() && group.state.unblocked,
        Filter::Blocking => group.state.blocking.is_some(),
        Filter::BandedWithSource => {
            group.state.band.is_some()
                && (group.id != source_id || group.qty > Qty::ONE)
                && battlefield
                    .iter()
                    .find(|g| g.id == source_id)
                    .is_some_and(|g| g.state.band == group.state.band)
        }
        Filter::PairedWithSource => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|g| g.state.paired)
            .is_some_and(|pair| pair.with == group.id),
        Filter::ConvokedSource => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|g| g.state.convoke_mark)
            .is_some_and(|mark| group.state.convoked.contains(&mark)),
        Filter::CrewedSource => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .is_some_and(|source| crate::keywords::crew::crewed(&group.state, &source.state)),
        Filter::SaddledSource => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .is_some_and(|source| crate::keywords::saddle::saddled_it(&group.state, &source.state)),
        Filter::DealtDamageThisTurn => group.state.marked_damage > 0,
        Filter::ChosenColor => match battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref())
        {
            Some(mtg_ir::ChosenValue::Color { color: c }) => chars.colors.contains(c),
            _ => false,
        },
        Filter::ChosenName => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref()?.name_key())
            .is_some_and(|wanted| chars.name_key() == Some(wanted)),
        Filter::ChosenType => battlefield
            .iter()
            .find(|g| g.id == source_id)
            .and_then(|s| s.state.chosen.as_ref())
            .is_some_and(|c| c.is_type_of(&chars.card_types, &chars.subtypes)),
        Filter::CreatedWithSource => group.state.put_with == Some(source_id),
        Filter::HauntedBySource => group.state.haunted_by.contains(&source_id),
        Filter::AssimilatedWithSource => group.state.assimilated_with == Some(source_id),
        Filter::Stickered => !group.state.stickers.is_empty(),
        Filter::SameNameAsSelf | Filter::DifferentNameThanSelf => {
            name_filter_matches(filter, chars.name_key().as_deref(), source_name_key)
        }
        Filter::ControlledByPlayer(p) => chars.controller == *p,
        Filter::ControlledBy(player) => {
            battlefield
                .iter()
                .find(|g| g.id == source_id)
                .and_then(|s| s.state.named_player(player))
                == Some(chars.controller)
        }
        Filter::Owner(tc) => match tc {
            mtg_ir::TargetController::You => group.state.owner.0 == viewer,
            mtg_ir::TargetController::Opponent => group.state.owner.0 != viewer,
        },
        Filter::OwnedByPlayer(p) => group.state.owner.0 == *p,
        Filter::Token => matches!(group.state.kind, crate::object::ObjectKind::Token(_)),
        Filter::Commander => !group.state.commander_ids().is_empty(),
        Filter::Modified => group.state.has_counters() || chars.modified_by_attachment,
        Filter::FaceDown => group.state.face_down,
        Filter::Transformed => chars.is_transformed,
        Filter::RingBearer => {
            group.state.ring_bearer_for == Some(viewer) && chars.controller == viewer
        }
        Filter::Kicked => group.state.times_kicked() > 0,
        Filter::Suspected => group.state.suspected,
        Filter::InChosenSector => false,
        Filter::InSector(sector) => group.state.sector == Some(*sector),
        Filter::Renowned => group.state.renowned,
        Filter::Harnessed => group.state.harnessed,
        Filter::Saddled => group.state.saddled,
        Filter::CantBeBeamedUp => chars.cant_be_beamed_up,
        Filter::TougherThanPower => chars.toughness.unwrap_or(0) > chars.power.unwrap_or(0),
        Filter::HasKeyword(kind) => chars.has_keyword(*kind),
        Filter::Named(name) => chars.name.eq_ignore_ascii_case(name),
        Filter::HasAdventure | Filter::HasOmen | Filter::HasPrepareSpell => false,
        Filter::ActivatedThisTurn => group.state.activations_this_turn.values().any(|n| *n > 0),
        Filter::AttachedToSelf => {
            let src_attached = battlefield
                .iter()
                .find(|g| g.id == source_id)
                .and_then(|s| s.state.attached_to);
            src_attached == Some(group.id) || group.state.attached_to == Some(source_id)
        }
        Filter::And(parts) => parts.iter().all(|f| {
            chars_match_filter(
                chars,
                group,
                f,
                source,
                source_name_key,
                viewer,
                battlefield,
            )
        }),
        Filter::Or(parts) => parts.iter().any(|f| {
            chars_match_filter(
                chars,
                group,
                f,
                source,
                source_name_key,
                viewer,
                battlefield,
            )
        }),
        Filter::Not(inner) => !chars_match_filter(
            chars,
            group,
            inner,
            source,
            source_name_key,
            viewer,
            battlefield,
        ),
        Filter::PropertyCompare { prop, cmp, value } => {
            let wanted = match &**value {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                Value::X
                | Value::EventAmount
                | Value::TimesKicked { .. }
                | Value::Property { .. }
                | Value::Count(_)
                | Value::OtherSpellsCastThisTurn
                | Value::ColorsSpentToCast
                | Value::Devoured(_)
                | Value::SpellsCastBefore
                | Value::PermanentsBuriedThisTurn
                | Value::CreaturesAttackedThisTurn
                | Value::VotesFor(_)
                | Value::CountMatching(_)
                | Value::Sum(_, _)
                | Value::Product(_, _)
                | Value::Difference(_, _)
                | Value::GreatestPower(_)
                | Value::ChosenAmount
                | Value::LinkedExiled(_)
                | Value::PlayerStat { .. }
                | Value::CardsDrawnThisTurn(_)
                | Value::DieResult
                | Value::StoredDieSum
                | Value::CommanderProperty { .. }
                | Value::CommanderColorIdentityCount(_)
                | Value::CardsInHand
                | Value::StickerStat(_)
                | Value::CreaturesBlocking { .. }
                | Value::ExcessDamage
                | Value::LifeLostThisWay
                | Value::OpponentsAttackedThisCombat
                | Value::ColorPairs(_) => 0,
            };
            let actual = match prop {
                ObjProperty::Power => chars.power.unwrap_or(0) as i64,
                ObjProperty::Toughness => chars.toughness.unwrap_or(0) as i64,
                ObjProperty::BasePower => chars.base_power.or(chars.power).unwrap_or(0) as i64,
                ObjProperty::BaseToughness => {
                    chars.base_toughness.or(chars.toughness).unwrap_or(0) as i64
                }
                ObjProperty::ManaValue => chars.mana_value as i64,
                ObjProperty::TimesMutated => group.state.times_mutated(),
                ObjProperty::ManaSpentToCast => group.state.mana_spent_to_cast(),
                ObjProperty::Controller
                | ObjProperty::Owner
                | ObjProperty::Colors
                | ObjProperty::CardTypes
                | ObjProperty::Subtypes
                | ObjProperty::XValue => 0,
                ObjProperty::CounterCount(kind) => group
                    .state
                    .counters
                    .get(kind)
                    .and_then(|count| count.to_i64())
                    .unwrap_or(0),
            };
            cmp.compare_i64(actual, wanted)
        }
        Filter::SpellCast(_) => false,
        other => other
            .matches_static(
                &chars.card_types,
                &chars.supertypes,
                &chars.subtypes,
                &chars.colors,
                group.state.tapped,
                chars.controller == viewer,
            )
            .unwrap_or(true),
    }
}

pub fn eval_condition(
    cond: &Condition,
    controller: usize,
    source: GroupId,
    players: &PlayerFacts,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> bool {
    eval_condition_settled(
        cond,
        controller,
        source,
        players,
        battlefield,
        current_chars,
        None,
    )
}

fn controlled_matches(
    group: &Group,
    filter: &Filter,
    controller: usize,
    source: GroupId,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> Qty {
    let Some(chars) = current_chars
        .get(&group.id)
        .filter(|c| c.controller == controller)
    else {
        return Qty::ZERO;
    };
    let source_name = current_chars
        .get(&source)
        .and_then(ComputedCharacteristics::name_key);
    FilterSource::count_in(group, source, |seen_from| {
        chars_match_filter(
            chars,
            group,
            filter,
            seen_from,
            source_name.as_deref(),
            controller,
            battlefield,
        )
    })
}

/// `settled` holds the characteristics a property of an object is read from, when they are not
/// `current_chars`.
fn eval_condition_settled(
    cond: &Condition,
    controller: usize,
    source: GroupId,
    players: &PlayerFacts,
    battlefield: &[Group],
    current_chars: &HashMap<GroupId, ComputedCharacteristics>,
    settled: Option<&HashMap<GroupId, ComputedCharacteristics>>,
) -> bool {
    match cond {
        Condition::YourTurn => controller == players.active_player,
        Condition::TargetsMatch(_) => true,
        Condition::ObjectMatches { .. } => false,
        Condition::YouControl(filter) => battlefield.iter().any(|g| {
            controlled_matches(g, filter, controller, source, battlefield, current_chars)
                .is_positive()
        }),
        Condition::ControlCount { filter, cmp, count } => {
            let wanted = match count {
                Value::Fixed(q) => q.to_i64().unwrap_or(0),
                _ => 0,
            };
            let mut total = Qty::ZERO;
            for g in battlefield {
                total +=
                    &controlled_matches(g, filter, controller, source, battlefield, current_chars);
            }
            cmp.compare_i64(total.to_i64().unwrap_or(i64::MAX), wanted)
        }
        Condition::Compare { lhs, cmp, rhs } => {
            let value = |v: &Value| match v {
                Value::PlayerStat { stat, player } => player_stat_value(
                    stat,
                    player,
                    controller,
                    players,
                    battlefield,
                    current_chars,
                ),
                Value::CardsInHand => {
                    players.reads.hands.set(true);
                    players.hands.get(controller).copied().unwrap_or(0)
                }
                Value::Property {
                    of: ObjRef::Source,
                    prop,
                } => {
                    players
                        .reads
                        .properties
                        .set(players.reads.properties.get() + 1);
                    source_property(prop, source, battlefield, settled.unwrap_or(current_chars))
                }
                Value::Property {
                    of: ObjRef::AttachedTo,
                    prop,
                } => {
                    players
                        .reads
                        .properties
                        .set(players.reads.properties.get() + 1);
                    // An object that is not attached has no properties: the condition reads 0.
                    attached_object(source, battlefield).map_or(0, |attached| {
                        source_property(
                            prop,
                            attached,
                            battlefield,
                            settled.unwrap_or(current_chars),
                        )
                    })
                }
                other => i64::from(eval_val(
                    other,
                    controller,
                    source,
                    battlefield,
                    current_chars,
                )),
            };
            cmp.compare_i64(value(lhs), value(rhs))
        }
        Condition::Not(inner) => !eval_condition_settled(
            inner,
            controller,
            source,
            players,
            battlefield,
            current_chars,
            settled,
        ),
        Condition::LifeTotal { player, cmp, value } => {
            let seat = match player {
                mtg_ir::obj_ref::PlayerRef::You => Some(controller),
                _ => None,
            };
            let wanted = eval_val(value, controller, source, battlefield, current_chars) as i64;
            seat.and_then(|s| players.life.get(s))
                .is_some_and(|l| cmp.compare_i64(*l, wanted))
        }
        Condition::Solved => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.solved),
        Condition::EchoDue => false,
        Condition::AsItTriggers(inner) => eval_condition_settled(
            inner,
            controller,
            source,
            players,
            battlefield,
            current_chars,
            settled,
        ),
        Condition::Paired => battlefield
            .iter()
            .find(|g| g.id == source)
            .and_then(|g| g.state.paired)
            .is_some_and(|pair| battlefield.iter().any(|g| g.id == pair.with)),
        Condition::Attached => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.attached_to.is_some()),
        Condition::CanPair(_) => false,
        Condition::Monstrous => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.monstrous),
        Condition::All(all) => all.iter().all(|c| {
            eval_condition_settled(
                c,
                controller,
                source,
                players,
                battlefield,
                current_chars,
                settled,
            )
        }),
        Condition::ClassLevel { min } => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.class_level.max(1) >= *min),
        Condition::CounterRange { counter, min, max } => {
            let count = battlefield
                .iter()
                .find(|g| g.id == source)
                .and_then(|g| g.state.counters.get(counter))
                .and_then(|q| q.to_i64())
                .unwrap_or(0);
            count >= i64::from(*min) && max.is_none_or(|m| count <= i64::from(m))
        }
        Condition::HasCounter { target, counter } => match target {
            mtg_ir::obj_ref::ObjRef::Source => battlefield
                .iter()
                .find(|g| g.id == source)
                .and_then(|g| g.state.counters.get(counter))
                .is_some_and(|q| q.to_i64().unwrap_or(0) > 0),
            _ => false,
        },
        Condition::WasKicked { with, times } => {
            crate::game::Game::static_times_kicked(source, with.as_deref(), battlefield) >= *times
        }
        Condition::WasCastFor(keyword) => battlefield
            .iter()
            .any(|g| g.id == source && g.state.cast_for == Some(*keyword)),
        Condition::AdditionalCostPaid { .. } => false,
        Condition::AttackedThisTurn => players.attacked_this_turn.contains(&controller),
        Condition::HadToAttack => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.had_to_attack),
        Condition::AllTriggerConditionsThisTurn
        | Condition::AbilityResolvedThisTurn(_)
        | Condition::PaidAsEntered
        | Condition::CanMeldWith { .. }
        | Condition::WonClash
        | Condition::WonVote { .. } => false,
        Condition::ChoseWord(word) => battlefield
            .iter()
            .find(|g| g.id == source)
            .is_some_and(|g| g.state.chose_word(word)),
        Condition::SourceInZone(zone) => *zone == mtg_ir::zone::ZoneKind::Battlefield,
        Condition::SourceNotInZones(zones) => !zones.contains(&mtg_ir::zone::ZoneKind::Battlefield),
    }
}

/// The object `source` is attached to.
fn attached_object(source: GroupId, battlefield: &[Group]) -> Option<GroupId> {
    battlefield
        .iter()
        .find(|g| g.id == source)
        .and_then(|g| g.state.attached_to)
}

/// A property of the object whose ability is read, as the characteristics in `chars` have it.
/// The properties of other things than that are not read here (see `layers_value_unread`).
fn source_property(
    prop: &ObjProperty,
    source: GroupId,
    battlefield: &[Group],
    chars: &HashMap<GroupId, ComputedCharacteristics>,
) -> i64 {
    let Some(c) = chars.get(&source) else {
        return 0;
    };
    let state = battlefield
        .iter()
        .find(|g| g.id == source)
        .map(|g| &g.state);
    match prop {
        ObjProperty::Power => c.power.unwrap_or(0) as i64,
        ObjProperty::Toughness => c.toughness.unwrap_or(0) as i64,
        ObjProperty::BasePower => c.base_power.or(c.power).unwrap_or(0) as i64,
        ObjProperty::BaseToughness => c.base_toughness.or(c.toughness).unwrap_or(0) as i64,
        ObjProperty::ManaValue => c.mana_value as i64,
        ObjProperty::TimesMutated => state.map_or(0, |s| s.times_mutated()),
        ObjProperty::ManaSpentToCast => state.map_or(0, |s| s.mana_spent_to_cast()),
        ObjProperty::CounterCount(kind) => state
            .and_then(|s| s.counters.get(kind))
            .and_then(|q| q.to_i64())
            .unwrap_or(0),
        ObjProperty::XValue => state
            .and_then(|s| s.x_value.as_ref())
            .and_then(|q| q.to_i64())
            .unwrap_or(0),
        ObjProperty::Controller
        | ObjProperty::Owner
        | ObjProperty::Colors
        | ObjProperty::CardTypes
        | ObjProperty::Subtypes => 0,
    }
}

fn char_summary(chars: &ComputedCharacteristics, layer: Layer) -> String {
    match layer {
        Layer::Copy => {
            if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
                format!("{p}/{t}")
            } else {
                chars.name.clone()
            }
        }
        Layer::Control => format!("Seat {}", chars.controller),
        Layer::Text => chars.name.clone(),
        Layer::Type => format!("{:?}", chars.card_types),
        Layer::Color => format!("{:?}", chars.colors),
        Layer::Ability => format!("{:?}", chars.keywords),
        Layer::Pt7aCda | Layer::Pt7bSet | Layer::Pt7cModify | Layer::Pt7dSwitch => {
            if let (Some(p), Some(t)) = (chars.power, chars.toughness) {
                format!("{p}/{t}")
            } else {
                "-/-".to_string()
            }
        }
        Layer::Rules => format!(
            "cant_attack: {}, cant_block: {}",
            chars.cant_attack, chars.cant_block
        ),
    }
}

fn change_words_in_abilities(abilities: &mut [mtg_ir::Ability], from: &str, to: &str) {
    struct WordChanger<'a> {
        from: &'a str,
        to: &'a str,
        from_color: Option<mtg_ir::Color>,
        to_color: Option<mtg_ir::Color>,
    }

    impl mtg_ir::visit::VisitMut for WordChanger<'_> {
        fn visit_color(&mut self, color: &mut mtg_ir::Color) {
            if Some(*color) == self.from_color
                && let Some(new_color) = self.to_color
            {
                *color = new_color;
            }
        }

        fn visit_subtype(&mut self, subtype: &mut String) {
            if self.from_color.is_none() && subtype.eq_ignore_ascii_case(self.from) {
                *subtype = self.to.to_string();
            }
        }
    }

    let mut changer = WordChanger {
        from,
        to,
        from_color: mtg_ir::Color::from_name(from),
        to_color: mtg_ir::Color::from_name(to),
    };
    for ability in abilities {
        mtg_ir::visit::VisitMut::visit_ability(&mut changer, ability);
    }
}
