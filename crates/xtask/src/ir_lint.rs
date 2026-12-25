use mtg_core::ir_facts::{
    Supplies, event_pattern_emitted, graveyard_activation_honors, graveyard_activation_pays,
    layers_compare_value_read, layers_condition_unevaluated, layers_value_unread,
    stat_player_is_read, static_zone_condition_works, trigger_condition_value_unread,
    trigger_supplies,
};
use mtg_core::player_stats::layers_read_stat;
use mtg_ir::ability::{Ability, StaticAbility, TriggeredAbility};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::mentions::Variant;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{Condition, EventPattern, PlayerFilter, Trigger};
use mtg_ir::visit::{
    VisitMut, visit_condition_mut, visit_continuous_modification_mut, visit_effect_mut,
    visit_filter_mut, visit_target_spec_mut, visit_value_mut,
};
use mtg_ir::{CardFace, Cost, OpeningHandAbility};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Kind {
    UnboundReference,
    UnreadStat,
    UnreadValue,
    UnevaluatedCondition,
    ZoneNotEvaluated,
    UnemittedEvent,
    EmptyAbility,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::UnboundReference,
        Kind::UnreadStat,
        Kind::UnreadValue,
        Kind::UnevaluatedCondition,
        Kind::ZoneNotEvaluated,
        Kind::UnemittedEvent,
        Kind::EmptyAbility,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::UnboundReference => "unbound-reference",
            Kind::UnreadStat => "unread-stat",
            Kind::UnreadValue => "unread-value",
            Kind::UnevaluatedCondition => "unevaluated-condition",
            Kind::ZoneNotEvaluated => "zone-not-evaluated",
            Kind::UnemittedEvent => "unemitted-event",
            Kind::EmptyAbility => "empty-ability",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub card: String,
    pub oracle_id: String,
    pub ability: usize,
    pub path: String,
    pub kind: Kind,
    pub detail: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} | {} | ability {} | {} | {}",
            self.kind.name(),
            self.card,
            self.ability,
            self.path,
            self.detail
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Site {
    Resolution,
    Static,
    InterveningIf,
}

struct Scope {
    supplies: Supplies,
    site: Site,
    targets: Option<usize>,
    effect_index: usize,
    effect_depth: usize,
}

#[derive(Default)]
struct TargetCounter {
    slots: usize,
    unbounded: bool,
}

impl VisitMut for TargetCounter {
    fn visit_target_spec(&mut self, node: &mut TargetSpec) {
        if matches!(node.filter, TargetFilter::PerOpponent(_)) {
            self.unbounded = true;
        }
        self.slots += node.count.max(1) as usize;
        visit_target_spec_mut(self, node);
    }
}

struct Walker<'a> {
    card: &'a str,
    ability: usize,
    aura: bool,
    /// The face can be attached to an object: an Aura, an Equipment or a Fortification.
    attachable: bool,
    path: Vec<&'static str>,
    scopes: Vec<Scope>,
    compare_side: bool,
    filter_compare: bool,
    /// The static ability being walked applies to the object its source is attached to.
    attached_filter: bool,
    out: &'a mut Vec<Finding>,
}

fn names_attached_object(filter: &Filter) -> bool {
    match filter {
        Filter::AttachedToSelf => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(names_attached_object),
        Filter::Not(inner) => names_attached_object(inner),
        _ => false,
    }
}

fn tag<T: serde::Serialize>(node: &T) -> &'static str {
    Variant::of(node).name()
}

