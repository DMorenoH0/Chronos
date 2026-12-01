//! Presentation-independent statistics helpers.

use crate::database::models::DayTotal;
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};

/// `3725` -> `1 h 2 min`; `45` -> `45 s`; `0` -> `0 min`.
pub fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as i64;
    if total < 60 {
        return format!("{total} s");
    }
    let minutes = total / 60;
    let hours = minutes / 60;
    let rest_minutes = minutes % 60;
    if hours == 0 {
        format!("{minutes} min")
    } else if rest_minutes == 0 {
        format!("{hours} h")
    } else {
        format!("{hours} h {rest_minutes} min")
    }
}

/// Short duration for axes/labels: `2h`, `45m`, `12s`.
pub fn format_short(secs: f64) -> String {
    let total = secs.max(0.0).round() as i64;
    if total < 60 {
        format!("{total}s")
    } else if total < 3600 {
        format!("{}m", total / 60)
    } else {
        let hours = total as f64 / 3600.0;
        if hours < 10.0 {
            format!("{hours:.1}h")
        } else {
            format!("{:.0}h", hours)
        }
    }
}

pub fn format_clock(ts: i64) -> String {
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".into())
}

pub fn format_clock_long(ts: i64) -> String {
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "--:--".into())
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn day_string(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub fn parse_day(day: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()
}

pub fn days_back(from: NaiveDate, days: i64) -> NaiveDate {
    from - Duration::days(days.max(0))
}

/// Inclusive list of the last `days` dates ending at `end`.
pub fn date_range(end: NaiveDate, days: i64) -> Vec<NaiveDate> {
    let count = days.max(1);
    (0..count)
        .rev()
        .map(|offset| end - Duration::days(offset))
        .collect()
}

/// Fills missing days so charts always render a continuous timeline.
pub fn fill_days(days: &[NaiveDate], totals: &[DayTotal]) -> Vec<DayTotal> {
    let map: std::collections::HashMap<&str, &DayTotal> =
        totals.iter().map(|d| (d.day.as_str(), d)).collect();
    days.iter()
        .map(|date| {
            let key = day_string(*date);
            map.get(key.as_str())
                .map(|day| (*day).clone())
                .unwrap_or(DayTotal {
                    day: key,
                    foreground_secs: 0,
                    background_secs: 0,
                })
        })
        .collect()
}

pub fn percent(value: f64, total: f64) -> f32 {
    if total <= 0.0 {
        0.0
    } else {
        ((value / total) * 100.0).clamp(0.0, 100.0) as f32
    }
}

pub fn month_grid(year: i32, month: u32) -> Vec<Option<NaiveDate>> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(|| today());
    let days_in_month = match month {
        12 => NaiveDate::from_ymd_opt(year + 1, 1, 1),
        _ => NaiveDate::from_ymd_opt(year, month + 1, 1),
    }
    .and_then(|next| next.pred_opt())
    .map(|last| last.day())
    .unwrap_or(30);

    // Monday-first calendar.
    let weekday_offset = first.weekday().num_days_from_monday();
    let mut cells = Vec::with_capacity(42);
    for _ in 0..weekday_offset {
        cells.push(None);
    }
    for day in 1..=days_in_month {
        cells.push(NaiveDate::from_ymd_opt(year, month, day));
    }
    while cells.len() % 7 != 0 {
        cells.push(None);
    }
    cells
}

pub fn weekday_label(date: NaiveDate) -> &'static str {
    match date.weekday().num_days_from_monday() {
        0 => "Lun",
        1 => "Mar",
        2 => "Mié",
        3 => "Jue",
        4 => "Vie",
        5 => "Sáb",
        _ => "Dom",
    }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Enero",
        2 => "Febrero",
        3 => "Marzo",
        4 => "Abril",
        5 => "Mayo",
        6 => "Junio",
        7 => "Julio",
        8 => "Agosto",
        9 => "Septiembre",
        10 => "Octubre",
        11 => "Noviembre",
        _ => "Diciembre",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_human_readable() {
        assert_eq!(format_duration(0.0), "0 s");
        assert_eq!(format_duration(59.0), "59 s");
        assert_eq!(format_duration(60.0), "1 min");
        assert_eq!(format_duration(3600.0), "1 h");
        assert_eq!(format_duration(3725.0), "1 h 2 min");
        assert_eq!(format_short(7200.0), "2.0h");
    }

    #[test]
    fn date_range_is_inclusive_and_ordered() {
        let end = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let days = date_range(end, 7);
        assert_eq!(days.len(), 7);
        assert_eq!(days[6], end);
        assert_eq!(days[0], NaiveDate::from_ymd_opt(2026, 11, 25).unwrap());
    }

    #[test]
    fn missing_days_are_filled() {
        let days = vec![
            NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
        ];
        let totals = vec![DayTotal {
            day: "2026-12-02".into(),
            foreground_secs: 10,
            background_secs: 5,
        }];
        let filled = fill_days(&days, &totals);
        assert_eq!(filled.len(), 2);
        assert_eq!(filled[0].total_secs(), 0);
        assert_eq!(filled[1].total_secs(), 15);
    }

    #[test]
    fn calendar_grid_is_week_aligned() {
        let cells = month_grid(2026, 12);
        assert_eq!(cells.len() % 7, 0);
        assert!(cells.iter().flatten().count() >= 28);
    }
}
