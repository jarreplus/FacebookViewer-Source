use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub idle_timeout: Duration,
    pub active_timeout: Duration,
}

impl Policy {
    pub const fn new(idle_timeout: Duration, active_timeout: Duration) -> Self {
        Self {
            idle_timeout,
            active_timeout,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Start,
    Busy,
    Exhausted,
    Ignore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub triggered: bool,
    pub loading: bool,
    pub at_end: bool,
    pub scroll_height: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeEffect {
    Continue,
    AnnounceLoading,
    Exhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub advance_to: Option<usize>,
    pub announced_loading: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollOutcome {
    Pending,
    TimedOut { announced_loading: bool },
}

#[derive(Clone, Copy, Debug)]
struct Active {
    started: Instant,
    anchor: usize,
    expected_next: usize,
    saw_activity: bool,
    announced_loading: bool,
    last_scroll_height: Option<u32>,
}

#[derive(Debug)]
pub struct Pager {
    policy: Policy,
    exhausted: bool,
    generation: u64,
    active: Option<Active>,
}

impl Pager {
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            exhausted: false,
            generation: 0,
            active: None,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn on_down(
        &mut self,
        selected: usize,
        len: usize,
        repeat: bool,
        modifiers_down: bool,
    ) -> Trigger {
        self.on_down_at(selected, len, repeat, modifiers_down, Instant::now())
    }

    pub(crate) fn on_down_at(
        &mut self,
        selected: usize,
        len: usize,
        repeat: bool,
        modifiers_down: bool,
        now: Instant,
    ) -> Trigger {
        if modifiers_down || len == 0 || selected.checked_add(1) != Some(len) {
            return Trigger::Ignore;
        }
        if repeat {
            return Trigger::Busy;
        }
        if self.active.is_some() {
            return Trigger::Busy;
        }
        if self.exhausted {
            return Trigger::Exhausted;
        }
        self.generation = self.generation.wrapping_add(1);
        self.active = Some(Active {
            started: now,
            anchor: selected,
            expected_next: len,
            saw_activity: false,
            announced_loading: false,
            last_scroll_height: None,
        });
        Trigger::Start
    }

    pub fn note_probe(&mut self, probe: Probe) -> ProbeEffect {
        let Some(active) = self.active.as_mut() else {
            return ProbeEffect::Continue;
        };
        let grew = matches!(
            (active.last_scroll_height, probe.scroll_height),
            (Some(prev), Some(curr)) if curr > prev.saturating_add(2)
        );
        if probe.scroll_height.is_some() {
            active.last_scroll_height = probe.scroll_height;
        }
        if probe.triggered || probe.loading || grew {
            active.saw_activity = true;
            if !active.announced_loading {
                active.announced_loading = true;
                return ProbeEffect::AnnounceLoading;
            }
            return ProbeEffect::Continue;
        }
        if probe.at_end && !active.saw_activity {
            self.active = None;
            self.exhausted = true;
            return ProbeEffect::Exhausted;
        }
        ProbeEffect::Continue
    }

    pub fn poll_timeout(&mut self) -> PollOutcome {
        self.poll_timeout_at(Instant::now())
    }

    pub(crate) fn poll_timeout_at(&mut self, now: Instant) -> PollOutcome {
        let Some(active) = self.active else {
            return PollOutcome::Pending;
        };
        let limit = if active.saw_activity {
            self.policy.active_timeout
        } else {
            self.policy.idle_timeout
        };
        if now.saturating_duration_since(active.started) >= limit {
            self.active = None;
            self.exhausted = true;
            PollOutcome::TimedOut {
                announced_loading: active.announced_loading,
            }
        } else {
            PollOutcome::Pending
        }
    }

    pub fn on_items(
        &mut self,
        new_len: usize,
        current_selected: usize,
        list_focused: bool,
    ) -> Loaded {
        self.exhausted = false;
        let Some(active) = self.active.take() else {
            return Loaded {
                advance_to: None,
                announced_loading: false,
            };
        };
        let advance_to =
            (list_focused && current_selected == active.anchor && new_len > active.expected_next)
                .then_some(active.expected_next);
        Loaded {
            advance_to,
            announced_loading: active.announced_loading,
        }
    }

    pub fn fail_exhausted(&mut self) -> bool {
        self.exhausted = true;
        self.active
            .take()
            .is_some_and(|active| active.announced_loading)
    }

    pub fn cancel(&mut self) -> bool {
        self.generation = self.generation.wrapping_add(1);
        self.active
            .take()
            .is_some_and(|active| active.announced_loading)
    }

    pub fn reset(&mut self) {
        self.active = None;
        self.exhausted = false;
        self.generation = self.generation.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_pager() -> Pager {
        Pager::new(Policy::new(Duration::from_secs(2), Duration::from_secs(8)))
    }

    #[test]
    fn ignores_non_last_empty_and_modifiers() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 0, false, false), Trigger::Ignore);
        assert_eq!(pager.on_down(0, 3, false, false), Trigger::Ignore);
        assert_eq!(pager.on_down(2, 3, false, true), Trigger::Ignore);
        assert!(pager.active.is_none());
    }

    #[test]
    fn held_down_reaching_last_item_waits_for_fresh_press() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(2, 3, true, false), Trigger::Busy);
        assert!(pager.active.is_none());
        assert_eq!(pager.on_down(2, 3, false, false), Trigger::Start);
        assert_eq!(pager.on_down(2, 3, true, false), Trigger::Busy);
        assert_eq!(pager.on_down(2, 3, false, false), Trigger::Busy);
    }

