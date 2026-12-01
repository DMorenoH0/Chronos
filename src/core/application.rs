//! Application-level view models shared by the tracker and the UI.

use crate::database::models::AppUsage;

/// A live application session, used for real-time UI updates.
#[derive(Debug, Clone)]
pub struct LiveApp {
    pub app_id: String,
    pub name: String,
    pub foreground_secs: f64,
    pub background_secs: f64,
    pub is_foreground: bool,
}

impl LiveApp {
    pub fn total_secs(&self) -> f64 {
        self.foreground_secs + self.background_secs
    }
}

/// Merges live session data into database rows without double counting.
///
/// The database lags behind by the flush interval; live values are always at
/// least as recent, so `max` is the correct combination. Applications that only
/// exist in the live state yet are appended so they appear immediately.
pub fn merge_live(usage: &mut Vec<AppUsage>, live: &[LiveApp]) {
    for app in live {
        if let Some(row) = usage.iter_mut().find(|row| row.app_id == app.app_id) {
            row.foreground_secs = row.foreground_secs.max(app.foreground_secs.round() as i64);
            row.background_secs = row.background_secs.max(app.background_secs.round() as i64);
        } else {
            usage.push(AppUsage {
                app_id: app.app_id.clone(),
                name: app.name.clone(),
                exe_path: None,
                foreground_secs: app.foreground_secs.round() as i64,
                background_secs: app.background_secs.round() as i64,
                sessions: 1,
                last_seen: 0,
                icon_png: None,
            });
        }
    }
    usage.sort_by_key(|row| std::cmp::Reverse(row.total_secs()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_values_never_reduce_persisted_totals() {
        let mut usage = vec![AppUsage {
            app_id: "a".into(),
            name: "A".into(),
            foreground_secs: 120,
            background_secs: 30,
            sessions: 3,
            ..Default::default()
        }];
        let live = vec![LiveApp {
            app_id: "a".into(),
            name: "A".into(),
            foreground_secs: 2.0,
            background_secs: 1.0,
            is_foreground: true,
        }];
        merge_live(&mut usage, &live);
        assert_eq!(usage[0].foreground_secs, 120);
        assert_eq!(usage[0].background_secs, 30);
    }

    #[test]
    fn new_live_apps_are_added() {
        let mut usage = Vec::new();
        let live = vec![LiveApp {
            app_id: "b".into(),
            name: "B".into(),
            foreground_secs: 5.0,
            background_secs: 0.0,
            is_foreground: true,
        }];
        merge_live(&mut usage, &live);
        assert_eq!(usage.len(), 1);
        assert_eq!(usage[0].name, "B");
    }
}
