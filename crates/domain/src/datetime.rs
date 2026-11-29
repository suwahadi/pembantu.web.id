use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Weekday};

const MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "Senin",
        Weekday::Tue => "Selasa",
        Weekday::Wed => "Rabu",
        Weekday::Thu => "Kamis",
        Weekday::Fri => "Jumat",
        Weekday::Sat => "Sabtu",
        Weekday::Sun => "Minggu",
    }
}

fn month_short(date: NaiveDate) -> &'static str {
    MONTHS_SHORT
        .get(date.month0() as usize)
        .copied()
        .unwrap_or_default()
}

pub fn format_date(date: NaiveDate) -> String {
    format!(
        "{}, {} {} {}",
        weekday_name(date.weekday()),
        date.day(),
        month_short(date),
        date.year()
    )
}

pub fn format_datetime(value: NaiveDateTime) -> String {
    format!(
        "{} {:02}:{:02}",
        format_date(value.date()),
        value.hour(),
        value.minute()
    )
}

pub fn format_period(start: NaiveDate, end: Option<NaiveDate>) -> String {
    match end {
        Some(end) => format!("{} s.d. {}", format_date(start), format_date(end)),
        None => format_date(start),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_date_in_indonesian() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 17);
        assert_eq!(
            date.map(format_date).as_deref(),
            Some("Selasa, 17 Feb 2026")
        );
    }

    #[test]
    fn formats_period() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap_or_default();
        let end = NaiveDate::from_ymd_opt(2027, 1, 31);
        assert_eq!(
            format_period(start, end),
            "Selasa, 1 Des 2026 s.d. Minggu, 31 Jan 2027"
        );
    }

    #[test]
    fn formats_datetime_with_time() {
        let value = NaiveDate::from_ymd_opt(2026, 8, 3).and_then(|d| d.and_hms_opt(9, 5, 0));
        assert_eq!(
            value.map(format_datetime).as_deref(),
            Some("Senin, 3 Agu 2026 09:05")
        );
    }
}
