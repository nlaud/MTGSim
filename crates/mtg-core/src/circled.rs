use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use mtg_ir::mana::ManaColor;

pub fn parse_circled(letters: &str) -> Vec<ManaColor> {
    let mut out = Vec::new();
    for c in letters.chars() {
        let color = match c.to_ascii_uppercase() {
            'W' => ManaColor::White,
            'U' => ManaColor::Blue,
            'B' => ManaColor::Black,
            'R' => ManaColor::Red,
            'G' => ManaColor::Green,
            _ => continue,
        };
        if !out.contains(&color) {
            out.push(color);
        }
    }
    out.sort();
    out
}

impl Game {
    pub(crate) fn circled_colors(&self, group_id: GroupId) -> Vec<ManaColor> {
        let Some(group) = self.battlefield.find(group_id) else {
            return Vec::new();
        };
        let ObjectKind::Card(card_id) = &group.state.kind else {
            return Vec::new();
        };
        let seat = group.state.owner.0;
        if let Some(chosen) = self.players[seat]
            .circled
            .iter()
            .find(|(id, _)| id == card_id)
            .map(|(_, colors)| colors.clone())
        {
            return chosen;
        }
        self.deck_two_most_used_colors(seat)
    }

    fn deck_two_most_used_colors(&self, seat: usize) -> Vec<ManaColor> {
        let mut counts = [0u32; 5];
        for id in self.decks.get(seat).into_iter().flatten() {
            if let Some(cost) = self.catalog.peek(id).and_then(|d| d.face.mana_cost.clone()) {
                counts[0] += cost.white;
                counts[1] += cost.blue;
                counts[2] += cost.black;
                counts[3] += cost.red;
                counts[4] += cost.green;
            }
        }
        let mut wubrg_order: Vec<usize> = (0..5).collect();
        wubrg_order.sort_by_key(|i| std::cmp::Reverse(counts[*i]));
        let mut top: Vec<ManaColor> = wubrg_order
            .into_iter()
            .take(2)
            .map(|i| ManaColor::FIVE[i])
            .collect();
        top.sort();
        top
    }
}
