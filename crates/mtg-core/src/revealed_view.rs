use crate::game::{Game, LogEvent};
use serde::{Deserialize, Serialize};

const RECENT_REVEALED_CARDS: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RevealedCard {
    pub seq: usize,
    pub seat: usize,
    pub card_id: String,
    pub name: String,
}

impl Game {
    pub fn revealed_cards(&self) -> Vec<RevealedCard> {
        let reveals: Vec<(usize, &String)> = self
            .log_events
            .iter()
            .filter_map(|event| match event {
                LogEvent::Reveal { seat, card_id } => Some((*seat, card_id)),
                _ => None,
            })
            .collect();
        let skipped = reveals.len().saturating_sub(RECENT_REVEALED_CARDS);
        reveals
            .into_iter()
            .enumerate()
            .skip(skipped)
            .map(|(seq, (seat, card_id))| RevealedCard {
                seq,
                seat,
                card_id: card_id.clone(),
                name: self.card_name(card_id),
            })
            .collect()
    }
}
