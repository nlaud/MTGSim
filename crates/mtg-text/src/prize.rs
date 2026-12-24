use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::trigger::Condition;

const CLAIM: &str = "claim the prize";

pub(crate) struct PrizeText {
    pub rest: String,
    pub prize: String,
}

pub(crate) fn split_off_the_prize(text: &str) -> Option<PrizeText> {
    if !text.to_ascii_lowercase().contains(CLAIM) {
        return None;
    }
    let is_prize = |line: &&str| prize_words(line).is_some();
    Some(PrizeText {
        prize: text
            .lines()
            .find(is_prize)
            .and_then(prize_words)?
            .to_string(),
        rest: text
            .lines()
            .filter(|line| !is_prize(line))
            .map(|line| line.replace("the prize!", "the prize."))
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

fn prize_words(line: &str) -> Option<&str> {
    let words = line.trim().strip_prefix("Prize")?.trim_start();
    Some(words.strip_prefix(['-', '\u{2014}'])?.trim())
}

pub(crate) fn claimed_prize() -> Effect {
    Effect::Conditional {
        condition: Condition::All(Vec::new()),
        effects: Vec::new(),
    }
}

pub(crate) fn put_the_prize_in_place(abilities: &mut [Ability], prize: &[Effect]) {
    for ability in abilities {
        if let Ability::Triggered(trigger) = ability {
            replace_claims(&mut trigger.effects, prize);
        }
    }
}

fn replace_claims(effects: &mut [Effect], prize: &[Effect]) {
    let claim = claimed_prize();
    for effect in effects {
        let is_claim = *effect == claim;
        if let Effect::Conditional { effects, .. } = effect {
            if is_claim {
                *effects = prize.to_vec();
            } else {
                replace_claims(effects, prize);
            }
        }
    }
}
