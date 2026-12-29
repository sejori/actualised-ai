use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Outcome of evaluating whether an autonomous multi-agent run should exit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseOutcome {
    /// Continue iterating; neither all release gates nor hard limits have been reached.
    Continue,
    /// All required quality gates are approved and completion has been signaled.
    Completed,
    /// Spend ceiling reached; finalize the latest build artifact.
    BudgetReached,
    /// Maximum safety cycle limit reached.
    MaxCyclesReached,
    /// Run aborted after repeated unrecoverable errors.
    Aborted,
}

/// Recorded approval or rejection for a single release quality gate department.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityGateDecision {
    pub department: String,
    pub approved: bool,
    pub reviewer_id: String,
    pub summary: String,
}

/// Generic multi-department release gate tracker for autonomous agent teams.
///
/// Downstream studios register required departments (e.g. `["gameplay", "visual"]`
/// or `["security", "docs", "qa"]`), record sign-offs, and reset approvals whenever
/// underlying workspace artifacts change so stale approvals can never ship.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityGateRegistry {
    required_departments: Vec<String>,
    decisions: BTreeMap<String, QualityGateDecision>,
}

impl QualityGateRegistry {
    pub fn new<I, S>(departments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let required_departments = departments
            .into_iter()
            .map(|d| d.as_ref().trim().to_lowercase())
            .filter(|d| !d.is_empty())
            .collect();
        Self {
            required_departments,
            decisions: BTreeMap::new(),
        }
    }

    pub fn record_decision(
        &mut self,
        department: &str,
        reviewer_id: &str,
        approved: bool,
        summary: impl Into<String>,
    ) {
        let dept = department.trim().to_lowercase();
        if dept.is_empty() {
            return;
        }
        self.decisions.insert(
            dept.clone(),
            QualityGateDecision {
                department: dept,
                approved,
                reviewer_id: reviewer_id.trim().to_string(),
                summary: summary.into(),
            },
        );
    }

    pub fn is_approved(&self, department: &str) -> bool {
        let dept = department.trim().to_lowercase();
        self.decisions
            .get(&dept)
            .map(|d| d.approved)
            .unwrap_or(false)
    }

    pub fn all_approved(&self) -> bool {
        !self.required_departments.is_empty()
            && self
                .required_departments
                .iter()
                .all(|d| self.is_approved(d))
    }

    pub fn blocking_departments(&self) -> Vec<String> {
        self.required_departments
            .iter()
            .filter(|d| !self.is_approved(d))
            .cloned()
            .collect()
    }

    pub fn reset_all(&mut self) {
        self.decisions.clear();
    }

    pub fn snapshot(&self) -> Value {
        json!({
            "required": self.required_departments,
            "all_approved": self.all_approved(),
            "blocking": self.blocking_departments(),
            "decisions": self.decisions,
        })
    }
}

/// Pure, deterministic exit-condition evaluator for autonomous multi-agent loops.
pub fn evaluate_release_outcome(
    all_gates_approved: bool,
    completion_signaled: bool,
    current_cost_usd: f64,
    max_budget_usd: f64,
    cycle: usize,
    max_cycles: usize,
) -> ReleaseOutcome {
    if all_gates_approved && completion_signaled {
        ReleaseOutcome::Completed
    } else if max_budget_usd > 0.0 && current_cost_usd >= max_budget_usd {
        ReleaseOutcome::BudgetReached
    } else if max_cycles > 0 && cycle >= max_cycles {
        ReleaseOutcome::MaxCyclesReached
    } else {
        ReleaseOutcome::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quality_gate_lifecycle() {
        let mut reg = QualityGateRegistry::new(["gameplay", "visual"]);
        assert!(!reg.all_approved());
        assert_eq!(reg.blocking_departments(), vec!["gameplay", "visual"]);

        reg.record_decision("gameplay", "nora", true, "DST passed");
        assert!(!reg.all_approved());
        assert_eq!(reg.blocking_departments(), vec!["visual"]);

        reg.record_decision("VISUAL", "maya", false, "Capsule visible");
        assert!(!reg.all_approved());

        reg.record_decision("visual", "maya", true, "Bespoke hero verified");
        assert!(reg.all_approved());
        assert!(reg.blocking_departments().is_empty());

        reg.reset_all();
        assert!(!reg.all_approved());
        assert_eq!(reg.blocking_departments().len(), 2);
    }

    #[test]
    fn test_evaluate_release_outcome() {
        assert_eq!(
            evaluate_release_outcome(false, true, 0.5, 2.0, 5, 60),
            ReleaseOutcome::Continue
        );
        assert_eq!(
            evaluate_release_outcome(true, true, 0.8, 2.0, 12, 60),
            ReleaseOutcome::Completed
        );
        assert_eq!(
            evaluate_release_outcome(false, false, 2.01, 2.0, 12, 60),
            ReleaseOutcome::BudgetReached
        );
        assert_eq!(
            evaluate_release_outcome(false, false, 1.0, 2.0, 60, 60),
            ReleaseOutcome::MaxCyclesReached
        );
    }
}
