//! SQLite storage layer. Written by the tracker thread, read concurrently by the
//! UI thread through a second connection (WAL mode).

use super::migrations;
use super::models::{AppDaily, AppUsage, DayTotal, SessionRow};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub struct Database {
    conn: Connection,
    path: Option<std::path::PathBuf>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating data directory {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening database {}", path.display()))?;
        Self::configure(&conn)?;
        migrations::run(&conn)?;
        Ok(Self {
            conn,
            path: Some(path.to_path_buf()),
        })
    }

    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::configure(&conn)?;
        migrations::run(&conn)?;
        Ok(Self { conn, path: None })
    }

    fn configure(conn: &Connection) -> Result<()> {
        conn.busy_timeout(Duration::from_secs(5))?;
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        conn.execute_batch(
            "PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;
             PRAGMA temp_store=MEMORY;
             PRAGMA cache_size=-4000;",
        )?;
        Ok(())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn upsert_app(
        &self,
        app_id: &str,
        name: &str,
        exe_path: Option<&str>,
        icon_png: Option<&[u8]>,
        now: i64,
    ) -> Result<i64> {
        let id = self.conn.query_row(
            "INSERT INTO apps (app_id, name, exe_path, icon_png, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(app_id) DO UPDATE SET
                 name = excluded.name,
                 exe_path = COALESCE(excluded.exe_path, apps.exe_path),
                 icon_png = COALESCE(excluded.icon_png, apps.icon_png),
                 last_seen = excluded.last_seen
             RETURNING id",
            params![app_id, name, exe_path, icon_png, now],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn store_icon(&self, app_id: &str, icon_png: &[u8]) -> Result<()> {
        self.conn.execute(
            "UPDATE apps SET icon_png = ?2 WHERE app_id = ?1",
            params![app_id, icon_png],
        )?;
        Ok(())
    }

    pub fn icon_for(&self, app_id: &str) -> Result<Option<Vec<u8>>> {
        let blob = self
            .conn
            .query_row(
                "SELECT icon_png FROM apps WHERE app_id = ?1",
                params![app_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(blob)
    }

    pub fn icons(&self) -> Result<HashMap<String, Vec<u8>>> {
        let mut stmt = self
            .conn
            .prepare("SELECT app_id, icon_png FROM apps WHERE icon_png IS NOT NULL")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, png) = row?;
            map.insert(id, png);
        }
        Ok(map)
    }

    pub fn insert_span(&self, app_id: &str, start_ts: i64, day: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO sessions (app_id, start_ts, end_ts, foreground_secs, background_secs, day)
             VALUES (?1, ?2, ?2, 0, 0, ?3)",
            params![app_id, start_ts, day],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_span(
        &self,
        id: i64,
        end_ts: i64,
        foreground_secs: f64,
        background_secs: f64,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions
             SET end_ts = ?2, foreground_secs = ?3, background_secs = ?4
             WHERE id = ?1",
            params![
                id,
                end_ts,
                foreground_secs.round() as i64,
                background_secs.round() as i64
            ],
        )?;
        Ok(())
    }

    pub fn add_hourly(
        &self,
        day: &str,
        hour: u32,
        app_id: &str,
        foreground_secs: f64,
        background_secs: f64,
    ) -> Result<()> {
        if foreground_secs < 0.5 && background_secs < 0.5 {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO hourly (day, hour, app_id, foreground_secs, background_secs)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(day, hour, app_id) DO UPDATE SET
                 foreground_secs = foreground_secs + excluded.foreground_secs,
                 background_secs = background_secs + excluded.background_secs",
            params![
                day,
                hour,
                app_id,
                foreground_secs.round() as i64,
                background_secs.round() as i64
            ],
        )?;
        Ok(())
    }

    pub fn apps_between(&self, start_day: &str, end_day: &str) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.app_id, a.name, a.exe_path,
                    COALESCE(SUM(s.foreground_secs), 0),
                    COALESCE(SUM(s.background_secs), 0),
                    COUNT(*),
                    COALESCE(MAX(s.end_ts), 0),
                    a.icon_png
             FROM sessions s
             JOIN apps a ON a.app_id = s.app_id
             WHERE s.day BETWEEN ?1 AND ?2
             GROUP BY s.app_id
             ORDER BY (SUM(s.foreground_secs) + SUM(s.background_secs)) DESC",
        )?;
        let rows = stmt.query_map(params![start_day, end_day], |row| {
            Ok(AppUsage {
                app_id: row.get(0)?,
                name: row.get(1)?,
                exe_path: row.get(2)?,
                foreground_secs: row.get(3)?,
                background_secs: row.get(4)?,
                sessions: row.get(5)?,
                last_seen: row.get(6)?,
                icon_png: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn day_totals(&self, start_day: &str, end_day: &str) -> Result<Vec<DayTotal>> {
        let mut stmt = self.conn.prepare(
            "SELECT day,
                    COALESCE(SUM(foreground_secs), 0),
                    COALESCE(SUM(background_secs), 0)
             FROM sessions
             WHERE day BETWEEN ?1 AND ?2
             GROUP BY day
             ORDER BY day ASC",
        )?;
        let rows = stmt.query_map(params![start_day, end_day], |row| {
            Ok(DayTotal {
                day: row.get(0)?,
                foreground_secs: row.get(1)?,
                background_secs: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn hourly_for_day(&self, day: &str) -> Result<[(i64, i64); 24]> {
        let mut out = [(0i64, 0i64); 24];
        let mut stmt = self.conn.prepare(
            "SELECT hour,
                    COALESCE(SUM(foreground_secs), 0),
                    COALESCE(SUM(background_secs), 0)
             FROM hourly
             WHERE day = ?1
             GROUP BY hour",
        )?;
        let rows = stmt.query_map(params![day], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (hour, fg, bg) = row?;
            if (0..24).contains(&hour) {
                out[hour as usize] = (fg, bg);
            }
        }
        Ok(out)
    }

    pub fn sessions_for_day(&self, day: &str) -> Result<Vec<SessionRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.app_id, a.name, s.start_ts, s.end_ts,
                    s.foreground_secs, s.background_secs, a.icon_png
             FROM sessions s
             JOIN apps a ON a.app_id = s.app_id
             WHERE s.day = ?1 AND (s.foreground_secs + s.background_secs) > 0
             ORDER BY s.start_ts ASC",
        )?;
        let rows = stmt.query_map(params![day], |row| {
            Ok(SessionRow {
                id: row.get(0)?,
                app_id: row.get(1)?,
                name: row.get(2)?,
                start_ts: row.get(3)?,
                end_ts: row.get(4)?,
                foreground_secs: row.get(5)?,
                background_secs: row.get(6)?,
                icon_png: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn app_daily(&self, app_id: &str, start_day: &str, end_day: &str) -> Result<Vec<DayTotal>> {
        let mut stmt = self.conn.prepare(
            "SELECT day,
                    COALESCE(SUM(foreground_secs), 0),
                    COALESCE(SUM(background_secs), 0)
             FROM sessions
             WHERE app_id = ?1 AND day BETWEEN ?2 AND ?3
             GROUP BY day
             ORDER BY day ASC",
        )?;
        let rows = stmt.query_map(params![app_id, start_day, end_day], |row| {
            Ok(DayTotal {
                day: row.get(0)?,
                foreground_secs: row.get(1)?,
                background_secs: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn app_daily_for(&self, app_id: &str, day: &str) -> Result<AppDaily> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(SUM(foreground_secs), 0), COALESCE(SUM(background_secs), 0)
             FROM sessions WHERE app_id = ?1 AND day = ?2",
        )?;
        let daily = stmt.query_row(params![app_id, day], |row| {
            Ok(AppDaily {
                foreground_secs: row.get(0)?,
                background_secs: row.get(1)?,
            })
        })?;
        Ok(daily)
    }

    /// Sum of foreground/background seconds for an inclusive day range.
    pub fn totals_between(&self, start_day: &str, end_day: &str) -> Result<(i64, i64)> {
        let totals = self.conn.query_row(
            "SELECT COALESCE(SUM(foreground_secs), 0), COALESCE(SUM(background_secs), 0)
             FROM sessions WHERE day BETWEEN ?1 AND ?2",
            params![start_day, end_day],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(totals)
    }

    pub fn known_apps(&self, limit: usize) -> Result<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.app_id, a.name, a.exe_path, 0, 0, 0, a.last_seen, a.icon_png
             FROM apps a
             ORDER BY a.last_seen DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(AppUsage {
                app_id: row.get(0)?,
                name: row.get(1)?,
                exe_path: row.get(2)?,
                foreground_secs: 0,
                background_secs: 0,
                sessions: 0,
                last_seen: row.get(6)?,
                icon_png: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn session_count(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM sessions WHERE foreground_secs + background_secs > 0",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn purge_before(&self, day: &str) -> Result<usize> {
        let removed = self
            .conn
            .execute("DELETE FROM sessions WHERE day < ?1", params![day])?;
        self.conn
            .execute("DELETE FROM hourly WHERE day < ?1", params![day])?;
        self.conn.execute(
            "DELETE FROM apps WHERE app_id NOT IN (SELECT DISTINCT app_id FROM sessions)",
            [],
        )?;
        Ok(removed)
    }

    pub fn delete_all(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM sessions; DELETE FROM hourly; DELETE FROM apps; VACUUM;")?;
        Ok(())
    }

    pub fn vacuum(&self) -> Result<()> {
        self.conn.execute_batch("VACUUM;")?;
        Ok(())
    }

    pub fn size_bytes(&self) -> u64 {
        match self.path() {
            Some(path) => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            None => 0,
        }
    }

    pub fn checkpoint(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> Database {
        let db = Database::in_memory().unwrap();
        db.upsert_app(
            "c:\\apps\\code.exe",
            "Visual Studio Code",
            Some("c:\\apps\\code.exe"),
            None,
            1_700_000_000,
        )
        .unwrap();
        db.upsert_app(
            "c:\\apps\\chrome.exe",
            "Google Chrome",
            Some("c:\\apps\\chrome.exe"),
            None,
            1_700_000_000,
        )
        .unwrap();
        let a = db
            .insert_span("c:\\apps\\code.exe", 1_700_000_000, "2026-11-30")
            .unwrap();
        db.update_span(a, 1_700_000_100, 70.0, 30.0).unwrap();
        let b = db
            .insert_span("c:\\apps\\chrome.exe", 1_700_000_200, "2026-11-30")
            .unwrap();
        db.update_span(b, 1_700_000_400, 40.0, 160.0).unwrap();
        let c = db
            .insert_span("c:\\apps\\chrome.exe", 1_700_100_000, "2026-12-01")
            .unwrap();
        db.update_span(c, 1_700_100_060, 60.0, 0.0).unwrap();
        db
    }

    #[test]
    fn aggregates_per_app_and_day() {
        let db = seeded();
        let apps = db.apps_between("2026-11-30", "2026-12-01").unwrap();
        assert_eq!(apps.len(), 2);
        let chrome = apps.iter().find(|a| a.name == "Google Chrome").unwrap();
        assert_eq!(chrome.foreground_secs, 100);
        assert_eq!(chrome.background_secs, 160);
        assert_eq!(chrome.sessions, 2);

        let days = db.day_totals("2026-11-30", "2026-12-01").unwrap();
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].total_secs(), 300);
        assert_eq!(days[1].total_secs(), 60);
    }

    #[test]
    fn icon_roundtrip_and_hourly() {
        let db = seeded();
        db.store_icon("c:\\apps\\code.exe", &[1, 2, 3]).unwrap();
        assert_eq!(
            db.icon_for("c:\\apps\\code.exe").unwrap().unwrap(),
            vec![1, 2, 3]
        );
        db.add_hourly("2026-11-30", 9, "c:\\apps\\code.exe", 12.4, 3.2)
            .unwrap();
        db.add_hourly("2026-11-30", 9, "c:\\apps\\code.exe", 7.6, 0.0)
            .unwrap();
        let hourly = db.hourly_for_day("2026-11-30").unwrap();
        assert_eq!(hourly[9], (20, 3));
    }

    #[test]
    fn purge_removes_old_days_and_orphan_apps() {
        let db = seeded();
        let removed = db.purge_before("2026-12-01").unwrap();
        assert_eq!(removed, 2);
        let known = db.known_apps(10).unwrap();
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].name, "Google Chrome");
    }
}
