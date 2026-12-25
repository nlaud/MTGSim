use crate::cost::Cost;
use crate::filter::Filter;
use crate::obj_ref::{PlayerRef, Value};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordForm {
    Plain,
    Stacking,
    PlainOrFrom,
    From,
    Cost,
    OptionalCost,
    Value,
    OptionalValue,
    ValueCost,
    ForQuality,
    OntoQualityCost,
    FromQualityCost,
    Quality,
    QualityCost,
    QualityValue,
    Own,
}

macro_rules! keywords {
    ($($id:ident $rule:literal $name:literal $form:ident;)*) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
            ts_rs::TS,
        )]
        #[serde(rename_all = "camelCase")]
        #[ts(export, rename_all = "camelCase")]
        pub enum KeywordId {
            $($id,)*
        }

        impl KeywordId {
            pub fn is_a(self, kind: Self) -> bool {
                self == kind
                    || kind == Self::Ninjutsu && self == Self::CommanderNinjutsu
                    || kind == Self::Morph && self == Self::Megamorph
            }

            pub const ALL: &'static [Self] = &[$(Self::$id,)*];

            pub const fn rule_number(self) -> &'static str {
                match self {
                    $(Self::$id => $rule,)*
                }
            }

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$id => $name,)*
                }
            }

            pub const fn form(self) -> KeywordForm {
                match self {
                    $(Self::$id => KeywordForm::$form,)*
                }
            }

            pub const fn variant_name(self) -> &'static str {
                match self {
                    $(Self::$id => concat!("KeywordId::", stringify!($id)),)*
                }
            }
        }
    };
}