impl Walker<'_> {
    fn report(&mut self, kind: Kind, detail: impl Into<String>) {
        let path = self.path.join("/");
        self.out.push(Finding {
            card: self.card.to_string(),
            oracle_id: String::new(),
            ability: self.ability,
            path,
            kind,
            detail: detail.into(),
        });
    }

    fn scope(&self) -> &Scope {
        self.scopes.last().expect("a scope is open")
    }

    fn scope_mut(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("a scope is open")
    }

    fn outer_supplies(&self) -> Supplies {
        self.scopes.last().map(|s| s.supplies).unwrap_or_default()
    }

    fn open(&mut self, supplies: Supplies, site: Site, targets: Option<usize>) {
        self.scopes.push(Scope {
            supplies,
            site,
            targets,
            effect_index: 0,
            effect_depth: 0,
        });
    }

    fn count_targets(&self, ability: &Ability) -> Option<usize> {
        let mut counter = TargetCounter::default();
        let mut copy = ability.clone();
        mtg_ir::visit::visit_ability_mut(&mut counter, &mut copy);
        (!counter.unbounded).then_some(counter.slots + usize::from(self.aura))
    }

    fn effects(&mut self, effects: &mut [Effect]) {
        for (index, effect) in effects.iter_mut().enumerate() {
            self.scope_mut().effect_index = index;
            self.visit_effect(effect);
        }
    }

    fn zone_conditions(&mut self, condition: &Condition, root: bool) {
        match condition {
            Condition::All(parts) => {
                for part in parts {
                    self.zone_conditions(part, root);
                }
            }
            Condition::Not(inner) => self.zone_conditions(inner, false),
            other => {
                if !static_zone_condition_works(other, root) {
                    self.report(Kind::ZoneNotEvaluated, tag(other));
                }
            }
        }
    }

    fn check_stat(&mut self, player: &PlayerRef, stat: &mtg_ir::PlayerStat, layers: bool) {
        if !stat_player_is_read(player) {
            self.report(
                Kind::UnreadStat,
                format!("{} of {}", tag(stat), tag(player)),
            );
        } else if layers && !layers_read_stat(stat) {
            self.report(Kind::UnreadStat, tag(stat));
        }
    }

    fn unbound_object(&mut self, obj: &ObjRef) {
        let scope = self.scope();
        let unbound = match obj {
            ObjRef::Triggering => !scope.supplies.object,
            ObjRef::Target(i) => scope.targets.is_some_and(|n| *i >= n),
            ObjRef::Result(_) => {
                scope.targets.is_some() && scope.effect_depth == 1 && scope.effect_index == 0
            }
            ObjRef::AttachedTo => !self.attachable,
            ObjRef::Source | ObjRef::Granter | ObjRef::ActedOn(_) => false,
        };
        if unbound {
            self.report(Kind::UnboundReference, tag(obj));
        }
    }
}