    #[test]
    fn at_end_exhausts_without_announcing_and_silences_repeats() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(4, 5, false, false), Trigger::Start);
        let effect = pager.note_probe(Probe {
            triggered: false,
            loading: false,
            at_end: true,
            scroll_height: Some(500),
        });
        assert_eq!(effect, ProbeEffect::Exhausted);
        assert!(pager.exhausted);
        assert!(pager.active.is_none());
        assert_eq!(pager.on_down(4, 5, false, false), Trigger::Exhausted);
    }

    #[test]
    fn activity_announces_once_and_upgrades_timeout() {
        let start = Instant::now();
        let mut pager = test_pager();
        assert_eq!(pager.on_down_at(1, 2, false, false, start), Trigger::Start);

        // First probe records baseline scroll height without activity.
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(400),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );

        // Growth triggers loading announcement once and upgrades timeout to active_timeout.
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(480),
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
        assert_eq!(
            pager.note_probe(Probe {
                loading: true,
                scroll_height: Some(520),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );
        // Late at_end does not short-circuit once real activity was observed.
        assert_eq!(
            pager.note_probe(Probe {
                at_end: true,
                scroll_height: Some(520),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );

        assert_eq!(
            pager.poll_timeout_at(start + Duration::from_secs(3)),
            PollOutcome::Pending
        );
        assert_eq!(
            pager.poll_timeout_at(start + Duration::from_secs(8)),
            PollOutcome::TimedOut {
                announced_loading: true
            }
        );
        assert!(pager.exhausted);
    }

    #[test]
    fn idle_timeout_expires_early_and_marks_exhausted() {
        let start = Instant::now();
        let mut pager = test_pager();
        assert_eq!(pager.on_down_at(0, 1, false, false, start), Trigger::Start);
        assert_eq!(
            pager.poll_timeout_at(start + Duration::from_secs(1)),
            PollOutcome::Pending
        );
        assert_eq!(
            pager.poll_timeout_at(start + Duration::from_secs(2)),
            PollOutcome::TimedOut {
                announced_loading: false
            }
        );
        assert!(pager.exhausted);
    }

    #[test]
    fn on_items_advances_only_when_anchored_and_focused() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(2, 3, false, false), Trigger::Start);
        assert_eq!(
            pager.on_items(6, 2, true),
            Loaded {
                advance_to: Some(3),
                announced_loading: false
            }
        );

        assert_eq!(pager.on_down(5, 6, false, false), Trigger::Start);
        assert_eq!(
            pager.note_probe(Probe {
                triggered: true,
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
        // User moved to another item.
        assert_eq!(
            pager.on_items(9, 1, true),
            Loaded {
                advance_to: None,
                announced_loading: true
            }
        );

        assert_eq!(pager.on_down(8, 9, false, false), Trigger::Start);
        // List lost focus (e.g., detail view opened).
        assert_eq!(
            pager.on_items(12, 8, false),
            Loaded {
                advance_to: None,
                announced_loading: false
            }
        );
    }

    #[test]
    fn cancel_preserves_exhausted_and_bumps_generation_while_reset_clears() {
        let mut pager = test_pager();
        let g0 = pager.generation();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        let g1 = pager.generation();
        assert_ne!(g0, g1);

        assert_eq!(
            pager.note_probe(Probe {
                triggered: true,
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
        assert!(pager.cancel());
        assert_ne!(pager.generation(), g1);
        assert!(!pager.exhausted);

        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert!(!pager.fail_exhausted());
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Exhausted);
        assert!(!pager.cancel());
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Exhausted);

        pager.reset();
        assert!(!pager.exhausted);
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
    }

    #[test]
    fn ignores_unselected_usize_max_without_overflow() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(usize::MAX, 5, false, false), Trigger::Ignore);
        assert_eq!(pager.on_down(usize::MAX, 0, false, false), Trigger::Ignore);
        assert!(pager.active.is_none());
    }

    #[test]
    fn on_items_handles_shorter_or_unchanged_list_safely() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(4, 5, false, false), Trigger::Start);
        assert_eq!(
            pager.on_items(5, 4, true),
            Loaded {
                advance_to: None,
                announced_loading: false
            }
        );
        assert!(!pager.exhausted);

        assert_eq!(pager.on_down(4, 5, false, false), Trigger::Start);
        assert_eq!(
            pager.on_items(3, 2, true),
            Loaded {
                advance_to: None,
                announced_loading: false
            }
        );
        assert!(pager.active.is_none());
        assert!(!pager.exhausted);
    }

    #[test]
    fn on_items_without_active_clears_exhausted() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert!(!pager.fail_exhausted());
        assert!(pager.exhausted);
        assert_eq!(
            pager.on_items(2, 0, true),
            Loaded {
                advance_to: None,
                announced_loading: false
            }
        );
        assert!(!pager.exhausted);
    }

    #[test]
    fn note_probe_when_idle_does_not_exhaust() {
        let mut pager = test_pager();
        let effect = pager.note_probe(Probe {
            at_end: true,
            ..Probe::default()
        });
        assert_eq!(effect, ProbeEffect::Continue);
        assert!(!pager.exhausted);
    }

    #[test]
    fn scroll_height_growth_threshold_and_none_preservation() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(400),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(402),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );

        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(400),
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: None,
                ..Probe::default()
            }),
            ProbeEffect::Continue
        );
        assert_eq!(
            pager.note_probe(Probe {
                scroll_height: Some(403),
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
    }

    #[test]
    fn activity_beats_at_end_in_same_probe() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert_eq!(
            pager.note_probe(Probe {
                triggered: true,
                at_end: true,
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
        assert!(!pager.exhausted);
        assert!(pager.active.is_some());
    }

    #[test]
    fn fail_exhausted_returns_true_when_loading_was_announced() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        assert_eq!(
            pager.note_probe(Probe {
                loading: true,
                ..Probe::default()
            }),
            ProbeEffect::AnnounceLoading
        );
        assert!(pager.fail_exhausted());
        assert!(pager.exhausted);
    }

    #[test]
    fn poll_timeout_is_pending_when_inactive_or_after_cancel_and_fail() {
        let now = Instant::now();
        let mut pager = test_pager();
        assert_eq!(
            pager.poll_timeout_at(now + Duration::from_secs(60)),
            PollOutcome::Pending
        );
        assert_eq!(pager.on_down_at(0, 1, false, false, now), Trigger::Start);
        pager.cancel();
        assert_eq!(
            pager.poll_timeout_at(now + Duration::from_secs(60)),
            PollOutcome::Pending
        );
        assert_eq!(pager.on_down_at(0, 1, false, false, now), Trigger::Start);
        pager.fail_exhausted();
        assert_eq!(
            pager.poll_timeout_at(now + Duration::from_secs(60)),
            PollOutcome::Pending
        );
    }

    #[test]
    fn held_down_when_exhausted_never_restarts() {
        let mut pager = test_pager();
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Start);
        pager.fail_exhausted();
        assert_eq!(pager.on_down(0, 1, true, false), Trigger::Busy);
        assert_eq!(pager.on_down(0, 1, false, false), Trigger::Exhausted);
        assert!(pager.active.is_none());
    }
}