keywords! {
    Deathtouch "702.2" "deathtouch" Plain;
    Defender "702.3" "defender" Plain;
    DoubleStrike "702.4" "double strike" Plain;
    Enchant "702.5" "enchant" Own;
    Equip "702.6" "equip" Own;
    FirstStrike "702.7" "first strike" Plain;
    Flash "702.8" "flash" Plain;
    Flying "702.9" "flying" Plain;
    Haste "702.10" "haste" Plain;
    Hexproof "702.11" "hexproof" PlainOrFrom;
    Indestructible "702.12" "indestructible" Plain;
    Intimidate "702.13" "intimidate" Plain;
    Landwalk "702.14" "landwalk" Own;
    Lifelink "702.15" "lifelink" Plain;
    Protection "702.16" "protection" From;
    Reach "702.17" "reach" Plain;
    Shroud "702.18" "shroud" Plain;
    Trample "702.19" "trample" Plain;
    TrampleOverPlaneswalkers "702.19" "trample over planeswalkers" Plain;
    Vigilance "702.20" "vigilance" Plain;
    Ward "702.21" "ward" Cost;
    Banding "702.22" "banding" Plain;
    BandsWithOther "702.22" "bands with other" Quality;
    Rampage "702.23" "rampage" Value;
    CumulativeUpkeep "702.24" "cumulative upkeep" Cost;
    Flanking "702.25" "flanking" Stacking;
    Phasing "702.26" "phasing" Plain;
    Buyback "702.27" "buyback" Cost;
    Shadow "702.28" "shadow" Plain;
    Cycling "702.29" "cycling" Own;
    Echo "702.30" "echo" Cost;
    Horsemanship "702.31" "horsemanship" Plain;
    Fading "702.32" "fading" Value;
    Kicker "702.33" "kicker" Cost;
    Multikicker "702.33" "multikicker" Cost;
    StickerKicker "702.33" "sticker kicker" Cost;
    Flashback "702.34" "flashback" Cost;
    Madness "702.35" "madness" Cost;
    Fear "702.36" "fear" Plain;
    Morph "702.37" "morph" Own;
    Megamorph "702.37" "megamorph" Own;
    Amplify "702.38" "amplify" Value;
    Provoke "702.39" "provoke" Stacking;
    Storm "702.40" "storm" Stacking;
    Affinity "702.41" "affinity" ForQuality;
    Entwine "702.42" "entwine" Cost;
    Modular "702.43" "modular" Value;
    Sunburst "702.44" "sunburst" Stacking;
    Bushido "702.45" "bushido" Value;
    Soulshift "702.46" "soulshift" Value;
    Splice "702.47" "splice" OntoQualityCost;
    Offering "702.48" "offering" Own;
    Ninjutsu "702.49" "ninjutsu" Own;
    CommanderNinjutsu "702.49" "commander ninjutsu" Own;
    Epic "702.50" "epic" Plain;
    Convoke "702.51" "convoke" Plain;
    Dredge "702.52" "dredge" Value;
    Transmute "702.53" "transmute" Own;
    Bloodthirst "702.54" "bloodthirst" Value;
    Haunt "702.55" "haunt" Stacking;
    Replicate "702.56" "replicate" Cost;
    Forecast "702.57" "forecast" Own;
    Graft "702.58" "graft" Value;
    Recover "702.59" "recover" Cost;
    Ripple "702.60" "ripple" Value;
    SplitSecond "702.61" "split second" Plain;
    Suspend "702.62" "suspend" ValueCost;
    Vanishing "702.63" "vanishing" OptionalValue;
    Impending "702.176" "impending" ValueCost;
    Absorb "702.64" "absorb" Value;
    AuraSwap "702.65" "aura swap" Own;
    Delve "702.66" "delve" Plain;
    Fortify "702.67" "fortify" Own;
    Frenzy "702.68" "frenzy" Value;
    Gravestorm "702.69" "gravestorm" Stacking;
    Poisonous "702.70" "poisonous" Value;
    Transfigure "702.71" "transfigure" Own;
    Champion "702.72" "champion" Quality;
    Changeling "702.73" "changeling" Plain;
    Evoke "702.74" "evoke" Cost;
    Hideaway "702.75" "hideaway" Value;
    Prowl "702.76" "prowl" Cost;
    Freerunning "702.173" "freerunning" Cost;
    Reinforce "702.77" "reinforce" Own;
    Conspire "702.78" "conspire" Stacking;
    Persist "702.79" "persist" Stacking;
    Wither "702.80" "wither" Plain;
    Retrace "702.81" "retrace" Plain;
    Devour "702.82" "devour" QualityValue;
    Exalted "702.83" "exalted" Stacking;
    Unearth "702.84" "unearth" Own;
    Cascade "702.85" "cascade" Stacking;
    Annihilator "702.86" "annihilator" Value;
    LevelUp "702.87" "level up" Own;
    Rebound "702.88" "rebound" Plain;
    UmbraArmor "702.89" "umbra armor" Plain;
    Infect "702.90" "infect" Plain;
    BattleCry "702.91" "battle cry" Stacking;
    LivingWeapon "702.92" "living weapon" Stacking;
    Undying "702.93" "undying" Stacking;
    Miracle "702.94" "miracle" Cost;
    Soulbond "702.95" "soulbond" Stacking;
    Overload "702.96" "overload" Cost;
    Scavenge "702.97" "scavenge" Own;
    Unleash "702.98" "unleash" Plain;
    Cipher "702.99" "cipher" Plain;
    Evolve "702.100" "evolve" Stacking;
    Extort "702.101" "extort" Stacking;
    Fuse "702.102" "fuse" Plain;
    Bestow "702.103" "bestow" Cost;
    Tribute "702.104" "tribute" Value;
    Dethrone "702.105" "dethrone" Stacking;
    Outlast "702.107" "outlast" Own;
    Prowess "702.108" "prowess" Stacking;
    Dash "702.109" "dash" Cost;
    Warp "702.185" "warp" Cost;
    WebSlinging "702.188" "web-slinging" Cost;
    Sneak "702.190" "sneak" Cost;
    Exploit "702.110" "exploit" Stacking;
    Menace "702.111" "menace" Plain;
    Renown "702.112" "renown" Value;
    Awaken "702.113" "awaken" ValueCost;
    Devoid "702.114" "devoid" Plain;
    Ingest "702.115" "ingest" Stacking;
    Myriad "702.116" "myriad" Stacking;
    Surge "702.117" "surge" Cost;
    Skulk "702.118" "skulk" Plain;
    Emerge "702.119" "emerge" FromQualityCost;
    Escalate "702.120" "escalate" Cost;
    Melee "702.121" "melee" Stacking;
    Fabricate "702.123" "fabricate" Value;
    Undaunted "702.125" "undaunted" Stacking;
    Assist "702.132" "assist" Plain;
    Improvise "702.126" "improvise" Plain;
    Aftermath "702.127" "aftermath" Plain;
    Embalm "702.128" "embalm" Own;
    Eternalize "702.129" "eternalize" Own;
    Afflict "702.130" "afflict" Value;
    Ascend "702.131" "ascend" Plain;
    JumpStart "702.133" "jump-start" Plain;
    Harmonize "702.180" "harmonize" Cost;
    BeamMeUp "702.196" "beam me up" Cost;
    Mentor "702.134" "mentor" Stacking;
    Afterlife "702.135" "afterlife" Value;
    Riot "702.136" "riot" Stacking;
    Spectacle "702.137" "spectacle" Cost;
    Escape "702.138" "escape" Cost;
    Mutate "702.140" "mutate" Own;
    Encore "702.141" "encore" Own;
    Boast "702.142" "boast" Own;
    Crew "702.122" "crew" Own;
    Saddle "702.171" "saddle" Own;
    Station "702.184" "station" Own;
    Exhaust "702.177" "exhaust" Own;
    PowerUp "702.193" "power-up" Own;
    Partner "702.124" "partner" Plain;
    ChooseABackground "702.124k" "choose a background" Plain;
    DoctorsCompanion "702.124m" "doctor's companion" Plain;
    Foretell "702.143" "foretell" Cost;
    Demonstrate "702.144" "demonstrate" Stacking;
    Daybound "702.145" "daybound" Plain;
    Nightbound "702.145e" "nightbound" Plain;
    Disturb "702.146" "disturb" Cost;
    Mayhem "702.187" "mayhem" OptionalCost;
    Decayed "702.147" "decayed" Stacking;
    Cleave "702.148" "cleave" Cost;
    Training "702.149" "training" Stacking;
    Compleated "702.150" "compleated" Plain;
    Reconfigure "702.151" "reconfigure" Own;
    Blitz "702.152" "blitz" Cost;
    Casualty "702.153" "casualty" Value;
    Enlist "702.154" "enlist" Stacking;
    ReadAhead "702.155" "read ahead" Own;
    Ravenous "702.156" "ravenous" Stacking;
    Squad "702.157" "squad" Cost;
    SpaceSculptor "702.158" "space sculptor" Own;
    LivingMetal "702.161" "living metal" Stacking;
    MoreThanMeetsTheEye "702.162" "more than meets the eye" Cost;
    ForMirrodin "702.163" "for mirrodin!" Stacking;
    Toxic "702.164" "toxic" Value;
    Backup "702.165" "backup" Own;
    Bargain "702.166" "bargain" Stacking;
    Craft "702.167" "craft" Own;
    Disguise "702.168" "disguise" Own;
    Plot "702.170" "plot" Cost;
    Gift "702.174" "gift" Own;
    Offspring "702.175" "offspring" Cost;
    StartYourEngines "702.179" "start your engines" Own;
    Mobilize "702.181" "mobilize" Value;
    JobSelect "702.182" "job select" Stacking;
    Firebending "702.189" "firebending" Value;
    Increment "702.191" "increment" Stacking;
    Paradigm "702.192" "paradigm" Plain;
    Teamwork "702.194" "teamwork" Value;
    Storied "702.195" "storied" Plain;
    EntersPrepared "723.3a" "enters prepared" Own;
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum KeywordQuality {
    Filter(Filter),
    Everything,
    Player(PlayerRef),
    AnyPlayer,
    Opponents,
    EachColor,
    EachOfItsColors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Gift {
    Card,
    TappedFish,
    ExtraTurn,
    Food,
    Treasure,
    Octopus,
}

impl Gift {
    pub const ALL: [Self; 6] = [
        Self::Card,
        Self::TappedFish,
        Self::ExtraTurn,
        Self::Food,
        Self::Treasure,
        Self::Octopus,
    ];

    pub const fn words(self) -> &'static str {
        match self {
            Self::Card => "a card",
            Self::TappedFish => "a tapped fish",
            Self::ExtraTurn => "an extra turn",
            Self::Food => "a food",
            Self::Treasure => "a treasure",
            Self::Octopus => "an octopus",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SoulbondPartner {
    Chosen,
    Entering,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ProtectionKeep {
    SelfAura,
    AllAuras,
    AlreadyAttachedControlled,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct KeywordAbility {
    pub kind: KeywordId,
    #[serde(default)]
    pub quality: Option<KeywordQuality>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub cost: Vec<Cost>,
}

impl KeywordAbility {
    pub fn with_quality(kind: KeywordId, quality: KeywordQuality) -> Self {
        Self {
            kind,
            quality: Some(quality),
            value: None,
            cost: Vec::new(),
        }
    }

    pub fn with_cost(kind: KeywordId, cost: Vec<Cost>) -> Self {
        Self {
            kind,
            quality: None,
            value: None,
            cost,
        }
    }
}

impl KeywordId {
    pub fn from_name(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|kw| kw.name().eq_ignore_ascii_case(trimmed))
    }

    pub const fn is_word(self) -> bool {
        matches!(self.form(), KeywordForm::Plain | KeywordForm::PlainOrFrom)
    }
}

pub fn is_deckbuilding_keyword(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "partner"
            | "companion"
            | "choose a background"
            | "doctor's companion"
            | "friends forever"
            | "character select"
    )
}