impl VisitMut for Walker<'_> {
    fn visit_ability(&mut self, node: &mut Ability) {
        let nested = !self.scopes.is_empty();
        let inherited = if nested {
            self.outer_supplies()
        } else {
            Supplies::NONE
        };
        let targets = if nested {
            None
        } else {
            self.count_targets(node)
        };
        self.path.push(tag(node));
        match node {
            Ability::Spell(effects) => {
                if effects.is_empty() && !nested {
                    self.report(Kind::EmptyAbility, "spell ability with no effects");
                }
                self.open(inherited, Site::Resolution, targets);
                self.effects(effects);
                self.scopes.pop();
            }
            Ability::Activated {
                costs,
                effects,
                is_mana_ability,
                restrictions,
                keyword: _,
            } => {
                if effects.is_empty() && !*is_mana_ability && !nested {
                    self.report(Kind::EmptyAbility, "activated ability with no effects");
                }
                if !nested && costs.contains(&Cost::ExileSelfFromGraveyard) {
                    for cost in costs.iter() {
                        if !graveyard_activation_pays(cost) {
                            self.report(
                                Kind::ZoneNotEvaluated,
                                format!("{} cost unpaid from the graveyard", tag(cost)),
                            );
                        }
                    }
                    for restriction in restrictions.iter() {
                        if !graveyard_activation_honors(restriction) {
                            self.report(
                                Kind::ZoneNotEvaluated,
                                format!("{} ignored from the graveyard", tag(restriction)),
                            );
                        }
                    }
                }
                self.open(inherited, Site::Resolution, targets);
                for cost in costs.iter_mut() {
                    self.visit_cost(cost);
                }
                self.effects(effects);
                self.scope_mut().site = Site::InterveningIf;
                for restriction in restrictions.iter_mut() {
                    if let mtg_ir::ActivationRestriction::OnlyIf(condition) = restriction {
                        self.path.push("onlyIf");
                        self.visit_condition(condition);
                        self.path.pop();
                    }
                }
                self.scopes.pop();
            }
            Ability::Triggered(ta) => {
                self.scopes.push(Scope {
                    supplies: inherited,
                    site: Site::Resolution,
                    targets,
                    effect_index: 0,
                    effect_depth: 0,
                });
                self.triggered(ta, inherited, targets, nested);
                self.scopes.pop();
            }
            Ability::Static(sa) => self.static_ability(sa, inherited),
            Ability::OpeningHand(OpeningHandAbility::Reveal { effects }) => {
                self.open(inherited, Site::Resolution, None);
                self.effects(effects);
                self.scopes.pop();
            }
            Ability::KeywordWith(_) => {
                self.open(inherited, Site::Resolution, targets);
                mtg_ir::visit::visit_ability_mut(self, node);
                self.scopes.pop();
            }
            other => mtg_ir::visit::visit_ability_mut(self, other),
        }
        self.path.pop();
    }

    fn visit_triggered_ability(&mut self, node: &mut TriggeredAbility) {
        let inherited = self.outer_supplies();
        self.scopes.push(Scope {
            supplies: inherited,
            site: Site::Resolution,
            targets: None,
            effect_index: 0,
            effect_depth: 0,
        });
        self.path.push("triggered");
        self.triggered(node, inherited, None, true);
        self.path.pop();
        self.scopes.pop();
    }

    fn visit_static_ability(&mut self, node: &mut StaticAbility) {
        let inherited = self.outer_supplies();
        self.static_ability(node, inherited);
    }

    fn visit_effect(&mut self, node: &mut Effect) {
        self.path.push(tag(node));
        self.scope_mut().effect_depth += 1;
        match node {
            Effect::Conditional { effects, .. } if effects.is_empty() => {
                self.report(Kind::EmptyAbility, "conditional with no effects");
            }
            Effect::Modal(modes)
                if modes.modes.is_empty() || modes.modes.iter().any(|m| m.effects.is_empty()) =>
            {
                self.report(Kind::EmptyAbility, "modal with an empty mode");
            }
            _ => {}
        }
        if let Effect::VillainousChoice {
            player,
            effects_a,
            effects_b,
            ..
        } = node
        {
            self.visit_player_ref(player);
            let supplied = std::mem::replace(&mut self.scope_mut().supplies.player, true);
            for effect in effects_a.iter_mut().chain(effects_b) {
                self.visit_effect(effect);
            }
            self.scope_mut().supplies.player = supplied;
        } else {
            visit_effect_mut(self, node);
        }
        self.scope_mut().effect_depth -= 1;
        self.path.pop();
    }

    fn visit_condition(&mut self, node: &mut Condition) {
        self.path.push(tag(node));
        if self.scope().site == Site::Static
            && let Some(why) = layers_condition_unevaluated(node)
        {
            self.report(Kind::UnevaluatedCondition, format!("{}: {why}", tag(node)));
        }
        if let Condition::Compare { lhs, rhs, .. } = node {
            self.compare_side = true;
            self.visit_value(lhs);
            self.compare_side = true;
            self.visit_value(rhs);
            self.compare_side = false;
        } else {
            visit_condition_mut(self, node);
        }
        self.path.pop();
    }

    fn visit_continuous_modification(&mut self, node: &mut ContinuousModification) {
        let read_by_layers = matches!(
            node,
            ContinuousModification::SetPtCda { .. }
                | ContinuousModification::SetPt { .. }
                | ContinuousModification::SetToughness(_)
                | ContinuousModification::ModifyPtValue { .. }
        );
        let site = self.scope().site;
        if !read_by_layers {
            self.scope_mut().site = Site::Resolution;
        }
        self.path.push(tag(node));
        visit_continuous_modification_mut(self, node);
        self.path.pop();
        self.scope_mut().site = site;
    }

    fn visit_filter(&mut self, node: &mut Filter) {
        self.path.push(tag(node));
        self.filter_compare = matches!(node, Filter::PropertyCompare { .. });
        visit_filter_mut(self, node);
        self.filter_compare = false;
        self.path.pop();
    }

    fn visit_value(&mut self, node: &mut Value) {
        let direct = std::mem::take(&mut self.compare_side);
        let fixed_only = std::mem::take(&mut self.filter_compare);
        self.path.push(tag(node));
        if matches!(node, Value::EventAmount) && !self.scope().supplies.amount {
            self.report(Kind::UnboundReference, "EventAmount");
        } else if let Value::PlayerStat { stat, player } = node {
            match self.scope().site {
                Site::Static if direct => self.check_stat(player, stat, true),
                Site::Static => self.report(
                    Kind::UnreadValue,
                    format!("{} outside a comparison", tag(stat)),
                ),
                Site::InterveningIf => self.check_stat(player, stat, false),
                Site::Resolution => {}
            }
        } else {
            match self.scope().site {
                Site::Static if fixed_only && !matches!(node, Value::Fixed(_)) => {
                    self.report(Kind::UnreadValue, format!("{} in a comparison", tag(node)));
                }
                // The engine reads the property of the object that has the ability, not of the
                // one it is attached to.
                Site::Static
                    if direct
                        && self.attached_filter
                        && matches!(
                            node,
                            Value::Property {
                                of: ObjRef::Source,
                                ..
                            }
                        ) =>
                {
                    self.report(
                        Kind::UnreadValue,
                        "property of the attached object read as the source's",
                    );
                }
                Site::Static
                    if layers_value_unread(node)
                        && !matches!(node, Value::EventAmount)
                        && !(direct && layers_compare_value_read(node)) =>
                {
                    self.report(Kind::UnreadValue, tag(node));
                }
                Site::InterveningIf if trigger_condition_value_unread(node) => {
                    self.report(Kind::UnreadValue, tag(node));
                }
                _ => {}
            }
        }
        visit_value_mut(self, node);
        self.path.pop();
    }

    fn visit_player_ref(&mut self, node: &mut PlayerRef) {
        if matches!(node, PlayerRef::TriggeringPlayer) && !self.scope().supplies.player {
            self.path.push(tag(node));
            self.report(Kind::UnboundReference, "TriggeringPlayer");
            self.path.pop();
        }
        mtg_ir::visit::visit_player_ref_mut(self, node);
    }

    fn visit_player_filter(&mut self, node: &mut PlayerFilter) {
        if matches!(node, PlayerFilter::Triggering) && !self.scope().supplies.player {
            self.path.push(tag(node));
            self.report(Kind::UnboundReference, "PlayerFilter::Triggering");
            self.path.pop();
        }
        mtg_ir::visit::visit_player_filter_mut(self, node);
    }

    fn visit_obj_ref(&mut self, node: &mut ObjRef) {
        self.path.push(tag(node));
        self.unbound_object(node);
        self.path.pop();
    }
}

