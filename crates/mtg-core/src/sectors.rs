use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{Group, GroupId};
use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;

pub use mtg_ir::Sector;

impl Game {
    fn space_sculptor_in_play(&self) -> bool {
        self.battlefield.groups.iter().any(|g| {
            self.with_characteristics(g, |c| c.keywords.contains(&KeywordId::SpaceSculptor))
        })
    }

    pub(crate) fn sectors_allow_block(&self, blocker: &Group, attacker: &Group) -> bool {
        !self.blocks_limited_to_sectors
            || attacker.state.sector.is_none()
            || attacker.state.sector == blocker.state.sector
    }

    pub(crate) fn sector_request(&mut self) -> Option<DecisionRequest> {
        if !self.space_sculptor_in_play() {
            let any = self
                .battlefield
                .groups
                .iter()
                .any(|g| g.state.sector.is_some());
            if any {
                for g in &mut self.battlefield.groups {
                    g.state.sector = None;
                }
                self.battlefield.merge_equal_unpinned();
                self.bump_characteristics_generation();
            }
            return None;
        }
        let count = self.players.len();
        let has_sculptor: Vec<bool> = (0..count)
            .map(|seat| {
                self.battlefield.groups.iter().any(|g| {
                    self.with_characteristics(g, |c| {
                        c.controller == seat && c.keywords.contains(&KeywordId::SpaceSculptor)
                    })
                })
            })
            .collect();
        let mut unsorted: Vec<(usize, Vec<(GroupId, usize)>)> = Vec::new();
        for seat in 0..count {
            if self.players[seat].lost {
                continue;
            }
            let creatures: Vec<(GroupId, usize)> = self
                .battlefield
                .groups
                .iter()
                .filter(|g| {
                    g.state.sector.is_none()
                        && self.with_characteristics(g, |c| {
                            c.controller == seat && c.card_types.contains(&CardType::Creature)
                        })
                })
                .map(|g| (g.id, g.qty.to_usize().unwrap_or(1)))
                .collect();
            if !creatures.is_empty() {
                unsorted.push((seat, creatures));
            }
        }
        let (first, second): (Vec<_>, Vec<_>) = unsorted
            .into_iter()
            .partition(|(seat, _)| !has_sculptor[*seat]);
        first
            .into_iter()
            .chain(second)
            .next()
            .map(|(seat, creatures)| DecisionRequest::ChooseSector { seat, creatures })
    }

    pub(crate) fn apply_choose_sector(
        &mut self,
        sectors: Vec<(GroupId, Vec<Sector>)>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseSector { creatures, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing sectors".to_string(),
            ));
        };
        for (gid, n) in &creatures {
            let Some((_, picks)) = sectors.iter().find(|(g, _)| g == gid) else {
                return Err(DecisionError::InvalidDecision(
                    "Every creature needs a sector".to_string(),
                ));
            };
            if picks.len() != *n {
                return Err(DecisionError::InvalidDecision(
                    "Each creature gets one sector".to_string(),
                ));
            }
        }
        self.decision_log.push(Decision::ChooseSector {
            sectors: sectors.clone(),
        });
        self.pending_request = None;
        for (gid, picks) in sectors {
            for sector in Sector::ALL {
                let count = picks.iter().filter(|s| **s == sector).count();
                if count == 0 {
                    continue;
                }
                let qty = Qty::from(count);
                if let Some(g) = self.battlefield.find(gid)
                    && g.state.sector.is_none()
                {
                    self.modify_battlefield_state(gid, &qty, |state| state.sector = Some(sector));
                }
            }
        }
        self.bump_characteristics_generation();
        Ok(())
    }
}
