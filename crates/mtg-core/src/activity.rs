use crate::catalog::CardDef;
use crate::continuous::ComputedCharacteristics;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use mtg_ir::ability::{Ability, StaticAbility};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::trigger::Condition;
use mtg_ir::zone::ZoneKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RecordedAbilityKind {
    #[default]
    Spell,
    Activated,
    Triggered,
    Static,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AbilityKey {
    pub card_name: String,
    pub face_index: usize,
    pub ability_index: usize,
    pub kind: RecordedAbilityKind,
    pub branch: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbilityCounts {
    pub chances: u64,
    pub changes: u64,
    pub condition_true: u64,
    pub condition_false: u64,
    pub declined: u64,
}

impl AbilityCounts {
    fn merge_from(&mut self, other: &Self) {
        self.chances += other.chances;
        self.changes += other.changes;
        self.condition_true += other.condition_true;
        self.condition_false += other.condition_false;
        self.declined += other.declined;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityReportEntry {
    pub card_name: String,
    pub face_index: usize,
    pub ability_index: usize,
    pub kind: RecordedAbilityKind,
    pub branch: String,
    pub chances: u64,
    pub changes: u64,
    pub condition_true: u64,
    pub condition_false: u64,
    pub declined: u64,
}

impl ActivityReportEntry {
    fn from_pair(key: &AbilityKey, counts: &AbilityCounts) -> Self {
        Self {
            card_name: key.card_name.clone(),
            face_index: key.face_index,
            ability_index: key.ability_index,
            kind: key.kind,
            branch: key.branch.clone(),
            chances: counts.chances,
            changes: counts.changes,
            condition_true: counts.condition_true,
            condition_false: counts.condition_false,
            declined: counts.declined,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySummary {
    pub total_entries: usize,
    pub active: usize,
    pub zero_change_effects: usize,
    pub static_condition_never_true: usize,
    pub static_condition_true_no_effect: usize,
    pub never_had_a_chance: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityReport {
    pub zero_change_effects: Vec<ActivityReportEntry>,
    pub static_condition_never_true: Vec<ActivityReportEntry>,
    pub static_condition_true_no_effect: Vec<ActivityReportEntry>,
    pub never_had_a_chance: Vec<ActivityReportEntry>,
    pub active: Vec<ActivityReportEntry>,
    pub summary: ActivitySummary,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ActivityRecorder {
    pub entries: BTreeMap<AbilityKey, AbilityCounts>,
    #[serde(skip)]
    layer_epoch: u64,
    #[serde(skip)]
    rule_changed_in_epoch: HashSet<AbilityKey>,
}

impl ActivityRecorder {
    pub fn merge(&mut self, other: &Self) {
        for (key, counts) in &other.entries {
            self.entries
                .entry(key.clone())
                .or_default()
                .merge_from(counts);
        }
    }

    pub fn register_card_def(&mut self, def: &CardDef) {
        let faces: &[mtg_ir::CardFace] = if def.faces.is_empty() {
            std::slice::from_ref(&def.face)
        } else {
            &def.faces
        };
        for (face_index, face) in faces.iter().enumerate() {
            for (ability_index, ability) in face.abilities.iter().enumerate() {
                let (kind, branches) = match ability {
                    Ability::Spell(effs) => {
                        (RecordedAbilityKind::Spell, collect_effect_branches(effs))
                    }
                    Ability::Activated { effects, .. } => (
                        RecordedAbilityKind::Activated,
                        collect_effect_branches(effects),
                    ),
                    Ability::Triggered(ta) => (
                        RecordedAbilityKind::Triggered,
                        collect_effect_branches(&ta.effects),
                    ),
                    Ability::Static(_) => (RecordedAbilityKind::Static, vec!["static".to_string()]),
                    _ => continue,
                };
                for branch in branches {
                    self.entries
                        .entry(AbilityKey {
                            card_name: def.name.clone(),
                            face_index,
                            ability_index,
                            kind,
                            branch,
                        })
                        .or_default();
                }
            }
        }
    }

    pub fn ensure_key(&mut self, key: AbilityKey) -> &mut AbilityCounts {
        self.entries.entry(key).or_default()
    }

    pub fn record_chance(&mut self, key: AbilityKey) {
        self.entries.entry(key).or_default().chances += 1;
    }

    pub fn record_change(&mut self, key: AbilityKey) {
        self.entries.entry(key).or_default().changes += 1;
    }

    pub fn record_condition_true(&mut self, key: AbilityKey) {
        self.entries.entry(key).or_default().condition_true += 1;
    }

    pub fn record_condition_false(&mut self, key: AbilityKey) {
        self.entries.entry(key).or_default().condition_false += 1;
    }

    pub fn record_declined(&mut self, key: AbilityKey) {
        self.entries.entry(key).or_default().declined += 1;
    }

    pub fn begin_layer_epoch(&mut self) {
        self.layer_epoch += 1;
        self.rule_changed_in_epoch.clear();
    }

    pub fn record_static_rule_change(&mut self, key: AbilityKey) {
        if self.rule_changed_in_epoch.insert(key.clone()) {
            let entry = self.entries.entry(key).or_default();
            entry.changes += 1;
            if entry.chances < entry.changes {
                entry.chances = entry.changes;
            }
            if entry.condition_true < entry.changes {
                entry.condition_true = entry.changes;
            }
        }
    }

    pub fn report(&self) -> ActivityReport {
        let mut zero_change_effects = Vec::new();
        let mut static_condition_never_true = Vec::new();
        let mut static_condition_true_no_effect = Vec::new();
        let mut never_had_a_chance = Vec::new();
        let mut active = Vec::new();

        for (key, counts) in &self.entries {
            let entry = ActivityReportEntry::from_pair(key, counts);
            if counts.chances == 0 {
                never_had_a_chance.push(entry);
            } else if key.kind == RecordedAbilityKind::Static {
                if counts.condition_true == 0 {
                    static_condition_never_true.push(entry);
                } else if counts.changes == 0 {
                    static_condition_true_no_effect.push(entry);
                } else {
                    active.push(entry);
                }
            } else if counts.changes == 0 {
                zero_change_effects.push(entry);
            } else {
                active.push(entry);
            }
        }

        let by_chances_desc = |a: &ActivityReportEntry, b: &ActivityReportEntry| {
            b.chances
                .cmp(&a.chances)
                .then_with(|| a.card_name.cmp(&b.card_name))
                .then_with(|| a.face_index.cmp(&b.face_index))
                .then_with(|| a.ability_index.cmp(&b.ability_index))
                .then_with(|| a.branch.cmp(&b.branch))
        };

        zero_change_effects.sort_by(by_chances_desc);
        static_condition_never_true.sort_by(by_chances_desc);
        static_condition_true_no_effect.sort_by(by_chances_desc);
        active.sort_by(by_chances_desc);

        let summary = ActivitySummary {
            total_entries: self.entries.len(),
            active: active.len(),
            zero_change_effects: zero_change_effects.len(),
            static_condition_never_true: static_condition_never_true.len(),
            static_condition_true_no_effect: static_condition_true_no_effect.len(),
            never_had_a_chance: never_had_a_chance.len(),
        };

        ActivityReport {
            zero_change_effects,
            static_condition_never_true,
            static_condition_true_no_effect,
            never_had_a_chance,
            active,
            summary,
        }
    }
}

pub fn format_activity_summary(report: &ActivityReport) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let s = &report.summary;
    let _ = writeln!(out, "\n=== Ability Activity Summary ===");
    let _ = writeln!(
        out,
        "Tracked: {}  Active: {}  Zero-change effects: {}  Static cond-never-true: {}  Static cond-true-no-effect: {}  Never had a chance: {}",
        s.total_entries,
        s.active,
        s.zero_change_effects,
        s.static_condition_never_true,
        s.static_condition_true_no_effect,
        s.never_had_a_chance,
    );

    if !report.zero_change_effects.is_empty() {
        let _ = writeln!(out, "\nZero-change effects (sorted by chances):");
        for e in report.zero_change_effects.iter().take(40) {
            let _ = writeln!(
                out,
                "  {} [f{} a{} {:?} {}]: chances={}, changes=0 (cond_false={}, declined={})",
                e.card_name,
                e.face_index,
                e.ability_index,
                e.kind,
                e.branch,
                e.chances,
                e.condition_false,
                e.declined
            );
        }
        if report.zero_change_effects.len() > 40 {
            let _ = writeln!(
                out,
                "  ... and {} more (see JSON report)",
                report.zero_change_effects.len() - 40
            );
        }
    }

    if !report.static_condition_never_true.is_empty() {
        let _ = writeln!(out, "\nStatic abilities with condition never true:");
        for e in report.static_condition_never_true.iter().take(30) {
            let _ = writeln!(
                out,
                "  {} [f{} a{} static]: chances={}, cond_true=0, cond_false={}, changes=0",
                e.card_name, e.face_index, e.ability_index, e.chances, e.condition_false
            );
        }
        if report.static_condition_never_true.len() > 30 {
            let _ = writeln!(
                out,
                "  ... and {} more (see JSON report)",
                report.static_condition_never_true.len() - 30
            );
        }
    }

    if !report.static_condition_true_no_effect.is_empty() {
        let _ = writeln!(out, "\nStatic abilities with condition true but no effect:");
        for e in report.static_condition_true_no_effect.iter().take(30) {
            let _ = writeln!(
                out,
                "  {} [f{} a{} static]: chances={}, cond_true={}, changes=0",
                e.card_name, e.face_index, e.ability_index, e.chances, e.condition_true
            );
        }
        if report.static_condition_true_no_effect.len() > 30 {
            let _ = writeln!(
                out,
                "  ... and {} more (see JSON report)",
                report.static_condition_true_no_effect.len() - 30
            );
        }
    }

    if !report.never_had_a_chance.is_empty() {
        let _ = writeln!(
            out,
            "\nAbilities that never had a chance ({}):",
            report.never_had_a_chance.len()
        );
        for e in report.never_had_a_chance.iter().take(20) {
            let _ = writeln!(
                out,
                "  {} [f{} a{} {:?} {}] (cond_false={}, declined={})",
                e.card_name,
                e.face_index,
                e.ability_index,
                e.kind,
                e.branch,
                e.condition_false,
                e.declined
            );
        }
        if report.never_had_a_chance.len() > 20 {
            let _ = writeln!(
                out,
                "  ... and {} more (see JSON report)",
                report.never_had_a_chance.len() - 20
            );
        }
    }

    out
}

pub fn condition_label(cond: &Condition) -> String {
    match cond {
        Condition::Compare { lhs, .. } => match lhs {
            mtg_ir::Value::PlayerStat { stat, .. } => format!("stat_{stat:?}").to_lowercase(),
            _ => "compare".to_string(),
        },
        Condition::ControlCount { .. } => "control_count".to_string(),
        Condition::YourTurn => "your_turn".to_string(),
        Condition::YouControl(_) => "you_control".to_string(),
        Condition::TargetsMatch(_) => "targets_match".to_string(),
        Condition::ObjectMatches { .. } => "object_matches".to_string(),
        Condition::Not(inner) => format!("not({})", condition_label(inner)),
        Condition::LifeTotal { .. } => "life_total".to_string(),
        Condition::HasCounter { counter, .. } => format!("has_{counter:?}").to_lowercase(),
        Condition::WasKicked { .. } => "was_kicked".to_string(),
        Condition::WasCastFor(keyword) => format!("was_cast_for_{keyword:?}").to_lowercase(),
        Condition::AdditionalCostPaid { .. } => "additional_cost_paid".to_string(),
        Condition::AttackedThisTurn => "attacked_this_turn".to_string(),
        Condition::HadToAttack => "had_to_attack".to_string(),
        Condition::AllTriggerConditionsThisTurn => "all_trigger_conditions_this_turn".to_string(),
        Condition::AbilityResolvedThisTurn(n) => format!("ability_resolved_this_turn_{n}"),
        Condition::ChoseWord(w) => format!("chose_{}", w.to_lowercase()),
        Condition::PaidAsEntered => "paid_as_entered".to_string(),
        Condition::CounterRange { counter, min, max } => {
            let max_s = max.map_or("inf".to_string(), |m| m.to_string());
            format!("counters_{counter:?}_{min}_{max_s}").to_lowercase()
        }
        Condition::ClassLevel { min } => format!("class_level_{min}"),
        Condition::Solved => "solved".to_string(),
        Condition::CanMeldWith { .. } => "can_meld".to_string(),
        Condition::WonClash => "won_clash".to_string(),
        Condition::WonVote { choice, .. } => format!("won_vote_{choice}"),
        Condition::Monstrous => "monstrous".to_string(),
        Condition::Paired => "paired".to_string(),
        Condition::Attached => "attached".to_string(),
        Condition::CanPair(_) => "can_pair".to_string(),
        Condition::EchoDue => "echo_due".to_string(),
        Condition::AsItTriggers(inner) => condition_label(inner),
        Condition::All(parts) => parts
            .iter()
            .map(condition_label)
            .collect::<Vec<_>>()
            .join("&"),
        Condition::SourceInZone(zone) => format!("in_{zone:?}").to_lowercase(),
        Condition::SourceNotInZones(zones) => format!("not_in_{}", zones.len()),
    }
}

pub fn join_branch(stack: &[String]) -> String {
    if stack.is_empty() {
        "main".to_string()
    } else {
        stack.join("/")
    }
}

pub fn collect_effect_branches(effects: &[Effect]) -> Vec<String> {
    fn walk(effects: &[Effect], prefix: &[String], out: &mut Vec<String>) {
        let mut has_leaf = false;
        for eff in effects {
            match eff {
                Effect::SelfReplacement {
                    condition,
                    replacement,
                    replaced,
                } => {
                    let cond_name = condition_label(condition);
                    let mut base_prefix = prefix.to_vec();
                    base_prefix.push(format!("base({cond_name})"));
                    walk(std::slice::from_ref(replaced.as_ref()), &base_prefix, out);

                    let mut instead_prefix = prefix.to_vec();
                    instead_prefix.push(format!("instead({cond_name})"));
                    walk(replacement, &instead_prefix, out);
                }
                Effect::Conditional { condition, effects } => {
                    let mut if_prefix = prefix.to_vec();
                    if_prefix.push(format!("if({})", condition_label(condition)));
                    walk(effects, &if_prefix, out);
                }
                Effect::Modal(modes) => {
                    for (idx, mode) in modes.modes.iter().enumerate() {
                        let mut mode_prefix = prefix.to_vec();
                        mode_prefix.push(format!("mode({idx})"));
                        walk(&mode.effects, &mode_prefix, out);
                    }
                }
                Effect::UnlessPays {
                    effects, if_paid, ..
                } => {
                    let mut unless_prefix = prefix.to_vec();
                    unless_prefix
                        .push(if *if_paid { "if_paid" } else { "unless_paid" }.to_string());
                    walk(effects, &unless_prefix, out);
                }
                Effect::FlipCoin {
                    on_win,
                    on_lose,
                    on_heads,
                    on_tails,
                    ..
                } => {
                    for (label, sub) in [
                        ("coin(win)", on_win.as_slice()),
                        ("coin(lose)", on_lose.as_slice()),
                        ("coin(heads)", on_heads.as_slice()),
                        ("coin(tails)", on_tails.as_slice()),
                    ] {
                        if !sub.is_empty() {
                            let mut sub_prefix = prefix.to_vec();
                            sub_prefix.push(label.to_string());
                            walk(sub, &sub_prefix, out);
                        }
                    }
                }
                Effect::RollDie {
                    results_table,
                    effects,
                    on_doubles,
                    ..
                } => {
                    for row in results_table {
                        if !row.effects.is_empty() {
                            let max_s = row.max.map_or("+".to_string(), |m| format!("-{m}"));
                            let mut sub_prefix = prefix.to_vec();
                            sub_prefix.push(format!("die({}{max_s})", row.min));
                            walk(&row.effects, &sub_prefix, out);
                        }
                    }
                    if !effects.is_empty() {
                        let mut sub_prefix = prefix.to_vec();
                        sub_prefix.push("die(effects)".to_string());
                        walk(effects, &sub_prefix, out);
                    }
                    if !on_doubles.is_empty() {
                        let mut sub_prefix = prefix.to_vec();
                        sub_prefix.push("die(doubles)".to_string());
                        walk(on_doubles, &sub_prefix, out);
                    }
                }
                _ => {
                    has_leaf = true;
                }
            }
        }
        if has_leaf || effects.is_empty() {
            let label = join_branch(prefix);
            if !out.contains(&label) {
                out.push(label);
            }
        }
    }

    let mut out = Vec::new();
    walk(effects, &[], &mut out);
    if out.is_empty() {
        out.push("main".to_string());
    }
    out
}

fn is_self_cast_or_stack_only(sa: &StaticAbility) -> bool {
    if sa.modifications.is_empty() || sa.replacement.is_some() {
        return false;
    }
    sa.modifications.iter().all(|m| match m {
        ContinuousModification::CastableFromGraveyard
        | ContinuousModification::CastableFromGraveyardFor(_)
        | ContinuousModification::CastOnlyDuring(_)
        | ContinuousModification::ChooseColorBeforeGame => true,
        ContinuousModification::CantBeCountered
        | ContinuousModification::CantBeCopied
        | ContinuousModification::CastAsThoughFlash
        | ContinuousModification::CostReduction(_)
        | ContinuousModification::KeywordCostChange { .. }
        | ContinuousModification::ActivateAgain { .. }
        | ContinuousModification::CostIncrease(_)
        | ContinuousModification::CostReductionGeneric(_) => sa.filter == mtg_ir::Filter::SelfRef,
        _ => false,
    })
}

fn filter_requires_attachment(filter: &mtg_ir::Filter) -> bool {
    match filter {
        mtg_ir::Filter::AttachedToSelf => true,
        mtg_ir::Filter::And(parts) => parts.iter().any(filter_requires_attachment),
        _ => false,
    }
}

fn filter_requires_chosen(filter: &mtg_ir::Filter) -> bool {
    match filter {
        mtg_ir::Filter::ChosenColor | mtg_ir::Filter::ChosenName | mtg_ir::Filter::ChosenType => {
            true
        }
        mtg_ir::Filter::ControlledBy(p) => {
            matches!(
                **p,
                mtg_ir::PlayerRef::Chosen | mtg_ir::PlayerRef::Enchanted
            )
        }
        mtg_ir::Filter::And(parts) => parts.iter().any(filter_requires_chosen),
        _ => false,
    }
}

pub fn static_zone_condition(sa: &StaticAbility, zone: ZoneKind) -> Option<Vec<&Condition>> {
    if sa.condition.is_none() && is_self_cast_or_stack_only(sa) {
        if sa.modifications.iter().any(|m| {
            matches!(
                m,
                ContinuousModification::CastableFromGraveyard
                    | ContinuousModification::CastableFromGraveyardFor(_)
            )
        }) && zone == ZoneKind::Graveyard
        {
            return Some(Vec::new());
        }
        return None;
    }
    match sa.condition.as_ref() {
        None => (zone == ZoneKind::Battlefield).then(Vec::new),
        Some(Condition::SourceInZone(z)) => (*z == zone).then(Vec::new),
        Some(Condition::SourceNotInZones(excluded)) => (!excluded.contains(&zone)).then(Vec::new),
        Some(Condition::All(parts)) => {
            let mut has_zone_spec = false;
            let mut rest = Vec::new();
            for p in parts {
                match p {
                    Condition::SourceInZone(z) => {
                        has_zone_spec = true;
                        if *z != zone {
                            return None;
                        }
                    }
                    Condition::SourceNotInZones(excluded) => {
                        has_zone_spec = true;
                        if excluded.contains(&zone) {
                            return None;
                        }
                    }
                    other => rest.push(other),
                }
            }
            if has_zone_spec || (zone == ZoneKind::Battlefield && !is_self_cast_or_stack_only(sa)) {
                Some(rest)
            } else {
                None
            }
        }
        Some(other) => {
            (zone == ZoneKind::Battlefield && !is_self_cast_or_stack_only(sa)).then(|| vec![other])
        }
    }
}

pub fn static_functions_in_zone(sa: &StaticAbility, zone: ZoneKind) -> bool {
    static_zone_condition(sa, zone).is_some()
}

#[derive(Clone, Debug)]
pub struct PendingStepSnap {
    pub branch: String,
    pub snap: StateFingerprint,
    pub declined: bool,
}

#[derive(Clone, Debug)]
pub struct ActiveResolutionTracker {
    pub card_name: String,
    pub face_index: usize,
    pub ability_index: usize,
    pub kind: RecordedAbilityKind,
    pub branches_counted_chance: HashSet<String>,
    pub branches_counted_change: HashSet<String>,
    pub pending_step: Option<PendingStepSnap>,
}

impl ActiveResolutionTracker {
    pub fn key(&self, branch: &str) -> AbilityKey {
        AbilityKey {
            card_name: self.card_name.clone(),
            face_index: self.face_index,
            ability_index: self.ability_index,
            kind: self.kind,
            branch: branch.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct LayerActivity {
    pub changed_indexed: HashSet<(GroupId, usize)>,
    pub changed_unindexed: Vec<(GroupId, ContinuousModification)>,
}

impl LayerActivity {
    pub fn record_change(
        &mut self,
        source: GroupId,
        ability_index: Option<usize>,
        modification: &ContinuousModification,
    ) {
        if let Some(idx) = ability_index {
            self.changed_indexed.insert((source, idx));
        } else {
            self.changed_unindexed.push((source, modification.clone()));
        }
    }

    pub fn did_change(&self, source: GroupId, ability_index: usize, sa: &StaticAbility) -> bool {
        if self.changed_indexed.contains(&(source, ability_index)) {
            return true;
        }
        self.changed_unindexed.iter().any(|(src, m)| {
            *src == source
                && (sa.modifications.contains(m)
                    || (sa
                        .modifications
                        .contains(&ContinuousModification::FullTextOfTopGraveyardCreature)
                        && matches!(
                            m,
                            ContinuousModification::SetName(_)
                                | ContinuousModification::ReplaceRulesText(_)
                                | ContinuousModification::SetColors(_)
                                | ContinuousModification::SetPt { .. }
                        ))
                    || (matches!(m, ContinuousModification::ChangeController(_))
                        && sa
                            .modifications
                            .iter()
                            .any(|sm| matches!(sm, ContinuousModification::ChangeController(_))))
                    || (matches!(m, ContinuousModification::Copy { .. })
                        && sa
                            .modifications
                            .contains(&ContinuousModification::CopyChosenObject)))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharsFingerprint(u64, u64);

impl CharsFingerprint {
    pub fn of(c: &ComputedCharacteristics) -> Self {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        let mut f = FnvHasher(0xcbf2_9ce4_8422_2325);
        c.name.hash(&mut s);
        c.name.hash(&mut f);
        c.card_types.hash(&mut s);
        c.card_types.hash(&mut f);
        c.supertypes.hash(&mut s);
        c.supertypes.hash(&mut f);
        c.subtypes.hash(&mut s);
        c.subtypes.hash(&mut f);
        c.colors.hash(&mut s);
        c.colors.hash(&mut f);
        c.controller.hash(&mut s);
        c.controller.hash(&mut f);
        c.keywords.hash(&mut s);
        c.keywords.hash(&mut f);
        c.abilities.len().hash(&mut s);
        c.abilities.len().hash(&mut f);
        for ab in &c.abilities {
            ab.ability.hash(&mut s);
            ab.ability.hash(&mut f);
            ab.copies.hash(&mut s);
            ab.copies.hash(&mut f);
        }
        c.power.hash(&mut s);
        c.power.hash(&mut f);
        c.toughness.hash(&mut s);
        c.toughness.hash(&mut f);
        c.base_power.hash(&mut s);
        c.base_power.hash(&mut f);
        c.base_toughness.hash(&mut s);
        c.base_toughness.hash(&mut f);
        c.mana_value.hash(&mut s);
        c.mana_value.hash(&mut f);
        c.cant_attack.hash(&mut s);
        c.cant_attack.hash(&mut f);
        c.cant_attack_alone.hash(&mut s);
        c.cant_attack_alone.hash(&mut f);
        c.cant_attack_players.hash(&mut s);
        c.cant_attack_players.hash(&mut f);
        c.cant_block.hash(&mut s);
        c.cant_block.hash(&mut f);
        c.cant_be_blocked.hash(&mut s);
        c.cant_be_blocked.hash(&mut f);
        c.as_though_without.hash(&mut s);
        c.as_though_without.hash(&mut f);
        c.cant_be_blocked_by_more_than_one.hash(&mut s);
        c.cant_be_blocked_by_more_than_one.hash(&mut f);
        c.doesnt_untap.hash(&mut s);
        c.doesnt_untap.hash(&mut f);
        c.lost_all_abilities.hash(&mut s);
        c.lost_all_abilities.hash(&mut f);
        c.extra_land_plays.hash(&mut s);
        c.extra_land_plays.hash(&mut f);
        c.attack_tax_players.hash(&mut s);
        c.attack_tax_players.hash(&mut f);
        c.attack_tax_walkers.hash(&mut s);
        c.attack_tax_walkers.hash(&mut f);
        c.block_tax.hash(&mut s);
        c.block_tax.hash(&mut f);
        c.blocks_each_combat_if_able.hash(&mut s);
        c.blocks_each_combat_if_able.hash(&mut f);
        c.must_block.hash(&mut s);
        c.must_block.hash(&mut f);
        c.cant_have.hash(&mut s);
        c.cant_have.hash(&mut f);
        c.attacks_each_combat_if_able.hash(&mut s);
        c.attacks_each_combat_if_able.hash(&mut f);
        c.all_creature_names.hash(&mut s);
        c.all_creature_names.hash(&mut f);
        Self(s.finish(), f.finish())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateFingerprint(u64, u64);

struct FnvHasher(u64);

impl Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

impl StateFingerprint {
    pub fn capture(game: &Game) -> Self {
        let mut s = std::collections::hash_map::DefaultHasher::new();
        let mut f = FnvHasher(0xcbf2_9ce4_8422_2325);
        macro_rules! feed {
            ($val:expr) => {{
                ($val).hash(&mut s);
                ($val).hash(&mut f);
            }};
        }

        feed!(game.phase);
        feed!(game.step);
        feed!(game.day_night);
        feed!(game.monarch);
        feed!(game.initiative);
        feed!(game.pending_restart.is_some());
        feed!(game.pending_player_control);
        feed!(game.next_spell_effects);
        feed!(game.pending_combat_entries.len());
        feed!(game.pending_arrangements.len());
        feed!(game.pending_retarget);
        feed!(game.queued_retargets);
        feed!(game.pending_retarget_one);
        feed!(game.shield_targets.len());
        feed!(game.turn_up_choices);
        feed!(game.blocked_attackers.len());
        feed!(game.ignored_statics.len());
        feed!(game.replacement_exiles.len());
        feed!(game.enter_queue.len());
        feed!(game.delayed_triggers.len());
        feed!(game.granted_triggers.len());
        feed!(game.pending_triggers.len());
        feed!(game.turn_plan.extra_turns.len());
        feed!(game.turn_plan.turn_order_from);
        feed!(game.turn_plan.skips.len());
        feed!(game.turn_plan.added.len());
        feed!(game.turn_plan.detours.len());
        feed!(game.turn_plan.upkeep_ended);
        feed!(game.turn_plan.main_phases);

        feed!(game.continuous_effects.len());
        for rec in &game.continuous_effects {
            feed!(rec.id.0);
            feed!(rec.source.0);
            feed!(rec.controller);
            feed!(rec.duration);
        }

        feed!(game.replacement_effects.len());
        for rec in &game.replacement_effects {
            feed!(rec.source.0);
            feed!(rec.controller);
            feed!(rec.duration);
            feed!(rec.remaining_shield);
        }

        feed!(game.players.len());
        for p in &game.players {
            feed!(p.life);
            feed!(p.mana_pool.white);
            feed!(p.mana_pool.blue);
            feed!(p.mana_pool.black);
            feed!(p.mana_pool.red);
            feed!(p.mana_pool.green);
            feed!(p.mana_pool.colorless);
            feed!(p.mana_pool.snow);
            feed!(p.mana_pool.lasting_red);
            feed!(p.mana_pool.restricted.len());
            for r in &p.mana_pool.restricted {
                feed!(r.color);
                feed!(r.qty);
            }
            for g in p.library.iter_top_to_bottom() {
                feed!(g.id.0);
                feed!(g.qty);
            }
            feed!(p.hand.groups.len());
            for g in &p.hand.groups {
                feed!(g.id.0);
                feed!(g.qty);
            }
            for g in p.graveyard.iter_top_to_bottom() {
                feed!(g.id.0);
                feed!(g.qty);
            }
            feed!(p.lost);
            feed!(p.drew_from_empty);
            feed!(p.casts_no_more_spells);
            feed!(p.citys_blessing);
            feed!(p.enduring_story);
            feed!(p.won_game);
            feed!(p.spells_cast_this_turn);
            feed!(p.cards_drawn_this_turn);
            feed!(p.dungeons_outside);
            feed!(p.dungeons_completed);
            feed!(p.tally.descended);
            feed!(p.tally.dilemmas);
            feed!(p.tally.crimes);
            feed!(p.tally.exhaust_abilities);
            feed!(p.tally.nonland_left_or_warped);
            feed!(p.tally.freerunning);
            feed!(p.tally.spell_mana);
            feed!(p.tally.damage_taken);
            feed!(p.tally.life_lost);
            feed!(p.tally.types_that_damaged_a_player);
            feed!(p.speed);
            feed!(p.counters);
            feed!(p.sideboard.len());
            feed!(p.sticker_sheet.len());
            feed!(p.circled);
            feed!(p.revealed_opening_cards);
            feed!(p.revealed_draw_cards);
        }

        feed!(game.battlefield.groups.len());
        for g in &game.battlefield.groups {
            feed!(g.id.0);
            feed!(g.qty);
            feed!(g.state.owner.0);
            feed!(g.state.controller.0);
            feed!(g.state.tapped);
            feed!(g.state.summoning_sick);
            feed!(g.state.marked_damage);
            feed!(g.state.counters);
            feed!(g.state.attached_to);
            feed!(g.state.paired);
            feed!(g.state.face_down);
            feed!(g.state.current_face);
            feed!(g.state.applied_effects);
            feed!(g.state.chosen);
            feed!(g.state.chosen_copy.is_some());
            feed!(g.state.solved);
            feed!(g.state.saddled);
            feed!(g.state.only_once_used);
            feed!(g.state.entered_this_turn);
            feed!(g.state.class_level);
            feed!(g.state.room);
            feed!(g.state.prepared);
            feed!(g.state.attacking);
            feed!(g.state.band);
            feed!(g.state.blocking);
            feed!(g.state.had_to_attack);
            feed!(g.state.echo_upkeep);
            feed!(g.state.stickers.len());
            feed!(g.state.stored_die_rolls);
            feed!(g.state.noted_card);
            feed!(g.state.merged.len());
            match &g.state.kind {
                ObjectKind::Card(cid) => feed!(cid),
                ObjectKind::Token(td) => {
                    feed!(td.name);
                    feed!(td.power);
                    feed!(td.toughness);
                }
                ObjectKind::Ability(_) => {}
            }
        }

        for g in game.stack.iter_top_to_bottom() {
            feed!(g.id.0);
            feed!(g.qty);
            feed!(g.state.targets);
            feed!(g.state.applied_effects);
            feed!(g.state.controller.0);
            feed!(g.state.x_value);
            feed!(g.state.chosen_modes);
        }

        feed!(game.exile.groups.len());
        for g in &game.exile.groups {
            feed!(g.id.0);
            feed!(g.qty);
            feed!(g.state.face_down);
            feed!(g.state.exiled_with);
        }

        feed!(game.command.groups.len());
        for g in &game.command.groups {
            feed!(g.id.0);
            feed!(g.qty);
            feed!(g.state.room);
        }

        Self(s.finish(), f.finish())
    }
}

impl Game {
    pub fn enable_activity_recording(&mut self) {
        self.activity = Some(Box::new(std::cell::RefCell::new(
            ActivityRecorder::default(),
        )));
    }

    pub fn take_activity_recorder(&mut self) -> Option<ActivityRecorder> {
        self.activity.take().map(|b| b.into_inner())
    }

    pub(crate) fn ability_identity_for_group(
        &self,
        group: &crate::object::Group,
        ability_index: usize,
    ) -> Option<AbilityKey> {
        let ObjectKind::Card(ref card_id) = group.state.kind else {
            return None;
        };
        let def = self.catalog.peek(card_id)?;
        let face_index = def.active_face_index(&group.state);
        let face = def.faces.get(face_index).unwrap_or(&def.face);
        if ability_index >= face.abilities.len() {
            return None;
        }
        Some(AbilityKey {
            card_name: def.name.clone(),
            face_index,
            ability_index,
            kind: RecordedAbilityKind::Static,
            branch: "static".to_string(),
        })
    }

    pub(crate) fn record_static_rule_hit_by_group(&self, source: GroupId, ability_index: usize) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let group = self
            .battlefield
            .find(source)
            .or_else(|| self.exile.find(source))
            .or_else(|| self.command.find(source))
            .or_else(|| {
                self.players
                    .iter()
                    .find_map(|p| p.graveyard.find(source).or_else(|| p.hand.find(source)))
            });
        let Some(group) = group else {
            return;
        };
        let Some(key) = self.ability_identity_for_group(group, ability_index) else {
            return;
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_static_rule_change(key);
        }
    }

    pub(crate) fn record_static_rule_hit_by_state(
        &self,
        state: &crate::object::ObjectState,
        ability_index: usize,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let ObjectKind::Card(ref card_id) = state.kind else {
            return;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return;
        };
        let face_index = def.active_face_index(state);
        let key = AbilityKey {
            card_name: def.name.clone(),
            face_index,
            ability_index,
            kind: RecordedAbilityKind::Static,
            branch: "static".to_string(),
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_static_rule_change(key);
        }
    }

    pub(crate) fn record_layer_activity(
        &self,
        layer_act: &LayerActivity,
        all_chars: &std::collections::HashMap<GroupId, ComputedCharacteristics>,
        facts: &crate::layers::PlayerFacts<'_>,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let Ok(mut rec) = cell.try_borrow_mut() else {
            return;
        };
        rec.begin_layer_epoch();

        let empty_chars = std::collections::HashMap::new();
        let mut check_zone = |group: &crate::object::Group, zone: ZoneKind, default_ctrl: usize| {
            let ObjectKind::Card(ref card_id) = group.state.kind else {
                return;
            };
            let Some(def) = self.catalog.peek(card_id) else {
                return;
            };
            let face_index = def.active_face_index(&group.state);
            let face = def.faces.get(face_index).unwrap_or(&def.face);
            let ctrl = all_chars
                .get(&group.id)
                .map_or(default_ctrl, |c| c.controller);
            let chars_map = if all_chars.is_empty() {
                &empty_chars
            } else {
                all_chars
            };
            for (ability_index, ab) in face.abilities.iter().enumerate() {
                let Ability::Static(sa) = ab else {
                    continue;
                };
                if sa.modifications.is_empty() && sa.replacement.is_some() {
                    continue;
                }
                if filter_requires_attachment(&sa.filter)
                    && group.state.attached_to.is_none()
                    && !self
                        .battlefield
                        .groups
                        .iter()
                        .any(|o| o.state.attached_to == Some(group.id))
                {
                    continue;
                }
                if filter_requires_chosen(&sa.filter) && group.state.chosen.is_none() {
                    continue;
                }
                let Some(rest_conds) = static_zone_condition(sa, zone) else {
                    continue;
                };
                let cond_holds = rest_conds.iter().all(|c| {
                    crate::layers::eval_condition(
                        c,
                        ctrl,
                        group.id,
                        facts,
                        &self.battlefield.groups,
                        chars_map,
                    )
                });
                let key = AbilityKey {
                    card_name: def.name.clone(),
                    face_index,
                    ability_index,
                    kind: RecordedAbilityKind::Static,
                    branch: "static".to_string(),
                };
                rec.record_chance(key.clone());
                if cond_holds {
                    rec.record_condition_true(key.clone());
                    if layer_act.did_change(group.id, ability_index, sa) {
                        rec.record_change(key);
                    }
                } else {
                    rec.record_condition_false(key);
                }
            }
        };

        for group in &self.battlefield.groups {
            check_zone(group, ZoneKind::Battlefield, group.state.controller.0);
        }
        for p in &self.players {
            for group in p.graveyard.iter_top_to_bottom() {
                check_zone(group, ZoneKind::Graveyard, p.seat);
            }
            for group in &p.hand.groups {
                if !group.state.face_down {
                    check_zone(group, ZoneKind::Hand, p.seat);
                }
            }
        }
        for group in &self.exile.groups {
            if !group.state.face_down {
                check_zone(group, ZoneKind::Exile, group.state.owner.0);
            }
        }
        for group in &self.command.groups {
            if matches!(group.state.kind, ObjectKind::Card(_)) {
                check_zone(group, ZoneKind::Command, group.state.owner.0);
            }
        }
    }

    pub(crate) fn make_ability_tracker(
        &self,
        card_id: &str,
        state: Option<&crate::object::ObjectState>,
        ability_index: usize,
        kind: RecordedAbilityKind,
    ) -> Option<Box<ActiveResolutionTracker>> {
        let def = self.catalog.peek(card_id)?;
        let face_index = state.map_or(0, |s| def.active_face_index(s));
        let face = def.faces.get(face_index).unwrap_or(&def.face);
        if ability_index >= face.abilities.len() {
            return None;
        }
        Some(Box::new(ActiveResolutionTracker {
            card_name: def.name.clone(),
            face_index,
            ability_index,
            kind,
            branches_counted_chance: HashSet::new(),
            branches_counted_change: HashSet::new(),
            pending_step: None,
        }))
    }

    pub(crate) fn record_tracker_branch_chance(
        &self,
        tracker: Option<&mut ActiveResolutionTracker>,
        branch: &str,
    ) {
        let (Some(cell), Some(tracker)) = (&self.activity, tracker) else {
            return;
        };
        if tracker.branches_counted_chance.insert(branch.to_string())
            && let Ok(mut rec) = cell.try_borrow_mut()
        {
            rec.record_chance(tracker.key(branch));
        }
    }

    pub(crate) fn record_tracker_branch_change(
        &self,
        tracker: Option<&mut ActiveResolutionTracker>,
        branch: &str,
    ) {
        let (Some(cell), Some(tracker)) = (&self.activity, tracker) else {
            return;
        };
        if tracker.branches_counted_change.insert(branch.to_string())
            && let Ok(mut rec) = cell.try_borrow_mut()
        {
            rec.record_change(tracker.key(branch));
        }
    }

    pub(crate) fn record_tracker_condition_true(
        &self,
        tracker: Option<&ActiveResolutionTracker>,
        branch: &str,
    ) {
        let (Some(cell), Some(tracker)) = (&self.activity, tracker) else {
            return;
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_condition_true(tracker.key(branch));
        }
    }

    pub(crate) fn record_tracker_condition_false(
        &self,
        tracker: Option<&ActiveResolutionTracker>,
        branch: &str,
    ) {
        let (Some(cell), Some(tracker)) = (&self.activity, tracker) else {
            return;
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_condition_false(tracker.key(branch));
        }
    }

    pub(crate) fn record_tracker_declined(
        &self,
        tracker: Option<&ActiveResolutionTracker>,
        branch: &str,
    ) {
        let (Some(cell), Some(tracker)) = (&self.activity, tracker) else {
            return;
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_declined(tracker.key(branch));
        }
    }

    pub(crate) fn record_resolution_condition_false(
        &self,
        card_id: &str,
        state: Option<&crate::object::ObjectState>,
        ability_index: usize,
        kind: RecordedAbilityKind,
        branch: &str,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return;
        };
        let face_index = state.map_or(0, |s| def.active_face_index(s));
        let face = def.faces.get(face_index).unwrap_or(&def.face);
        if ability_index >= face.abilities.len() {
            return;
        }
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_condition_false(AbilityKey {
                card_name: def.name.clone(),
                face_index,
                ability_index,
                kind,
                branch: branch.to_string(),
            });
        }
    }

    pub(crate) fn record_resolution_declined(
        &self,
        card_id: &str,
        state: Option<&crate::object::ObjectState>,
        ability_index: usize,
        kind: RecordedAbilityKind,
        branch: &str,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return;
        };
        let face_index = state.map_or(0, |s| def.active_face_index(s));
        let face = def.faces.get(face_index).unwrap_or(&def.face);
        if ability_index >= face.abilities.len() {
            return;
        }
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_declined(AbilityKey {
                card_name: def.name.clone(),
                face_index,
                ability_index,
                kind,
                branch: branch.to_string(),
            });
        }
    }

    pub(crate) fn finish_pending_activity_step(
        &self,
        context: &mut crate::resolution::ResolutionContext,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let Some(ref mut tracker) = context.activity_tracker else {
            return;
        };
        let Some(step) = tracker.pending_step.take() else {
            return;
        };
        let changed = StateFingerprint::capture(self) != step.snap;
        if changed {
            if tracker.branches_counted_change.insert(step.branch.clone())
                && let Ok(mut rec) = cell.try_borrow_mut()
            {
                rec.record_change(tracker.key(&step.branch));
            }
        } else if step.declined
            && let Ok(mut rec) = cell.try_borrow_mut()
        {
            let key = tracker.key(&step.branch);
            let entry = rec.ensure_key(key);
            entry.chances = entry.chances.saturating_sub(1);
            entry.declined += 1;
        }
    }

    pub(crate) fn record_mana_activation(
        &self,
        state: &crate::object::ObjectState,
        ability_index: usize,
        changed: bool,
    ) {
        let Some(ref cell) = self.activity else {
            return;
        };
        let ObjectKind::Card(ref card_id) = state.kind else {
            return;
        };
        let Some(def) = self.catalog.peek(card_id) else {
            return;
        };
        let face_index = def.active_face_index(state);
        let face = def.faces.get(face_index).unwrap_or(&def.face);
        if ability_index >= face.abilities.len() {
            return;
        }
        let key = AbilityKey {
            card_name: def.name.clone(),
            face_index,
            ability_index,
            kind: RecordedAbilityKind::Activated,
            branch: "main".to_string(),
        };
        if let Ok(mut rec) = cell.try_borrow_mut() {
            rec.record_chance(key.clone());
            if changed {
                rec.record_change(key);
            }
        }
    }
}

pub(crate) fn is_branching_effect(eff: &Effect) -> bool {
    match eff {
        Effect::SelfReplacement { .. }
        | Effect::Conditional { .. }
        | Effect::Modal(_)
        | Effect::UnlessPays { .. } => true,
        Effect::FlipCoin {
            on_win,
            on_lose,
            on_heads,
            on_tails,
            ..
        } => {
            !on_win.is_empty()
                || !on_lose.is_empty()
                || !on_heads.is_empty()
                || !on_tails.is_empty()
        }
        Effect::RollDie {
            results_table,
            effects,
            on_doubles,
            ..
        } => {
            !effects.is_empty()
                || !on_doubles.is_empty()
                || results_table.iter().any(|r| !r.effects.is_empty())
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CardCatalog, CardDef, SimpleCatalog};
    use crate::decision::{Decision, DecisionRequest};
    use crate::object::{ObjectState, PlayerId, TargetChoice};
    use crate::qty::Qty;
    use crate::replay::{FormatConfig, SeatDeck};
    use std::sync::Arc;

    fn make_game_with_cards(defs: Vec<CardDef>) -> (Game, Arc<SimpleCatalog>) {
        mtg_text::registry::register_type_line("Basic Land - Plains");
        mtg_text::registry::register_type_line("Creature - Bear");
        let plains = CardDef::from_face(
            "plains",
            mtg_text::parse_card(
                "Plains",
                None,
                "Basic Land - Plains",
                Some("{T}: Add {W}."),
                None,
                None,
                None,
                None,
            )
            .expect("parse Plains"),
        );
        let bear = CardDef::from_face(
            "bear",
            mtg_text::parse_card(
                "Test Bear",
                Some("{1}{G}"),
                "Creature - Bear",
                None,
                Some("2"),
                Some("2"),
                None,
                None,
            )
            .expect("parse Bear"),
        );
        let mut catalog = SimpleCatalog::new();
        catalog.add(plains);
        catalog.add(bear);
        for d in defs {
            catalog.add(d);
        }
        let catalog = Arc::new(catalog);
        let deck = vec!["plains".to_string(); 20];
        let mut game = Game::new(
            FormatConfig::default(),
            SeatDeck::from_mains(vec![deck.clone(), deck]),
            7,
            Arc::clone(&catalog) as Arc<dyn CardCatalog>,
        )
        .expect("game");
        loop {
            match game.advance() {
                DecisionRequest::Mulligan { .. } => {
                    game.submit(Decision::Keep).expect("keep");
                }
                DecisionRequest::Priority { .. } | DecisionRequest::GameOver(_) => break,
                other => panic!("unexpected setup request: {other:?}"),
            }
        }
        (game, catalog)
    }

    #[test]
    fn activity_recording_is_off_by_default() {
        let (game, _) = make_game_with_cards(Vec::new());
        assert!(game.activity.is_none());
    }

    #[test]
    fn modal_conditional_and_optional_branches_are_distinguished() {
        mtg_text::registry::register_type_line("Creature - Bear");
        let dual = CardDef::from_face(
            "dual-choice",
            mtg_text::parse_card(
                "Test Dual Choice",
                Some("{1}{U}"),
                "Sorcery",
                Some("Choose one —\n• Draw a card.\n• You gain 3 life."),
                None,
                None,
                None,
                None,
            )
            .expect("parse modal"),
        );
        let cond_draw = CardDef::from_face(
            "cond-draw",
            mtg_text::parse_card(
                "Test Conditional Draw",
                Some("{U}"),
                "Sorcery",
                Some("If you control a Bear, draw a card."),
                None,
                None,
                None,
                None,
            )
            .expect("parse cond"),
        );
        let opt_bear = CardDef::from_face(
            "opt-bear",
            mtg_text::parse_card(
                "Test Optional Bear",
                Some("{1}{G}"),
                "Creature - Bear",
                Some("When this creature enters, you may mill three cards and gain 3 life."),
                Some("2"),
                Some("2"),
                None,
                None,
            )
            .expect("parse optional bear"),
        );
        let (mut game, catalog) =
            make_game_with_cards(vec![dual.clone(), cond_draw.clone(), opt_bear.clone()]);
        game.enable_activity_recording();
        game.pending_request = None;

        let dual_gid = game.gen_group_id();
        let mut dual_state = ObjectState::new_card("dual-choice", PlayerId(0));
        dual_state.chosen_modes = vec![0];
        game.stack
            .push_top(crate::object::Group::new(dual_gid, Qty::ONE, dual_state));
        game.resolve_top_of_stack();

        let cond_gid = game.gen_group_id();
        game.stack.push_top(crate::object::Group::new(
            cond_gid,
            Qty::ONE,
            ObjectState::new_card("cond-draw", PlayerId(0)),
        ));
        game.resolve_top_of_stack();

        let opt_gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("opt-bear", PlayerId(0)),
            Qty::ONE,
            crate::zone::PilePin::Unpinned,
            opt_gid,
        );
        game.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::ZoneChange {
                object: opt_gid,
                from: crate::zone::ZoneId::Stack,
                to: crate::zone::ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
        game.collect_triggers();
        let req = game.process_pending_triggers_apnap();
        assert!(req.is_none());
        loop {
            match game.advance() {
                DecisionRequest::Priority { .. } => {
                    game.submit(Decision::PassPriority).expect("pass");
                }
                DecisionRequest::ChooseOptional { .. } => {
                    game.submit(Decision::ChooseOptional { accept: false })
                        .expect("decline");
                    break;
                }
                other => panic!("expected ChooseOptional, got {other:?}"),
            }
        }

        let mut rec = game.take_activity_recorder().expect("recorder");
        for def in catalog.all_cards() {
            rec.register_card_def(def);
        }
        let report = rec.report();

        assert!(
            report.zero_change_effects.is_empty(),
            "declined optional and unmet conditional must not be flagged as zero-change bugs: {:?}",
            report.zero_change_effects
        );
        assert!(report.active.iter().any(|e| {
            e.card_name == "Test Dual Choice" && e.branch == "mode(0)" && e.changes == 1
        }));
        assert!(report.never_had_a_chance.iter().any(|e| {
            e.card_name == "Test Dual Choice" && e.branch == "mode(1)" && e.chances == 0
        }));
        assert!(report.never_had_a_chance.iter().any(|e| {
            e.card_name == "Test Conditional Draw"
                && e.branch.starts_with("if(")
                && e.condition_false == 1
                && e.chances == 0
        }));
        assert!(
            report.never_had_a_chance.iter().any(|e| {
                e.card_name == "Test Optional Bear" && e.declined == 1 && e.chances == 0
            })
        );
    }

    #[test]
    fn a_graveyard_static_ability_is_active() {
        mtg_text::registry::register_type_line("Land");
        let gy_stone = CardDef::from_face(
            "gy-stone",
            mtg_text::parse_card(
                "Test Graveyard Mana Stone",
                None,
                "Land",
                Some(
                    "As long as this card is in your graveyard, lands you control have \"{T}: Add {G} or {W}.\"",
                ),
                None,
                None,
                None,
                None,
            )
            .expect("parse gy stone"),
        );
        let (mut game, _) = make_game_with_cards(vec![gy_stone.clone()]);
        game.enable_activity_recording();

        let p_gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("plains", PlayerId(0)),
            Qty::ONE,
            crate::zone::PilePin::Unpinned,
            p_gid,
        );
        let gy_gid = game.gen_group_id();
        game.players[0]
            .graveyard
            .push_top(crate::object::Group::new(
                gy_gid,
                Qty::ONE,
                ObjectState::new_card("gy-stone", PlayerId(0)),
            ));
        game.bump_characteristics_generation();
        let _ = game.compute_characteristics(game.battlefield.find(p_gid).expect("plains"));

        let rec = game.take_activity_recorder().expect("recorder");
        let report = rec.report();
        assert!(
            report
                .active
                .iter()
                .any(|e| e.card_name == "Test Graveyard Mana Stone"
                    && e.chances >= 1
                    && e.changes >= 1),
            "expected graveyard static to be active, got: {report:?}"
        );
    }

    #[test]
    fn a_crime_conditional_static_is_active() {
        mtg_text::registry::register_type_line("Creature - Rogue");
        let brawler = CardDef::from_face(
            "crime-brawler",
            mtg_text::parse_card(
                "Test Crime Brawler",
                Some("{1}{B}"),
                "Creature - Rogue",
                Some("As long as you've committed a crime this turn, this creature gets +3/+1."),
                Some("2"),
                Some("2"),
                None,
                None,
            )
            .expect("parse brawler"),
        );
        let (mut game, _) = make_game_with_cards(vec![brawler]);
        game.enable_activity_recording();

        let b_gid = game.gen_group_id();
        game.battlefield.insert(
            ObjectState::new_card("crime-brawler", PlayerId(0)),
            Qty::ONE,
            crate::zone::PilePin::Unpinned,
            b_gid,
        );
        game.note_crime_if_committed(0, &[TargetChoice::Player(PlayerId(1))]);
        game.bump_characteristics_generation();
        let _ = game.compute_characteristics(game.battlefield.find(b_gid).expect("brawler"));

        let rec = game.take_activity_recorder().expect("recorder");
        let report = rec.report();
        assert!(
            report
                .active
                .iter()
                .any(|e| e.card_name == "Test Crime Brawler"
                    && e.condition_true >= 1
                    && e.changes >= 1),
            "expected crime static to be active, got: {report:?}"
        );
    }

    #[test]
    fn a_kicked_instead_discard_is_active() {
        mtg_text::registry::register_type_line("Sorcery");
        let mind_fog = CardDef::from_face(
            "mind-fog",
            mtg_text::parse_card(
                "Test Kicked Mind Fog",
                Some("{B}"),
                "Sorcery",
                Some(
                    "Kicker {2}\nTarget player discards a card. If this spell was kicked, that player discards four cards instead.",
                ),
                None,
                None,
                None,
                None,
            )
            .expect("parse mind fog"),
        );
        let (mut game, _) = make_game_with_cards(vec![mind_fog]);
        game.enable_activity_recording();
        game.pending_request = None;

        for kicked in [false, true] {
            let s_gid = game.gen_group_id();
            let mut st = ObjectState::new_card("mind-fog", PlayerId(0));
            if kicked {
                st.optional_costs_paid = vec![crate::PaidCost {
                    keyword: mtg_ir::KeywordId::Kicker,
                    cost: Vec::new(),
                    times: 1,
                }];
            }
            st.targets = vec![TargetChoice::Player(PlayerId(1))];
            game.stack
                .push_top(crate::object::Group::new(s_gid, Qty::ONE, st));
            game.resolve_top_of_stack();
            while let Some(DecisionRequest::DiscardToHandSize { cards, count, .. }) =
                game.pending_request.clone()
            {
                let chosen: Vec<_> = cards.into_iter().cycle().take(count).collect();
                game.submit(Decision::Discard { card_ids: chosen })
                    .expect("discard");
            }
        }

        let rec = game.take_activity_recorder().expect("recorder");
        let report = rec.report();
        assert!(
            report.active.iter().any(|e| {
                e.card_name == "Test Kicked Mind Fog"
                    && e.branch == "base(was_kicked)"
                    && e.chances == 1
                    && e.changes == 1
            }),
            "expected unkicked branch to change state: {report:?}"
        );
        assert!(
            report.active.iter().any(|e| {
                e.card_name == "Test Kicked Mind Fog"
                    && e.branch == "instead(was_kicked)"
                    && e.chances == 1
                    && e.changes == 1
            }),
            "expected kicked branch to change state: {report:?}"
        );
    }
}