impl Walker<'_> {
    fn triggered(
        &mut self,
        node: &mut TriggeredAbility,
        inherited: Supplies,
        targets: Option<usize>,
        nested: bool,
    ) {
        if node.effects.is_empty() && !nested {
            self.report(Kind::EmptyAbility, "triggered ability with no effects");
        }
        if let Trigger::Event { event, .. } = &node.trigger {
            self.unemitted(event);
        }
        self.path.push("trigger");
        self.visit_trigger(&mut node.trigger);
        self.path.pop();
        let supplies =
            trigger_supplies(&node.trigger).union(if nested { inherited } else { Supplies::NONE });
        let scope = self.scope_mut();
        scope.supplies = supplies;
        scope.targets = targets;
        self.effects(&mut node.effects);
        if let Some(condition) = &mut node.intervening_if {
            self.scope_mut().site = Site::InterveningIf;
            self.path.push("interveningIf");
            self.visit_condition(condition);
            self.path.pop();
        }
    }

    fn unemitted(&mut self, event: &EventPattern) {
        match event {
            EventPattern::AnyOf(branches) => {
                for branch in branches {
                    self.unemitted(branch);
                }
            }
            other if !event_pattern_emitted(other) => {
                self.path.push("trigger");
                self.report(Kind::UnemittedEvent, tag(other));
                self.path.pop();
            }
            _ => {}
        }
    }

    fn static_ability(&mut self, node: &mut StaticAbility, inherited: Supplies) {
        let nested = !self.scopes.is_empty();
        if node.modifications.is_empty() && node.replacement.is_none() && !nested {
            self.report(Kind::EmptyAbility, "static ability with no modifications");
        }
        if !nested && let Some(condition) = &node.condition {
            self.zone_conditions(condition, true);
        }
        self.open(inherited, Site::Static, None);
        self.visit_filter(&mut node.filter);
        for modification in &mut node.modifications {
            self.visit_continuous_modification(modification);
        }
        if let Some(condition) = &mut node.condition {
            self.attached_filter = names_attached_object(&node.filter);
            self.visit_condition(condition);
            self.attached_filter = false;
        }
        if let Some(replacement) = &mut node.replacement {
            let scope = self.scope_mut();
            scope.site = Site::Resolution;
            scope.supplies = Supplies {
                object: true,
                player: true,
                amount: true,
            };
            self.visit_replacement_effect(replacement);
        }
        self.scopes.pop();
    }
}

pub fn lint_face(face: &CardFace) -> Vec<Finding> {
    let mut out = Vec::new();
    for (index, ability) in face.abilities.iter().enumerate() {
        let mut ability = ability.clone();
        let mut walker = Walker {
            card: &face.name,
            ability: index,
            aura: face.enchant_filter.is_some() && matches!(ability, Ability::Spell(_)),
            attachable: face.enchant_filter.is_some()
                || face.subtypes.iter().any(|s| {
                    ["Aura", "Equipment", "Fortification"]
                        .iter()
                        .any(|a| s.eq_ignore_ascii_case(a))
                }),
            path: Vec::new(),
            scopes: Vec::new(),
            compare_side: false,
            attached_filter: false,
            filter_compare: false,
            out: &mut out,
        };
        walker.visit_ability(&mut ability);
    }
    out
}

pub struct Report {
    pub faces: usize,
    pub findings: Vec<Finding>,
}

pub fn lint_database(db_path: &Path) -> anyhow::Result<Report> {
    let db = mtg_cards::CardDatabase::open(db_path)?;
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut faces = 0;
    let mut findings = Vec::new();
    for (oracle_id, def) in mtg_cards::implemented_card_defs(&conn, &db)? {
        for face in &def.faces {
            faces += 1;
            findings.extend(lint_face(face).into_iter().map(|finding| Finding {
                oracle_id: oracle_id.clone(),
                ..finding
            }));
        }
    }
    findings.sort();
    findings.dedup();
    Ok(Report { faces, findings })
}

fn pairs(findings: &[Finding]) -> BTreeSet<(Kind, String)> {
    findings
        .iter()
        .map(|f| (f.kind, f.oracle_id.clone()))
        .collect::<BTreeSet<_>>()
}

