//! Plain data structures shared by the database, tracker and UI layers.

#[derive(Debug, Clone, Default)]
pub struct AppUsage {
    pub app_id: String,
    pub name: String,
    pub exe_path: Option<String>,
    pub foreground_secs: i64,
    pub background_secs: i64,
    pub sessions: i64,
    pub last_seen: i64,
    pub icon_png: Option<Vec<u8>>,
}

impl AppUsage {
    pub fn total_secs(&self) -> i64 {
        self.foreground_secs + self.background_secs
    }
}

#[derive(Debug, Clone, Default)]
pub struct DayTotal {
    pub day: String,
    pub foreground_secs: i64,
    pub background_secs: i64,
}

impl DayTotal {
    pub fn total_secs(&self) -> i64 {
        self.foreground_secs + self.background_secs
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionRow {
    pub id: i64,
    pub app_id: String,
    pub name: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub foreground_secs: i64,
    pub background_secs: i64,
    pub icon_png: Option<Vec<u8>>,
}

impl SessionRow {
    pub fn total_secs(&self) -> i64 {
        self.foreground_secs + self.background_secs
    }
}

/// Aggregate for a single app on a single day.
#[derive(Debug, Clone, Default)]
pub struct AppDaily {
    pub foreground_secs: i64,
    pub background_secs: i64,
}

impl AppDaily {
    pub fn total_secs(&self) -> i64 {
        self.foreground_secs + self.background_secs
    }
}

/// A single tracked application, as identified by the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub app_id: String,
    pub name: String,
    pub exe_path: Option<String>,
}
