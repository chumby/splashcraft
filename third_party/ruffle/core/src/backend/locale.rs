use chrono::{
    DateTime, Datelike, FixedOffset, Local, LocalResult, NaiveDate, NaiveDateTime, Offset,
    TimeZone, Utc,
};

/// Provides locale-specific environment data.
pub trait LocaleBackend {
    fn get_current_date_time(&self) -> DateTime<Utc>;

    fn get_timezone(&self) -> ScriptTimeZone;
}

/// SplashCraft: the timezone scripts see. The system's has each date's own offset (summer time), as
/// the real players do; Ruffle's took today's for every date.
#[derive(Clone, Copy, Debug)]
pub enum ScriptTimeZone {
    Fixed(FixedOffset),
    System,
}

impl ScriptTimeZone {
    /// Before zones had whole minutes (or 32 bits' times) the first one's offset counts.
    fn not_before_zones(at: &NaiveDateTime) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(1901, 12, 15)
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map_or(*at, |first| first.max(*at))
    }

    /// The offset without summer time in the year of `at`.
    pub fn standard_offset(&self, at: &NaiveDateTime) -> FixedOffset {
        let on = |month| {
            NaiveDate::from_ymd_opt(at.year(), month, 1)
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| self.offset_from_utc_datetime(&d))
        };
        match (on(1), on(7)) {
            (Some(a), Some(b)) if b.local_minus_utc() < a.local_minus_utc() => b,
            (Some(a), _) => a,
            _ => self.offset_from_utc_datetime(at),
        }
    }
}

impl TimeZone for ScriptTimeZone {
    type Offset = FixedOffset;

    fn from_offset(offset: &FixedOffset) -> Self {
        // (`DateTime::timezone()` asks: it knows the date's offset, not the zone.)
        Self::Fixed(*offset)
    }

    /// A time that the clock shows twice or skips has the standard offset, as in AVM2.
    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
        LocalResult::Single(match self {
            Self::Fixed(offset) => *offset,
            Self::System => {
                match Local.offset_from_local_datetime(&Self::not_before_zones(local)) {
                    LocalResult::Single(offset) => offset.fix(),
                    _ => self.standard_offset(local),
                }
            }
        })
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
        self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).unwrap_or_default())
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        match self {
            Self::Fixed(offset) => *offset,
            Self::System => Local
                .offset_from_utc_datetime(&Self::not_before_zones(utc))
                .fix(),
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap_or_default())
    }
}

/// Reads the current date/time and timezone from the host system.
pub struct DefaultLocaleBackend {}

impl DefaultLocaleBackend {
    pub fn new() -> Self {
        Self {}
    }
}

impl LocaleBackend for DefaultLocaleBackend {
    fn get_current_date_time(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn get_timezone(&self) -> ScriptTimeZone {
        ScriptTimeZone::System
    }
}

impl Default for DefaultLocaleBackend {
    fn default() -> Self {
        DefaultLocaleBackend::new()
    }
}

/// A `LocaleBackend` with a fixed date/time and timezone, for deterministic
/// execution.
pub struct DeterministicLocaleBackend {
    date_time: DateTime<FixedOffset>,
}

impl DeterministicLocaleBackend {
    pub fn new(date_time: DateTime<FixedOffset>) -> Self {
        Self { date_time }
    }
}

impl LocaleBackend for DeterministicLocaleBackend {
    fn get_current_date_time(&self) -> DateTime<Utc> {
        self.date_time.into()
    }

    fn get_timezone(&self) -> ScriptTimeZone {
        ScriptTimeZone::Fixed(*self.date_time.offset())
    }
}

impl Default for DeterministicLocaleBackend {
    fn default() -> Self {
        // Emulates being in Nepal with a local time of 2001-02-03 at 04:05:06.
        // Nepal has a timezone offset of +5:45, and has never used DST.
        // This makes it an ideal candidate for fixed tests.
        Self::new(
            FixedOffset::east_opt(20700)
                .expect("Unambiguous mock timezone")
                .with_ymd_and_hms(2001, 2, 3, 4, 5, 6)
                .single()
                .expect("Unambiguous mock time"),
        )
    }
}