fn read_baseline(path: &Path) -> anyhow::Result<BTreeSet<(Kind, String)>> {
    let text = std::fs::read_to_string(path)?;
    let mut set = BTreeSet::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (kind, oracle_id) = line
            .split_once('\t')
            .ok_or_else(|| anyhow::anyhow!("baseline line without a tab: {line}"))?;
        let kind = Kind::from_name(kind)
            .ok_or_else(|| anyhow::anyhow!("baseline names an unknown lint kind: {kind}"))?;
        set.insert((kind, oracle_id.to_string()));
    }
    Ok(set)
}

fn write_baseline(path: &Path, pairs: &BTreeSet<(Kind, String)>) -> anyhow::Result<()> {
    let mut text = String::new();
    for (kind, oracle_id) in pairs {
        text.push_str(&format!("{}\t{oracle_id}\n", kind.name()));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub fn run_ir_lint(
    repo_root: &Path,
    db_path: Option<&Path>,
    baseline: Option<&Path>,
    update_baseline: bool,
    summary_only: bool,
) -> anyhow::Result<()> {
    let db_path = match db_path {
        Some(p) => p.to_path_buf(),
        None => repo_root.join(".cache/cards.sqlite"),
    };
    if !db_path.exists() {
        anyhow::bail!(
            "Card database not found at {}. Run 'cargo xtask cards-update' first.",
            db_path.display()
        );
    }
    let Report { faces, findings } = lint_database(&db_path)?;
    if !summary_only {
        for finding in &findings {
            println!("{finding}");
        }
    }
    let mut counts: BTreeMap<Kind, usize> = BTreeMap::new();
    for f in &findings {
        *counts.entry(f.kind).or_default() += 1;
    }
    println!(
        "ir-lint: {} findings in {faces} supported card faces",
        findings.len()
    );
    for kind in Kind::ALL {
        println!(
            "  {:<24}{}",
            kind.name(),
            counts.get(&kind).copied().unwrap_or(0)
        );
    }

    let current = pairs(&findings);
    let Some(baseline) = baseline else {
        if findings.is_empty() {
            return Ok(());
        }
        anyhow::bail!("ir-lint found {} findings", findings.len());
    };
    if update_baseline {
        write_baseline(baseline, &current)?;
        println!(
            "Updated {} ({} oracle id and lint pairs).",
            baseline.display(),
            current.len()
        );
        return Ok(());
    }
    let known = read_baseline(baseline)?;
    let new: Vec<_> = current.difference(&known).collect();
    let fixed = known.difference(&current).count();
    println!(
        "baseline: {} known pairs, {} fixed since, {} new",
        known.len(),
        fixed,
        new.len()
    );
    if new.is_empty() {
        return Ok(());
    }
    for finding in findings
        .iter()
        .filter(|f| new.contains(&&(f.kind, f.oracle_id.clone())))
    {
        eprintln!("new finding: {finding}");
    }
    anyhow::bail!(
        "ir-lint found {} oracle id and lint pairs that the baseline does not list",
        new.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lint(abilities: Vec<serde_json::Value>) -> Vec<Finding> {
        let abilities = abilities
            .into_iter()
            .map(|a| serde_json::from_value(a).expect("an invented ability parses"))
            .collect();
        lint_face(&CardFace {
            name: "Invented Card".to_string(),
            abilities,
            ..CardFace::default()
        })
    }

    fn kinds(findings: &[Finding]) -> Vec<Kind> {
        findings.iter().map(|f| f.kind).collect()
    }

    fn lint_text(type_line: &str, text: &str) -> Vec<Finding> {
        mtg_text::registry::register_type_line(type_line);
        let face = mtg_text::parse_single_face(
            "Invented Card",
            Some("{1}{B}"),
            type_line,
            Some(text),
            None,
            None,
            None,
            None,
        )
        .expect("the invented text parses");
        lint_face(&face)
    }

    fn event(pattern: serde_json::Value) -> serde_json::Value {
        json!({"event": {"event": pattern, "one_or_more": false}})
    }

    fn triggered(trigger: serde_json::Value, effects: Vec<serde_json::Value>) -> serde_json::Value {
        json!({"triggered": {
            "trigger": trigger, "effects": effects, "optional": false,
            "interveningIf": null, "limit": null,
        }})
    }

    fn static_ability(
        modifications: serde_json::Value,
        condition: serde_json::Value,
    ) -> serde_json::Value {
        json!({"static": {
            "filter": "selfRef", "modifications": modifications,
            "condition": condition, "replacement": null,
        }})
    }

    fn draw(count: serde_json::Value, player: serde_json::Value) -> serde_json::Value {
        json!({"draw": {"count": count, "player": player}})
    }

    fn compare(lhs: serde_json::Value, rhs: i64) -> serde_json::Value {
        json!({"compare": {
            "lhs": lhs, "cmp": "greaterOrEqual", "rhs": {"fixed": rhs.to_string()},
        }})
    }

    fn target_creature() -> serde_json::Value {
        json!({"target": {
            "filter": {"permanent": {"hasType": "creature"}},
            "count": 1, "chooser": "controller", "upTo": false,
        }})
    }

    #[test]
    fn a_spell_cannot_name_the_triggering_player_or_amount() {
        let findings = lint(vec![json!({"spell": [
            draw(json!("eventAmount"), json!("triggeringPlayer")),
        ]})]);
        assert_eq!(
            kinds(&findings),
            vec![Kind::UnboundReference, Kind::UnboundReference]
        );
        assert_eq!(findings[0].ability, 0);
        assert_eq!(findings[0].path, "spell/draw/eventAmount");
    }

    #[test]
    fn a_trigger_binds_what_its_event_supplies() {
        let draw_that_many = draw(json!("eventAmount"), json!("triggeringPlayer"));
        let gained = event(json!({"lifeGained": {"player": "you"}}));
        assert!(lint(vec![triggered(gained, vec![draw_that_many.clone()])]).is_empty());
        let blocks = event(json!({"blocks": {"blocker": "selfRef", "attacker": null}}));
        let findings = lint(vec![triggered(blocks, vec![draw_that_many])]);
        assert_eq!(kinds(&findings), vec![Kind::UnboundReference]);
        assert_eq!(findings[0].detail, "TriggeringPlayer");
    }

    #[test]
    fn a_phase_trigger_supplies_no_triggering_object() {
        let phase = json!({"phase": {"step": "beginningOfEndStep", "whose": "any"}});
        let sacrifice = json!({"sacrifice": {"target": {"ref": "triggering"}}});
        let findings = lint(vec![triggered(phase, vec![sacrifice])]);
        assert_eq!(kinds(&findings), vec![Kind::UnboundReference]);
        let dies = event(json!({"dies": {"filter": "selfRef"}}));
        let sacrifice = json!({"sacrifice": {"target": {"ref": "triggering"}}});
        assert!(lint(vec![triggered(dies, vec![sacrifice])]).is_empty());
    }

    #[test]
    fn a_target_reference_needs_a_target_slot() {
        let destroy = |target: serde_json::Value| json!({"destroy": {"target": target}});
        let ok = lint(vec![json!({"spell": [
            destroy(target_creature()),
            json!({"putCounters": {
                "target": {"ref": {"target": 0}}, "counter": "p1P1", "count": {"fixed": "1"},
            }}),
        ]})]);
        assert!(ok.is_empty());
        let bad = lint(vec![json!({"spell": [
            destroy(target_creature()),
            json!({"putCounters": {
                "target": {"ref": {"target": 1}}, "counter": "p1P1", "count": {"fixed": "1"},
            }}),
        ]})]);
        assert_eq!(kinds(&bad), vec![Kind::UnboundReference]);
    }

    #[test]
    fn the_first_effect_has_no_earlier_result() {
        let put = json!({"putCounters": {
            "target": {"ref": {"result": 0}}, "counter": "p1P1", "count": {"fixed": "1"},
        }});
        assert_eq!(
            kinds(&lint(vec![json!({"spell": [put.clone()]})])),
            vec![Kind::UnboundReference]
        );
        let destroy = json!({"destroy": {"target": target_creature()}});
        assert!(lint(vec![json!({"spell": [destroy, put]})]).is_empty());
    }

    #[test]
    fn a_static_condition_reads_the_stats_the_layers_read() {
        let stat = |stat: &str, player: serde_json::Value| {
            static_ability(
                json!(["cantAttack"]),
                compare(json!({"playerStat": {"stat": stat, "player": player}}), 1),
            )
        };
        assert!(lint(vec![stat("crimesCommittedThisTurn", json!("you"))]).is_empty());
        let party = lint(vec![stat("partySize", json!("you"))]);
        assert_eq!(kinds(&party), vec![Kind::UnreadStat]);
        let target = lint(vec![stat(
            "crimesCommittedThisTurn",
            json!("triggeringPlayer"),
        )]);
        assert!(kinds(&target).contains(&Kind::UnreadStat));
    }

    #[test]
    fn a_static_value_the_layers_read_as_zero_is_found() {
        let property = |of: serde_json::Value, prop: &str| {
            static_ability(
                json!(["cantBeBlocked"]),
                compare(json!({"property": {"of": of, "prop": prop}}), 3),
            )
        };
        let power_check = property(json!("source"), "power");
        assert!(lint(vec![power_check]).is_empty());
        let colors = property(json!("source"), "colors");
        assert_eq!(kinds(&lint(vec![colors])), vec![Kind::UnreadValue]);
        let other = property(json!({"target": 0}), "power");
        assert_eq!(kinds(&lint(vec![other])), vec![Kind::UnreadValue]);
        let hand = static_ability(json!(["cantBeBlocked"]), compare(json!("cardsInHand"), 3));
        assert!(lint(vec![hand]).is_empty());
        let in_sum = static_ability(
            json!(["cantBeBlocked"]),
            compare(json!({"sum": [{"fixed": "1"}, "cardsInHand"]}), 3),
        );
        assert_eq!(kinds(&lint(vec![in_sum])), vec![Kind::UnreadValue]);
        let mut attached = static_ability(
            json!(["cantBeBlocked"]),
            compare(json!({"property": {"of": "source", "prop": "power"}}), 3),
        );
        attached["static"]["filter"] = json!("attachedToSelf");
        assert_eq!(kinds(&lint(vec![attached])), vec![Kind::UnreadValue]);
        let counting = static_ability(
            json!([{"modifyPtValue": {
                "power": {"countMatching": {"hasType": "creature"}},
                "toughness": {"fixed": "0"},
            }}]),
            json!(null),
        );
        assert!(lint(vec![counting]).is_empty());
    }

    #[test]
    fn a_condition_reads_the_object_an_aura_or_equipment_is_attached_to() {
        let equipment = lint_text(
            "Artifact - Equipment",
            "Equipped creature can't be blocked as long as its power is 2 or less.
Equip {1}",
        );
        assert!(equipment.is_empty(), "{equipment:?}");
        let aura = lint_text(
            "Enchantment - Aura",
            "Enchant creature
Enchanted creature gets +2/+2 as long as its toughness is 4 or greater.",
        );
        assert!(aura.is_empty(), "{aura:?}");
        // A card that cannot be attached has nothing the reference could name.
        let mut loose = static_ability(
            json!(["cantBeBlocked"]),
            compare(
                json!({"property": {"of": "attachedTo", "prop": "power"}}),
                3,
            ),
        );
        loose["static"]["filter"] = json!("attachedToSelf");
        assert_eq!(kinds(&lint(vec![loose])), vec![Kind::UnboundReference]);
    }

    #[test]
    fn a_value_outside_the_layers_is_not_a_layer_value() {
        let cost_reduction = static_ability(
            json!([{"costReductionGeneric": {"cardsDrawnThisTurn": "you"}}]),
            json!(null),
        );
        assert!(lint(vec![cost_reduction]).is_empty());
    }

    #[test]
    fn an_intervening_if_reads_what_the_trigger_reads() {
        let with_condition = |condition: serde_json::Value| {
            let mut ability = triggered(
                event(json!({"lifeGained": {"player": "you"}})),
                vec![draw(json!({"fixed": "1"}), json!("you"))],
            );
            ability["triggered"]["interveningIf"] = condition;
            ability
        };
        let amount = compare(json!("eventAmount"), 3);
        assert!(lint(vec![with_condition(amount)]).is_empty());
        let power = compare(json!({"property": {"of": "source", "prop": "power"}}), 3);
        assert!(lint(vec![with_condition(power)]).is_empty());
        let colors = compare(json!({"property": {"of": "source", "prop": "colors"}}), 3);
        assert_eq!(
            kinds(&lint(vec![with_condition(colors)])),
            vec![Kind::UnreadValue]
        );
        let target = compare(
            json!({"property": {"of": {"target": 0}, "prop": "power"}}),
            3,
        );
        assert!(kinds(&lint(vec![with_condition(target)])).contains(&Kind::UnreadValue));
    }

    #[test]
    fn a_static_condition_that_is_always_true_or_false_is_found() {
        let paid = static_ability(json!(["cantAttack"]), json!("paidAsEntered"));
        assert_eq!(kinds(&lint(vec![paid])), vec![Kind::UnevaluatedCondition]);
        let kicked = static_ability(
            json!(["cantAttack"]),
            json!({"wasKicked": {"with": null, "times": 1}}),
        );
        assert!(lint(vec![kicked]).is_empty());
    }

    #[test]
    fn a_static_ability_works_only_in_the_zones_the_engine_scans() {
        let zone = |condition: serde_json::Value| {
            lint(vec![static_ability(json!(["cantAttack"]), condition)])
        };
        assert!(zone(json!({"sourceInZone": "graveyard"})).is_empty());
        assert!(zone(json!({"sourceInZone": "hand"})).is_empty());
        let both = json!({"all": [{"sourceInZone": "graveyard"}, "attackedThisTurn"]});
        assert!(zone(both).is_empty());
        assert_eq!(
            kinds(&zone(json!({"sourceInZone": "exile"}))),
            vec![Kind::ZoneNotEvaluated]
        );
        let nested = json!({"not": {"sourceInZone": "graveyard"}});
        assert_eq!(kinds(&zone(nested)), vec![Kind::ZoneNotEvaluated]);
        let except = json!({"sourceNotInZones": ["battlefield"]});
        assert_eq!(kinds(&zone(except)), vec![Kind::ZoneNotEvaluated]);
    }

    #[test]
    fn a_graveyard_activation_pays_only_the_costs_the_engine_pays() {
        let activated = |costs: serde_json::Value, restrictions: serde_json::Value| {
            lint(vec![json!({"activated": {
                "costs": costs,
                "effects": [draw(json!({"fixed": "1"}), json!("you"))],
                "is_mana_ability": false,
                "restrictions": restrictions,
            }})])
        };
        let mana = json!({"mana": {
            "generic": 1, "white": 0, "blue": 0, "black": 0, "red": 0, "green": 0,
            "colorless": 0, "hybrid": [], "phyrexian": [], "snow": 0, "x": 0,
        }});
        assert!(activated(json!([mana.clone(), "exileSelfFromGraveyard"]), json!([])).is_empty());
        assert!(activated(json!(["tap", mana.clone()]), json!(["oncePerTurn"])).is_empty());
        let free_tap = activated(json!(["tap", "exileSelfFromGraveyard"]), json!([]));
        assert_eq!(kinds(&free_tap), vec![Kind::ZoneNotEvaluated]);
        let ignored = activated(
            json!([mana, "exileSelfFromGraveyard"]),
            json!(["oncePerTurn"]),
        );
        assert_eq!(kinds(&ignored), vec![Kind::ZoneNotEvaluated]);
    }

    #[test]
    fn a_trigger_on_an_event_the_engine_never_emits_is_found() {
        let effects = || vec![draw(json!({"fixed": "1"}), json!("you"))];
        let targeted = event(json!({"searchesLibrary": {"player": "you"}}));
        assert_eq!(
            kinds(&lint(vec![triggered(targeted.clone(), effects())])),
            vec![Kind::UnemittedEvent]
        );
        let any = event(json!({"anyOf": [
            {"lifeGained": {"player": "you"}},
            {"searchesLibrary": {"player": "you"}},
        ]}));
        assert_eq!(
            kinds(&lint(vec![triggered(any, effects())])),
            vec![Kind::UnemittedEvent]
        );
        let gained = event(json!({"lifeGained": {"player": "you"}}));
        assert!(lint(vec![triggered(gained, effects())]).is_empty());
    }

    #[test]
    fn an_ability_that_does_nothing_is_found() {
        let gained = event(json!({"lifeGained": {"player": "you"}}));
        assert_eq!(
            kinds(&lint(vec![triggered(gained.clone(), vec![])])),
            vec![Kind::EmptyAbility]
        );
        assert_eq!(
            kinds(&lint(vec![static_ability(json!([]), json!(null))])),
            vec![Kind::EmptyAbility]
        );
        let effects = vec![draw(json!({"fixed": "1"}), json!("you"))];
        assert!(lint(vec![triggered(gained, effects)]).is_empty());
    }

    #[test]
    fn a_kicked_instead_branch_names_its_target_player() {
        let text = "Kicker {2}\nTarget player loses 2 life. If this spell was kicked, that player loses 5 life instead.";
        assert_eq!(lint_text("Instant", text), vec![]);
    }

    #[test]
    fn a_stat_condition_in_a_static_ability_is_read() {
        let text = "This creature gets +3/+0 as long as you've committed a crime this turn.";
        assert_eq!(lint_text("Creature - Goblin Rogue", text), vec![]);
    }

    #[test]
    fn a_static_ability_that_works_from_the_graveyard_is_evaluated() {
        let text = "As long as this card is in your graveyard, creatures you control get +1/+1.";
        assert_eq!(lint_text("Sorcery", text), vec![]);
    }

    #[test]
    fn a_that_player_in_a_spell_with_no_target_is_found() {
        let text = "Each opponent loses 2 life. That player draws a card.";
        let findings = lint_text("Sorcery", text);
        assert!(kinds(&findings).contains(&Kind::UnboundReference));
    }

    #[test]
    fn the_baseline_lists_oracle_id_and_lint_pairs() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("baseline.txt");
        let pairs: BTreeSet<(Kind, String)> = [
            (
                Kind::UnreadValue,
                "00000000-0000-0000-0000-000000000001".to_string(),
            ),
            (
                Kind::UnboundReference,
                "00000000-0000-0000-0000-000000000002".to_string(),
            ),
        ]
        .into_iter()
        .collect();
        write_baseline(&path, &pairs).expect("write");
        assert_eq!(read_baseline(&path).expect("read"), pairs);
        std::fs::write(
            &path,
            "no-such-lint\t00000000-0000-0000-0000-000000000001\n",
        )
        .expect("write");
        assert!(read_baseline(&path).is_err());
    }

    #[test]
    fn the_fake_cards_have_no_findings() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("cards.sqlite");
        let db = mtg_cards::CardDatabase::open(&path).expect("open db");
        for card in fake_scryfall::build_synthetic_cards("http://localhost:8080") {
            db.insert_card_json(&card).expect("insert");
        }
        drop(db);
        let report = lint_database(&path).expect("lint");
        assert!(report.faces > 0, "the fake cards include supported cards");
        assert!(
            report.findings.is_empty(),
            "findings on the fake cards: {:#?}",
            report.findings
        );
    }
}
