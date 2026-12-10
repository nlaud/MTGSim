use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use mtg_ir::ZoneKind;

/// Identifies a specific zone in the game.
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

/// Snapshot of an object before a zone change (last known information).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectSnapshot {
    pub old_group_id: GroupId,
    pub state: ObjectState,
    pub zone: ZoneId,
    /// The types the object had in play, from layer 4 (rule 613.1d). A filter that looks at
    /// the object after it left uses these instead of the printed types. None when the
    /// snapshot was not taken on the battlefield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub types: Option<SnapshotTypes>,
}

/// The types and colors an object had when its snapshot was taken (rule 113.7a).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SnapshotTypes {
    pub card_types: Vec<mtg_ir::card_type::CardType>,
    pub supertypes: Vec<mtg_ir::card_type::SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<mtg_ir::mana::Color>,
    /// The power and toughness it had, after every layer (rules 613.4 and 704.8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub toughness: Option<i32>,
    /// Whether the permanent was modified when it was last on the battlefield (rule 700.9).
    #[serde(default)]
    pub modified: bool,
    /// The Auras, Equipment and Fortifications that were attached to it (rule 603.10a).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(skip)]
    pub attachments: Vec<GroupId>,
}

/// Store for last known information keyed by group id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LkiStore {
    snapshots: BTreeMap<GroupId, ObjectSnapshot>,
    /// Where an object went when it changed zones: the zone and the group that now holds it.
    /// "Exile it" in a dies trigger follows the object through this (rule 400.7 and 603.10a).
    #[serde(default)]
    moves: BTreeMap<GroupId, (ZoneId, GroupId)>,
}

impl LkiStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, old_id: GroupId, state: ObjectState, zone: ZoneId) {
        self.record_with_types(old_id, state, zone, None);
    }

    /// Records the object together with the types it had in play.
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

    /// Gives what is known about a pile to the objects that left it as the group `split`.
    pub fn record_split(&mut self, pile: GroupId, split: GroupId) {
        if pile != split
            && let Some(mut snapshot) = self.snapshots.get(&pile).cloned()
        {
            snapshot.old_group_id = split;
            self.snapshots.insert(split, snapshot);
        }
    }

    /// Records that the object known as `old_id` now sits in `group` of `zone`.
    pub fn record_move(&mut self, old_id: GroupId, zone: ZoneId, group: GroupId) {
        self.moves.insert(old_id, (zone, group));
    }

    /// The zone and group an object moved to when it left the zone it was last known in.
    pub fn moved_to(&self, old_id: GroupId) -> Option<(ZoneId, GroupId)> {
        self.moves.get(&old_id).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&GroupId, &ObjectSnapshot)> {
        self.snapshots.iter()
    }
}

/// An unordered counted multiset zone (battlefield, hand, exile, command).
///
/// Identical unpinned states always merge into one group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnorderedZone {
    pub groups: Vec<Group>,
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

    /// Merges unpinned groups whose states became equal, for example after an untap step or
    /// the end of turn changed many groups at once. The first group of each kind keeps its id.
    pub fn merge_equal_unpinned(&mut self) {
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

    /// Inserts objects into this zone.
    ///
    /// If `pinned` is false and an unpinned group with identical state exists,
    /// merges into that group and returns its id. Otherwise creates a new group.
    pub fn insert(
        &mut self,
        state: ObjectState,
        qty: Qty,
        pinned: bool,
        new_id: GroupId,
    ) -> GroupId {
        self.insert_at(self.groups.len(), state, qty, pinned, new_id)
    }

    /// Like `insert`, but a new group takes the place `index` in the order of the battlefield,
    /// so a permanent that was taken out for a moment comes back where it was.
    pub fn insert_at(
        &mut self,
        index: usize,
        state: ObjectState,
        qty: Qty,
        pinned: bool,
        new_id: GroupId,
    ) -> GroupId {
        if !pinned
            && let Some(existing) = self
                .groups
                .iter_mut()
                .find(|g| !g.pinned && g.state == state)
        {
            existing.qty += &qty;
            return existing.id;
        }
        let index = index.min(self.groups.len());
        self.groups.insert(
            index,
            Group {
                id: new_id,
                state,
                qty,
                pinned,
            },
        );
        new_id
    }

    /// Takes `qty` objects out of a group to change them, with the place they go back to with
    /// `insert_at`: the place of the whole group, or right after the rest of its pile. The
    /// table shows the battlefield in this order, so a permanent that taps or attacks stays
    /// where the player sees it.
    pub fn split_off_in_place(
        &mut self,
        id: GroupId,
        qty: &Qty,
        new_id: GroupId,
    ) -> Option<(Group, usize)> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        let whole = &self.groups[idx].qty == qty;
        let group = self.split_off(id, qty, new_id)?;
        Some((group, if whole { idx } else { idx + 1 }))
    }

    /// Pins an object in this zone.
    ///
    /// If the group has `qty == 1`, marks it pinned and returns its id.
    /// If `qty > 1`, decrements its qty by 1, creates a new pinned group with `qty == 1`,
    /// and returns the new id in O(1) time.
    pub fn pin(&mut self, id: GroupId, new_id: GroupId) -> Option<GroupId> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        if self.groups[idx].qty == Qty::ONE {
            self.groups[idx].pinned = true;
            return Some(id);
        }
        self.groups[idx].qty -= &Qty::ONE;
        let new_group = Group {
            id: new_id,
            state: self.groups[idx].state.clone(),
            qty: Qty::ONE,
            pinned: true,
        };
        // The permanent that leaves the pile stays next to it.
        self.groups.insert(idx + 1, new_group);
        Some(new_id)
    }

    /// Splits `qty` members off a group, returning a detached Group.
    pub fn split_off(&mut self, id: GroupId, qty: &Qty, new_id: GroupId) -> Option<Group> {
        let idx = self.groups.iter().position(|g| g.id == id)?;
        if &self.groups[idx].qty < qty || !qty.is_positive() {
            return None;
        }
        if &self.groups[idx].qty == qty {
            return Some(self.groups.remove(idx));
        }
        self.groups[idx].qty -= qty;
        Some(Group {
            id: new_id,
            state: self.groups[idx].state.clone(),
            qty: qty.clone(),
            pinned: false,
        })
    }

    /// Modifies the state of `qty` members of a group and re-merges by state.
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
            if let Some(other) = self
                .groups
                .iter_mut()
                .find(|g| !g.pinned && g.state == new_state)
            {
                other.qty += qty;
                Some(other.id)
            } else {
                self.groups.insert(
                    idx + 1,
                    Group {
                        id: new_id,
                        state: new_state,
                        qty: qty.clone(),
                        pinned: false,
                    },
                );
                Some(new_id)
            }
        }
    }
}

