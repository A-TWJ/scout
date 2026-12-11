//! Notification thresholds.

use crate::models::{Item, NotifyRules};

/// Value and risk from the deep analysis when present, otherwise from triage.
pub(crate) fn scores(item: &Item) -> Option<(u8, u8)> {
    if let Some(a) = &item.analysis {
        return Some((a.value, a.risk));
    }
    item.triage.as_ref().map(|t| (t.value, t.risk))
}

pub(crate) fn qualifies(rules: &NotifyRules, item: &Item) -> bool {
    let Some((value, risk)) = scores(item) else {
        return false;
    };
    if value < rules.min_value || risk > rules.max_risk {
        return false;
    }
    if rules.must_read_only {
        return item.analysis.as_ref().is_some_and(|a| a.read_priority == "must-read");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Analysis, Triage};

    fn rules(min_value: u8, max_risk: u8, must_read_only: bool) -> NotifyRules {
        NotifyRules { min_value, max_risk, must_read_only, ..Default::default() }
    }

    fn triaged(value: u8, risk: u8) -> Item {
        Item { triage: Some(Triage { value, risk, ..Default::default() }), ..Default::default() }
    }

    fn analyzed(value: u8, risk: u8, priority: &str) -> Item {
        Item {
            triage: Some(Triage { value: 10, risk: 90, ..Default::default() }),
            analysis: Some(Analysis { value, risk, read_priority: priority.into(), ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn unscored_items_never_qualify() {
        assert!(!qualifies(&rules(0, 100, false), &Item::default()));
    }

    #[test]
    fn triage_scores_apply_thresholds_inclusively() {
        let r = rules(60, 40, false);
        assert!(qualifies(&r, &triaged(60, 40)));
        assert!(!qualifies(&r, &triaged(59, 10)));
        assert!(!qualifies(&r, &triaged(90, 41)));
    }

    #[test]
    fn analysis_overrides_triage() {
        let r = rules(60, 40, false);
        assert!(qualifies(&r, &analyzed(80, 20, "skim")));
        assert!(!qualifies(&r, &analyzed(50, 20, "skim")));
    }

    #[test]
    fn must_read_only_requires_analysis_priority() {
        let r = rules(0, 100, true);
        assert!(qualifies(&r, &analyzed(80, 20, "must-read")));
        assert!(!qualifies(&r, &analyzed(80, 20, "skim")));
        assert!(!qualifies(&r, &triaged(99, 0)));
    }
}
