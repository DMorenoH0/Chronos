//! Session accumulation engine.
//!
//! Pure time accounting with no OS or database dependencies, which makes the
//! accuracy-critical logic unit-testable:
//!
//! * every tracked application accumulates foreground and background time;
//! * background time only accrues for apps that are still open *and* were
//!   already part of the current session (never-focused apps cannot inflate it);
//! * spans survive short absences (minimize / hide to tray) via a grace period;
//! * a single tick can never add more than a few seconds, so sleep/hibernate
//!   gaps are not counted;
//! * sessions are split at local midnight.

use chrono::{Local, NaiveDate, TimeZone, Timelike};
use std::collections::{HashMap, HashSet};

/// Maximum time a single tick may contribute. Anything larger is a clock jump
/// or a suspended machine, never real usage.
pub const MAX_TICK_SECONDS: f64 = 5.0;

#[derive(Debug, Clone)]
pub struct Span {
    pub app_id: String,
    pub name: String,
    pub day: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub foreground: f64,
    pub background: f64,
    pub last_seen: i64,
}

impl Span {
    pub fn total(&self) -> f64 {
        self.foreground + self.background
    }
}

#[derive(Debug, Clone)]
pub enum SpanEvent {
    Started(Span),
    Closed(Span),
}

#[derive(Debug, Clone, Default)]
pub struct AppDelta {
    pub app_id: String,
    pub day: String,
    pub hour: u32,
    pub foreground: f64,
    pub background: f64,
}

#[derive(Debug, Default)]
pub struct TickOutcome {
    pub events: Vec<SpanEvent>,
    pub deltas: Vec<AppDelta>,
}

pub fn local_day(ts: i64) -> NaiveDate {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.date_naive())
        .unwrap_or_else(|| Local::now().date_naive())
}

pub fn local_hour(ts: i64) -> u32 {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.hour())
        .unwrap_or(0)
}

pub fn day_string(ts: i64) -> String {
    local_day(ts).format("%Y-%m-%d").to_string()
}

pub struct SessionTracker {
    spans: HashMap<String, Span>,
    last_tick: i64,
    last_day: NaiveDate,
    /// Totals of spans already closed today (kept in memory for instant KPIs).
    closed_today_foreground: f64,
    closed_today_background: f64,
}

impl SessionTracker {
    pub fn new(now: i64) -> Self {
        Self {
            spans: HashMap::new(),
            last_tick: now,
            last_day: local_day(now),
            closed_today_foreground: 0.0,
            closed_today_background: 0.0,
        }
    }

    pub fn set_closed_totals(&mut self, foreground: f64, background: f64) {
        self.closed_today_foreground = foreground;
        self.closed_today_background = background;
    }

    pub fn spans(&self) -> impl Iterator<Item = &Span> {
        self.spans.values()
    }

    pub fn today_totals(&self) -> (f64, f64) {
        let mut foreground = self.closed_today_foreground;
        let mut background = self.closed_today_background;
        for span in self.spans.values() {
            foreground += span.foreground;
            background += span.background;
        }
        (foreground, background)
    }

    /// Advances the clock without attributing time (idle, pause, lock).
    pub fn skip_time(&mut self, now: i64) {
        self.last_tick = now;
    }

    /// Closes every open span at `now` (used for lock/suspend/pause/shutdown).
    pub fn close_all(&mut self, now: i64) -> Vec<SpanEvent> {
        let today = local_day(now);
        let mut events = Vec::new();
        for (_, mut span) in self.spans.drain() {
            span.end_ts = now.max(span.end_ts);
            if local_day(span.end_ts) == today {
                self.closed_today_foreground += span.foreground;
                self.closed_today_background += span.background;
            }
            events.push(SpanEvent::Closed(span));
        }
        self.last_tick = now;
        events
    }

