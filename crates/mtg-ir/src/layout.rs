use serde::{Deserialize, Serialize};

/// The layout kind of a card definition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CardLayout {
    #[default]
    Normal,
    Split,
    Transform,
    ModalDfc,
    Adventure,
    Flip,
    Prototype,
    Reversible,
    /// A preparation card: a creature with a prepare spell (rule 723).
    Prepare,
    Other,
}

impl CardLayout {
    pub fn from_scryfall_layout(s: &str) -> Self {
        match s {
            "normal" | "leveler" | "class" | "saga" | "host" | "augment" | "case" => Self::Normal,
            "split" => Self::Split,
            "transform" | "meld" => Self::Transform,
            "modal_dfc" => Self::ModalDfc,
            "adventure" => Self::Adventure,
            "flip" => Self::Flip,
            "prototype" => Self::Prototype,
            "reversible_card" => Self::Reversible,
            "prepare" => Self::Prepare,
            _ => Self::Other,
        }
    }
}
