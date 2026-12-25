use serde::{Deserialize, Serialize};

/// The sector designation of a creature (rule 702.158b). The protocol sends it as its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum Sector {
    Alpha,
    Beta,
    Gamma,
}

impl Sector {
    pub const ALL: [Sector; 3] = [Sector::Alpha, Sector::Beta, Sector::Gamma];

    pub fn name(self) -> &'static str {
        match self {
            Sector::Alpha => "alpha",
            Sector::Beta => "beta",
            Sector::Gamma => "gamma",
        }
    }
}

impl From<Sector> for u8 {
    fn from(sector: Sector) -> u8 {
        sector as u8
    }
}

impl TryFrom<u8> for Sector {
    type Error = String;

    fn try_from(index: u8) -> Result<Self, Self::Error> {
        Sector::ALL
            .get(usize::from(index))
            .copied()
            .ok_or_else(|| format!("Each creature gets alpha, beta or gamma, not sector {index}"))
    }
}