/// An ordered sequence zone (library, graveyard, stack).
///
/// Run-length sequences of `(state, Qty)` runs where adjacent identical runs merge.
/// Index 0 is the top of the zone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedZone {
    pub runs: Vec<Group>,
}

impl OrderedZone {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_count(&self) -> Qty {
        let mut total = Qty::ZERO;
        for r in &self.runs {
            total += &r.qty;
        }
        total
    }

    /// Pushes a group to the top (index 0).
    pub fn push_top(&mut self, group: Group) {
        if !self.runs.is_empty()
            && !group.pinned
            && !self.runs[0].pinned
            && self.runs[0].state == group.state
        {
            self.runs[0].qty += &group.qty;
        } else {
            self.runs.insert(0, group);
        }
    }

    /// Pushes a group to the bottom (end of Vec).
    pub fn push_bottom(&mut self, group: Group) {
        if let Some(last) = self.runs.last_mut()
            && !group.pinned
            && !last.pinned
            && last.state == group.state
        {
            last.qty += &group.qty;
            return;
        }
        self.runs.push(group);
    }

    /// Returns a reference to the group with the given id, if present.
    pub fn find(&self, id: GroupId) -> Option<&Group> {
        self.runs.iter().find(|g| g.id == id)
    }

    /// Returns a mutable reference to the group with the given id, if present.
    pub fn find_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.runs.iter_mut().find(|g| g.id == id)
    }

    /// Splits `qty` members off a group, returning a detached Group.
    pub fn split_off(&mut self, id: GroupId, qty: &Qty, new_id: GroupId) -> Option<Group> {
        let idx = self.runs.iter().position(|g| g.id == id)?;
        if &self.runs[idx].qty < qty || !qty.is_positive() {
            return None;
        }
        if &self.runs[idx].qty == qty {
            return Some(self.runs.remove(idx));
        }
        self.runs[idx].qty -= qty;
        Some(Group {
            id: new_id,
            state: self.runs[idx].state.clone(),
            qty: qty.clone(),
            pinned: false,
        })
    }

    /// Pops the entire top group from the zone, if any.
    pub fn pop_top_group(&mut self) -> Option<Group> {
        if self.runs.is_empty() {
            None
        } else {
            Some(self.runs.remove(0))
        }
    }

    /// Takes up to `count` items from the top of the zone.
    pub fn pop_top(
        &mut self,
        mut count: usize,
        mut next_id: impl FnMut() -> GroupId,
    ) -> Vec<Group> {
        let mut result = Vec::new();
        while count > 0 && !self.runs.is_empty() {
            let top_qty_usize = self.runs[0].qty.to_usize();
            if let Some(top_qty) = top_qty_usize
                && top_qty <= count
            {
                let run = self.runs.remove(0);
                count -= top_qty;
                result.push(run);
                continue;
            }
            // Need to split the top run
            self.runs[0].qty -= &Qty::from(count);
            let split_group = Group {
                id: next_id(),
                state: self.runs[0].state.clone(),
                qty: Qty::from(count),
                pinned: false,
            };
            result.push(split_group);
            count = 0;
        }
        result
    }
}

impl crate::game::Game {
    /// Rule 400.4a: an instant or sorcery card (a kindred one too) can never enter the
    /// battlefield, so an effect that would put it there leaves it in its previous zone.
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
