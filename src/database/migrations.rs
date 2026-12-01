//! Schema migrations. Each migration is applied exactly once, tracked by
//! `PRAGMA user_version`.

use rusqlite::{Connection, Result};

const MIGRATIONS: &[&str] = &[
    // v1 — initial schema
    r#"
    CREATE TABLE IF NOT EXISTS apps (
        id          INTEGER PRIMARY KEY,
        app_id      TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL,
        exe_path    TEXT,
        icon_png    BLOB,
        last_seen   INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE IF NOT EXISTS sessions (
        id              INTEGER PRIMARY KEY,
        app_id          TEXT NOT NULL,
        start_ts        INTEGER NOT NULL,
        end_ts          INTEGER NOT NULL,
        foreground_secs INTEGER NOT NULL DEFAULT 0,
        background_secs INTEGER NOT NULL DEFAULT 0,
        day             TEXT NOT NULL
    );

    CREATE TABLE IF NOT EXISTS hourly (
        day             TEXT NOT NULL,
        hour            INTEGER NOT NULL,
        app_id          TEXT NOT NULL,
        foreground_secs INTEGER NOT NULL DEFAULT 0,
        background_secs INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (day, hour, app_id)
    );

    CREATE INDEX IF NOT EXISTS idx_sessions_day ON sessions(day);
    CREATE INDEX IF NOT EXISTS idx_sessions_start ON sessions(start_ts);
    CREATE INDEX IF NOT EXISTS idx_sessions_app ON sessions(app_id, start_ts);
    CREATE INDEX IF NOT EXISTS idx_hourly_day ON hourly(day);
    CREATE INDEX IF NOT EXISTS idx_apps_name ON apps(name);
    "#,
];

pub fn run(conn: &Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let target = MIGRATIONS.len() as i64;

    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        conn.execute_batch("BEGIN;")?;
        match conn.execute_batch(sql) {
            Ok(()) => {
                conn.execute_batch(&format!("PRAGMA user_version = {version};"))?;
                conn.execute_batch("COMMIT;")?;
            }
            Err(err) => {
                let _ = conn.execute_batch("ROLLBACK;");
                return Err(err);
            }
        }
        log::info!("Applied database migration v{version}");
    }

    debug_assert!(current <= target);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn).unwrap();
        run(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
    }
}
