use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use mtg_ir::ZoneKind;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "seat", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ZoneId {
    Library(usize),
    Hand(usize),
    Graveyard(usize),
    Battlefield,
    Stack,
    Exile,
    Command,
}

impl ZoneId {
    pub fn is_ordered(&self) -> bool {
        matches!(
            self,
            ZoneId::Library(_) | ZoneId::Graveyard(_) | ZoneId::Stack
        )
    }

    pub fn kind(&self) -> ZoneKind {
        match self {
            ZoneId::Library(_) => ZoneKind::Library,
            ZoneId::Hand(_) => ZoneKind::Hand,
            ZoneId::Graveyard(_) => ZoneKind::Graveyard,
            ZoneId::Battlefield => ZoneKind::Battlefield,
            ZoneId::Stack => ZoneKind::Stack,
            ZoneId::Exile => ZoneKind::Exile,
            ZoneId::Command => ZoneKind::Command,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectSnapshot {
    pub old_group_id: GroupId,
    pub state: ObjectState,
    pub zone: ZoneId,
    /// The types the object had in play (rule 613.1d). None when the snapshot was not taken on
    /// the battlefield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub types: Option<SnapshotTypes>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapshotTypes {
    pub card_types: Vec<mtg_ir::card_type::CardType>,
    pub supertypes: Vec<mtg_ir::card_type::SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<mtg_ir::mana::Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub toughness: Option<i32>,
    #[serde(default)]
    pub modified: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(skip)]
    pub attachments: Vec<GroupId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(skip)]
    pub keywords: Vec<mtg_ir::keyword::KeywordId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(skip)]
    pub triggers: Vec<(usize, crate::continuous::ComputedAbility)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LkiStore {
    snapshots: BTreeMap<GroupId, ObjectSnapshot>,
    #[serde(default)]
    moves: BTreeMap<GroupId, (ZoneId, GroupId)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    other_parts: BTreeMap<GroupId, Vec<(ZoneId, GroupId)>>,
}

impl LkiStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, old_id: GroupId, state: ObjectState, zone: ZoneId) {
        self.record_with_types(old_id, state, zone, None);
    }

    pub fn record_with_types(
        &mut self,
        old_id: GroupId,
        state: ObjectState,
        zone: ZoneId,
        types: Option<SnapshotTypes>,
    ) {
        self.snapshots.insert(
            old_id,
            ObjectSnapshot {
                old_group_id: old_id,
                state,
                zone,
                types,
            },
        );
    }

    pub fn get(&self, id: GroupId) -> Option<&ObjectSnapshot> {
        self.snapshots.get(&id)
    }

    pub fn snapshots(&self) -> impl Iterator<Item = &ObjectSnapshot> {
        self.snapshots.values()
    }

    pub fn copy_snapshot_to_split(&mut self, pile: GroupId, split: GroupId) {
        if pile != split
            && let Some(mut snapshot) = self.snapshots.get(&pile).cloned()
        {
            snapshot.old_group_id = split;
            self.snapshots.insert(split, snapshot);
        }
    }

    pub fn record_move(&mut self, old_id: GroupId, zone: ZoneId, group: GroupId) {
        self.moves.insert(old_id, (zone, group));
    }

    pub fn moved_to(&self, old_id: GroupId) -> Option<(ZoneId, GroupId)> {
        self.moves.get(&old_id).copied()
    }

    /// The cards that a melded or merged permanent became next to the one `moved_to` names
    /// (rules 713.8c and 731.3c).
    pub fn other_parts_of(&self, old_id: GroupId) -> Vec<(ZoneId, GroupId)> {
        self.other_parts.get(&old_id).cloned().unwrap_or_default()
    }

    pub fn record_other_parts(&mut self, old_id: GroupId, parts: Vec<(ZoneId, GroupId)>) {
        self.other_parts.insert(old_id, parts);
    }

    pub fn rename_moved(&mut self, zone: ZoneId, from: GroupId, to: GroupId) {
        if from == to {
            return;
        }
        let parts = self.other_parts.values_mut().flatten();
        for place in self.moves.values_mut().chain(parts) {
            if *place == (zone, from) {
                place.1 = to;
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&GroupId, &ObjectSnapshot)> {
        self.snapshots.iter()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PilePin {
    Unpinned,
    Pinned,
}

impl PilePin {
    pub fn is_pinned(self) -> bool {
        matches!(self, Self::Pinned)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TableSlot(usize);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnorderedZone {
    pub groups: Vec<Group>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_apart: bool,
}

impl UnorderedZone {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_count(&self) -> Qty {
        let mut total = Qty::ZERO;
        for g in &self.groups {
            total += &g.qty;
        }
        total
    }

    pub fn find(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn find_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    pub fn merge_equal_unpinned(&mut self) {
        if self.keep_apart {
            return;
        }
        let mut i = 0;
        while i < self.groups.len() {
            if !self.groups[i].pinned {
                let mut j = i + 1;
                while j < self.groups.len() {
                    if !self.groups[j].pinned && self.groups[j].state == self.groups[i].state {
                        let moved = self.groups.remove(j);
                        self.groups[i].qty += &moved.qty;
                    } else {
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }

    pub fn insert(
        &mut self,
        state: ObjectState,
        qty: Qty,
        pin: PilePin,
        new_id: GroupId,
    ) -> GroupId {
        self.insert_at(TableSlot(self.groups.len()), state, qty, pin, new_id)
    }

    pub fn insert_at(
        &mut self,
        slot: TableSlot,
        state: ObjectState,
        qty: Qty,
        pin: PilePin,
        new_id: GroupId,
    ) -> GroupId {
        self.insert_group_at(slot, Group::new(new_id, qty, state), pin)
    }

    pub fn insert_group(&mut self, group: Group, pin: PilePin) -> GroupId {
        self.insert_group_at(TableSlot(self.groups.len()), group, pin)
    }

    pub fn insert_group_at(&mut self, slot: TableSlot, mut group: Group, pin: PilePin) -> GroupId {
        group.pinned = pin.is_pinned();
        if !group.pinned
            && !self.keep_apart
            && let Some(existing) = self
                .groups
                .iter_mut()
                .find(|g| !g.pinned && g.state == group.state)
        {
            existing.qty += &group.qty;
            return existing.id;
        }
        let id = group.id;
        let index = slot.0.min(self.groups.len());
        self.groups.insert(index, group);
        id
    }

    pub fn put_back(&mut self, slot: TableSlot, group: Group) -> GroupId {
        let pin = if group.pinned {
            PilePin::Pinned
        } else {
            PilePin::Unpinned
        };
        self.insert_group_at(slot, group, pin)
    }

    pub fn split_off_in_place(
        &mut self,
        id: GroupId,
        qty: &Qty,
        new_id: GroupId,
    ) -> Option<(Group, TableSlot)> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        let whole = &self.groups[idx].qty == qty;
        let group = self.split_off(id, qty, new_id)?;
        Some((group, TableSlot(if whole { idx } else { idx + 1 })))
    }

    pub fn split_and_pin_one(&mut self, id: GroupId, new_id: GroupId) -> Option<GroupId> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        if self.groups[idx].qty == Qty::ONE {
            self.groups[idx].pinned = true;
            return Some(id);
        }
        self.groups[idx].qty -= &Qty::ONE;
        let mut new_group =
            self.groups[idx].split(new_id, Qty::ONE, self.groups[idx].state.clone());
        new_group.pinned = true;
        self.groups.insert(idx + 1, new_group);
        Some(new_id)
    }

    pub fn split_off(&mut self, id: GroupId, qty: &Qty, new_id: GroupId) -> Option<Group> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        if &self.groups[idx].qty < qty || !qty.is_positive() {
            return None;
        }
        if &self.groups[idx].qty == qty {
            return Some(self.groups.remove(idx));
        }
        self.groups[idx].qty -= qty;
        Some(self.groups[idx].split(new_id, qty.clone(), self.groups[idx].state.clone()))
    }

    pub fn modify_state<F>(
        &mut self,
        id: GroupId,
        qty: &Qty,
        mutate: F,
        new_id: GroupId,
    ) -> Option<GroupId>
    where
        F: FnOnce(&mut ObjectState),
    {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        if &self.groups[idx].qty < qty || !qty.is_positive() {
            return None;
        }

        let is_whole_group = &self.groups[idx].qty == qty;
        let mut new_state = self.groups[idx].state.clone();
        mutate(&mut new_state);

        if is_whole_group {
            let was_pinned = self.groups[idx].pinned;
            if !was_pinned
                && !self.keep_apart
                && let Some(other_idx) = self
                    .groups
                    .iter()
                    .position(|g| g.id != id && !g.pinned && g.state == new_state)
            {
                let moving_qty = self.groups[idx].qty.clone();
                self.groups[other_idx].qty += &moving_qty;
                let survivor = self.groups[other_idx].id;
                self.groups.remove(idx);
                return Some(survivor);
            }
            self.groups[idx].state = new_state;
            Some(self.groups[idx].id)
        } else {
            self.groups[idx].qty -= qty;
            if !self.keep_apart
                && let Some(other) = self
                    .groups
                    .iter_mut()
                    .find(|g| !g.pinned && g.state == new_state)
            {
                other.qty += qty;
                Some(other.id)
            } else {
                let split = self.groups[idx].split(new_id, qty.clone(), new_state);
                self.groups.insert(idx + 1, split);
                Some(new_id)
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedZone {
    runs: Vec<Group>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_apart: bool,
}

impl OrderedZone {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.runs.len()
    }

    pub fn top(&self) -> Option<&Group> {
        self.runs.first()
    }

    pub fn top_mut(&mut self) -> Option<&mut Group> {
        self.runs.first_mut()
    }

    pub fn bottom(&self) -> Option<&Group> {
        self.runs.last()
    }

    pub fn get_from_top(&self, index: usize) -> Option<&Group> {
        self.runs.get(index)
    }

    pub fn iter_top_to_bottom(&self) -> std::slice::Iter<'_, Group> {
        self.runs.iter()
    }

    pub fn iter_top_to_bottom_mut(&mut self) -> std::slice::IterMut<'_, Group> {
        self.runs.iter_mut()
    }

    pub fn clone_top_to_bottom(&self) -> Vec<Group> {
        self.runs.clone()
    }

    pub fn clear(&mut self) {
        self.runs.clear();
    }

    pub fn drain_top_to_bottom(&mut self) -> Vec<Group> {
        std::mem::take(&mut self.runs)
    }

    pub fn retain(&mut self, f: impl FnMut(&Group) -> bool) {
        self.runs.retain(f);
    }

    pub fn remove_group(&mut self, id: GroupId) -> Option<Group> {
        let pos = self.iter_top_to_bottom().position(|g| g.id == id)?;
        Some(self.runs.remove(pos))
    }

    pub fn total_count(&self) -> Qty {
        let mut total = Qty::ZERO;
        for r in &self.runs {
            total += &r.qty;
        }
        total
    }

    pub fn push_top(&mut self, group: Group) -> GroupId {
        if !self.is_empty()
            && !self.keep_apart
            && !group.pinned
            && !self.runs[0].pinned
            && self.runs[0].state == group.state
        {
            self.runs[0].qty += &group.qty;
        } else {
            self.runs.insert(0, group);
        }
        self.runs[0].id
    }

    pub fn push_top_unmerged(&mut self, group: Group) {
        self.runs.insert(0, group);
    }

    pub fn push_bottom(&mut self, group: Group) {
        if !self.keep_apart
            && let Some(last) = self.runs.last_mut()
            && !group.pinned
            && !last.pinned
            && last.state == group.state
        {
            last.qty += &group.qty;
            return;
        }
        self.runs.push(group);
    }

    pub fn find(&self, id: GroupId) -> Option<&Group> {
        self.iter_top_to_bottom().find(|g| g.id == id)
    }

    pub fn find_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.runs.iter_mut().find(|g| g.id == id)
    }

    pub fn split_off(&mut self, id: GroupId, qty: &Qty, new_id: GroupId) -> Option<Group> {
        let idx = self.iter_top_to_bottom().position(|g| g.id == id)?;
        if &self.runs[idx].qty < qty || !qty.is_positive() {
            return None;
        }
        if &self.runs[idx].qty == qty {
            return Some(self.runs.remove(idx));
        }
        self.runs[idx].qty -= qty;
        Some(self.runs[idx].split(new_id, qty.clone(), self.runs[idx].state.clone()))
    }

    pub fn pop_top_group(&mut self) -> Option<Group> {
        if self.is_empty() {
            None
        } else {
            Some(self.runs.remove(0))
        }
    }

    pub fn pop_top(
        &mut self,
        mut count: usize,
        mut next_id: impl FnMut() -> GroupId,
    ) -> Vec<Group> {
        let mut result = Vec::new();
        while count > 0 && !self.is_empty() {
            let top_qty_usize = self.runs[0].qty.to_usize();
            if let Some(top_qty) = top_qty_usize
                && top_qty <= count
            {
                let run = self.runs.remove(0);
                count -= top_qty;
                result.push(run);
                continue;
            }
            self.runs[0].qty -= &Qty::from(count);
            let split_group =
                self.runs[0].split(next_id(), Qty::from(count), self.runs[0].state.clone());
            result.push(split_group);
            count = 0;
        }
        result
    }

    pub fn split_run_at_from_top(
        &mut self,
        index: usize,
        qty: &Qty,
        new_id: GroupId,
        mutate: impl FnOnce(&mut ObjectState),
    ) -> bool {
        if *qty >= self.runs[index].qty {
            mutate(&mut self.runs[index].state);
            return false;
        }
        let rest = &mut self.runs[index];
        rest.qty -= qty;
        let mut state = rest.state.clone();
        mutate(&mut state);
        let split = self.runs[index].split(new_id, qty.clone(), state);
        self.runs.insert(index, split);
        true
    }

    pub fn reorder_block(&mut self, members: &[GroupId], new_order: &[GroupId]) {
        let start = self
            .runs
            .iter()
            .position(|g| members.contains(&g.id))
            .unwrap_or(0);
        let mut block = Vec::with_capacity(new_order.len());
        for id in new_order {
            if let Some(i) = self.iter_top_to_bottom().position(|g| g.id == *id) {
                block.push(self.runs.remove(i));
            }
        }
        for (offset, group) in block.into_iter().enumerate() {
            self.runs.insert(start + offset, group);
        }
    }

    pub fn insert_at_depth(&mut self, from_top: usize, group: Group, split_id: GroupId) {
        let total = self.total_count().to_usize().unwrap_or(usize::MAX);
        if from_top >= total {
            self.push_bottom(group);
            return;
        }
        let mut seen = 0usize;
        let mut at = self.len();
        for i in 0..self.len() {
            let run = self.runs[i].clone();
            let size = run.qty.to_usize().unwrap_or(usize::MAX);
            if seen + size > from_top {
                at = i;
                if seen < from_top {
                    let first = from_top - seen;
                    let tail_qty = &run.qty - &Qty::from(first);
                    let mut tail = run.clone();
                    tail.id = split_id;
                    tail.qty = tail_qty;
                    self.runs[i].qty = Qty::from(first);
                    self.runs.insert(i + 1, tail);
                    at = i + 1;
                }
                break;
            }
            seen += size;
        }
        self.runs.insert(at, group);
    }

    pub fn split_first_and_modify(
        &mut self,
        id: GroupId,
        new_id: GroupId,
        mutate: impl FnOnce(&mut ObjectState),
    ) {
        let Some(at) = self.iter_top_to_bottom().position(|run| run.id == id) else {
            return;
        };
        self.split_and_modify_at(at, new_id, mutate);
    }

    pub fn split_and_modify_first(
        &mut self,
        pred: impl Fn(&ObjectState) -> bool,
        new_id: GroupId,
        mutate: impl FnOnce(&mut ObjectState),
    ) {
        let Some(at) = self.iter_top_to_bottom().position(|run| pred(&run.state)) else {
            return;
        };
        self.split_and_modify_at(at, new_id, mutate);
    }

    fn split_and_modify_at(
        &mut self,
        at: usize,
        new_id: GroupId,
        mutate: impl FnOnce(&mut ObjectState),
    ) {
        if self.runs[at].qty > Qty::ONE {
            self.runs[at].qty -= &Qty::ONE;
            let one = self.runs[at].split(new_id, Qty::ONE, self.runs[at].state.clone());
            self.runs.insert(at, one);
        }
        mutate(&mut self.runs[at].state);
    }
}

impl crate::game::Game {
    pub fn card_cannot_enter_battlefield(&self, state: &ObjectState) -> bool {
        use mtg_ir::card_type::CardType;
        self.get_card_def(&state.kind).is_some_and(|def| {
            let types = &def.active_face(state).card_types;
            (types.contains(&CardType::Instant) || types.contains(&CardType::Sorcery))
                && types
                    .iter()
                    .all(|t| matches!(t, CardType::Instant | CardType::Sorcery | CardType::Kindred))
        })
    }
}
