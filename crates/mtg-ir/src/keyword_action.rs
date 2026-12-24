use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum KeywordAction {
    OpenAttraction,
    ManifestDread,
    RingTempts,
    Behold,
    CollectEvidence,
    Forage,
    Discover,
    Blight,
    Airbend,
    Earthbend,
    Waterbend,
    Firebend,
    GiveGift,
    Mill,
}
