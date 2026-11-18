use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::zone::ObjectSnapshot;
use mtg_ir::obj_ref::{ObjProperty, ObjRef, PlayerRef, Value};

/// An object or group acted upon in a resolution step.
#[derive(Clone, Debug)]
pub struct StepResultItem {
    pub group_id: GroupId,
    pub qty: Qty,
    pub snapshot: ObjectSnapshot,
}

/// The result produced by a single step of an ability.
#[derive(Clone, Debug, Default)]
pub struct StepResult {
    pub objects: Vec<StepResultItem>,
    pub players: Vec<usize>,
}

/// Execution context for resolving a spell or ability.
#[derive(Clone, Debug)]
pub struct ResolutionContext {
    pub source: GroupId,
    pub source_snapshot: Option<ObjectSnapshot>,
    pub targets: Vec<TargetChoice>,
    pub steps: Vec<StepResult>,
}

impl ResolutionContext {
    pub fn new(source: GroupId, targets: Vec<TargetChoice>) -> Self {
        Self {
            source,
            source_snapshot: None,
            targets,
            steps: Vec::new(),
        }
    }

    /// Evaluates the total count of objects referenced by an `ObjRef`.
    pub fn eval_count(&self, obj_ref: &ObjRef) -> Qty {
        match obj_ref {
            ObjRef::Target(_) => Qty::ONE,
            ObjRef::Source => Qty::ONE,
            ObjRef::Result(step) => {
                if let Some(res) = self.steps.get(*step) {
                    res.objects
                        .iter()
                        .fold(Qty::ZERO, |acc, item| acc + &item.qty)
                } else {
                    Qty::ZERO
                }
            }
        }
    }

    /// Evaluates a dynamic value using the resolution context.
    pub fn eval_value<F>(&self, val: &Value, prop_lookup: &F, count_matching: usize) -> Qty
    where
        F: Fn(&ObjRef, ObjProperty) -> i64,
    {
        match val {
            Value::Fixed(q) => q.clone(),
            Value::Count(obj_ref) => self.eval_count(obj_ref),
            Value::CountMatching(_) => Qty::from(count_matching),
            Value::Property { of, prop } => {
                let v = prop_lookup(of, *prop);
                Qty::from(v)
            }
            Value::Sum(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va + &vb
            }
            Value::Product(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va * &vb
            }
            Value::Difference(a, b) => {
                let va = self.eval_value(a, prop_lookup, count_matching);
                let vb = self.eval_value(b, prop_lookup, count_matching);
                &va - &vb
            }
        }
    }

    /// Resolves a `PlayerRef` to the target player seat indices.
    pub fn eval_player<F>(
        &self,
        pref: &PlayerRef,
        controller: usize,
        controller_lookup: &F,
    ) -> Vec<usize>
    where
        F: Fn(&ObjRef) -> Vec<usize>,
    {
        match pref {
            PlayerRef::You => vec![controller],
            PlayerRef::TargetPlayer(i) => {
                if let Some(TargetChoice::Player(p)) = self.targets.get(*i) {
                    vec![p.0]
                } else {
                    vec![]
                }
            }
            PlayerRef::Controller(obj_ref) | PlayerRef::Owner(obj_ref) => {
                controller_lookup(obj_ref)
            }
            PlayerRef::Each(_) => vec![], // Resolved by game loop over players
        }
    }
}