    /// Re-attributes midnight-crossing sessions.
    fn roll_over_day(&mut self, now: i64) -> Vec<SpanEvent> {
        let mut events = Vec::new();
        let new_day = local_day(now);
        if new_day == self.last_day {
            return events;
        }
        let active: Vec<(String, String)> = self
            .spans
            .values()
            .map(|span| (span.app_id.clone(), span.name.clone()))
            .collect();
        for (_, mut span) in self.spans.drain() {
            span.end_ts = now.max(span.end_ts);
            events.push(SpanEvent::Closed(span));
        }
        self.closed_today_foreground = 0.0;
        self.closed_today_background = 0.0;
        self.last_day = new_day;
        let day = day_string(now);
        for (app_id, name) in active {
            let span = Span {
                app_id: app_id.clone(),
                name,
                day: day.clone(),
                start_ts: now,
                end_ts: now,
                foreground: 0.0,
                background: 0.0,
                last_seen: now,
            };
            self.spans.insert(app_id, span.clone());
            events.push(SpanEvent::Started(span));
        }
        events
    }

    /// Core accounting step.
    ///
    /// * `foreground` — currently focused app (id, display name).
    /// * `open` — apps that currently have at least one visible window.
    /// * `count_time` — false while paused/locked/idle (sessions stay open, but
    ///   no time is added).
    pub fn update(
        &mut self,
        now: i64,
        foreground: Option<(&str, &str)>,
        open: &HashSet<String>,
        grace_secs: i64,
        count_time: bool,
    ) -> TickOutcome {
        let mut outcome = TickOutcome::default();
        outcome.events.extend(self.roll_over_day(now));

        let elapsed = (now - self.last_tick) as f64;
        self.last_tick = now;
        let dt = if count_time && elapsed > 0.0 {
            elapsed.min(MAX_TICK_SECONDS)
        } else {
            0.0
        };

        let foreground_id = foreground.map(|(id, _)| id);
        let mut deltas: HashMap<String, AppDelta> = HashMap::new();
        let hour = local_hour(now);
        let day = day_string(now);

        for span in self.spans.values_mut() {
            let is_foreground = foreground_id == Some(span.app_id.as_str());
            let is_open = open.contains(&span.app_id);
            if !is_foreground && !is_open {
                continue;
            }
            span.last_seen = now;
            if dt <= 0.0 {
                continue;
            }
            if is_foreground {
                span.foreground += dt;
            } else {
                span.background += dt;
            }
            span.end_ts = now;
            let entry = deltas
                .entry(span.app_id.clone())
                .or_insert_with(|| AppDelta {
                    app_id: span.app_id.clone(),
                    day: day.clone(),
                    hour,
                    ..Default::default()
                });
            if is_foreground {
                entry.foreground += dt;
            } else {
                entry.background += dt;
            }
        }

        if let Some((id, name)) = foreground {
            if !self.spans.contains_key(id) {
                let mut span = Span {
                    app_id: id.to_string(),
                    name: name.to_string(),
                    day: day.clone(),
                    start_ts: now,
                    end_ts: now,
                    foreground: 0.0,
                    background: 0.0,
                    last_seen: now,
                };
                // The first tick of a new session also represents real usage.
                if dt > 0.0 {
                    span.foreground += dt;
                    let entry = deltas
                        .entry(span.app_id.clone())
                        .or_insert_with(|| AppDelta {
                            app_id: span.app_id.clone(),
                            day: day.clone(),
                            hour,
                            ..Default::default()
                        });
                    entry.foreground += dt;
                }
                self.spans.insert(id.to_string(), span.clone());
                outcome.events.push(SpanEvent::Started(span));
            }
        }

        // Close spans that disappeared for longer than the grace period.
        let expired: Vec<String> = self
            .spans
            .iter()
            .filter(|(id, span)| {
                let is_foreground = foreground_id == Some(id.as_str());
                !is_foreground && !open.contains(*id) && now - span.last_seen > grace_secs
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            if let Some(span) = self.spans.remove(&id) {
                if local_day(now) == local_day(span.end_ts) {
                    self.closed_today_foreground += span.foreground;
                    self.closed_today_background += span.background;
                }
                outcome.events.push(SpanEvent::Closed(span));
            }
        }

        outcome.deltas = deltas.into_values().collect();
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn foreground_and_background_are_separated() {
        let mut tracker = SessionTracker::new(1_000);
        let a = "app:a";
        let b = "app:b";
        // A is focused, B is open in the background but has no session yet.
        let out = tracker.update(1_001, Some((a, "A")), &set(&[a, b]), 120, true);
        assert_eq!(out.events.len(), 1);
        assert_eq!(tracker.spans().count(), 1);

        // B gets focus for 2 seconds: A moves to background.
        tracker.update(1_003, Some((b, "B")), &set(&[a, b]), 120, true);
        let spans: HashMap<_, _> = tracker
            .spans()
            .map(|s| (s.app_id.clone(), s.clone()))
            .collect();
        assert_eq!(spans[a].foreground, 1.0);
        assert_eq!(spans[a].background, 2.0);
        assert_eq!(spans[b].foreground, 2.0);
        assert_eq!(spans[b].background, 0.0);
    }

    #[test]
    fn background_only_counts_for_started_apps() {
        let mut tracker = SessionTracker::new(0);
        let a = "a";
        let b = "b";
        tracker.update(1, Some((a, "A")), &set(&[a, b]), 120, true);
        for t in 2..10 {
            tracker.update(t, Some((a, "A")), &set(&[a, b]), 120, true);
        }
        assert_eq!(tracker.spans().count(), 1);
        let totals = tracker.today_totals();
        assert_eq!(totals.1, 0.0);
    }

    #[test]
    fn grace_period_keeps_minimized_apps_open() {
        let mut tracker = SessionTracker::new(100);
        let a = "a";
        tracker.update(101, Some((a, "A")), &set(&[a]), 30, true);
        // Window disappears (minimized to tray): still within grace.
        tracker.update(111, None, &set(&[]), 30, true);
        assert_eq!(tracker.spans().count(), 1);
        let out = tracker.update(140, None, &set(&[]), 30, true);
        assert_eq!(tracker.spans().count(), 0);
        assert!(matches!(out.events[0], SpanEvent::Closed(_)));
    }

    #[test]
    fn huge_gaps_are_capped() {
        let mut tracker = SessionTracker::new(0);
        let a = "a";
        tracker.update(1, Some((a, "A")), &set(&[a]), 120, true);
        // Machine slept for one hour.
        tracker.update(3_601, Some((a, "A")), &set(&[a]), 120, true);
        let span = tracker.spans().next().unwrap();
        assert!(span.foreground <= MAX_TICK_SECONDS + 1.0);
    }

    #[test]
    fn paused_ticks_do_not_count_but_keep_spans() {
        let mut tracker = SessionTracker::new(0);
        let a = "a";
        tracker.update(1, Some((a, "A")), &set(&[a]), 120, true);
        tracker.update(2, Some((a, "A")), &set(&[a]), 120, false);
        let span = tracker.spans().next().unwrap();
        assert_eq!(span.foreground, 1.0);
        assert_eq!(tracker.spans().count(), 1);
    }

    #[test]
    fn close_all_finishes_open_sessions() {
        let mut tracker = SessionTracker::new(0);
        let a = "a";
        tracker.update(1, Some((a, "A")), &set(&[a]), 120, true);
        let events = tracker.close_all(5);
        assert_eq!(events.len(), 1);
        assert!(tracker.spans().next().is_none());
    }

    #[test]
    fn today_totals_include_closed_sessions() {
        let mut tracker = SessionTracker::new(1_700_000_000);
        tracker.set_closed_totals(100.0, 50.0);
        let totals = tracker.today_totals();
        assert_eq!(totals, (100.0, 50.0));
    }
}
