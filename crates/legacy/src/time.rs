use chrono::{DateTime, FixedOffset, NaiveDateTime, Offset, TimeZone, Utc};
use db::import::Timestamps;

const LEGACY_UTC_OFFSET_SECONDS: i32 = 7 * 3600;

#[derive(Debug, Clone, Copy)]
pub struct LegacyClock {
    offset: FixedOffset,
    now: DateTime<Utc>,
}

impl LegacyClock {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            offset: FixedOffset::east_opt(LEGACY_UTC_OFFSET_SECONDS).unwrap_or_else(|| Utc.fix()),
            now,
        }
    }

    pub fn instant(&self, value: Option<NaiveDateTime>) -> Option<DateTime<Utc>> {
        value
            .and_then(|local| self.offset.from_local_datetime(&local).single())
            .map(|moment| moment.with_timezone(&Utc))
    }

    pub fn or_now(&self, value: Option<NaiveDateTime>) -> DateTime<Utc> {
        self.instant(value).unwrap_or(self.now)
    }

    pub fn stamps(
        &self,
        created_at: Option<NaiveDateTime>,
        updated_at: Option<NaiveDateTime>,
    ) -> Timestamps {
        let created_at = self.or_now(created_at);
        Timestamps {
            created_at,
            updated_at: self.instant(updated_at).unwrap_or(created_at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn reads_legacy_times_as_jakarta() {
        let now = Utc::now();
        let clock = LegacyClock::new(now);
        let local = NaiveDate::from_ymd_opt(2026, 1, 2).and_then(|date| date.and_hms_opt(7, 0, 0));
        let expected = Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).single();
        assert_eq!(clock.instant(local), expected);
        assert_eq!(clock.or_now(None), now);
    }
}
