use crate::types::time::game::GameTime;

/// Returns the epoch used by the Chrono conversions: 2077-04-16 01:24:00
/// in the US Pacific time zone. Available with the `chrono` feature.
pub fn cyberpunk_epoch() -> chrono::DateTime<chrono_tz::Tz> {
    use chrono::TimeZone;
    chrono_tz::US::Pacific
        .with_ymd_and_hms(2077, 4, 16, 1, 24, 0)
        .unwrap()
}

impl From<GameTime> for chrono::DateTime<chrono::Utc> {
    fn from(value: GameTime) -> Self {
        // seconds being u32 it fits in i64, and nanos are zero
        Self::from_timestamp(
            cyberpunk_epoch().to_utc().timestamp() + value.0.seconds as i64,
            0,
        )
        .unwrap()
    }
}

/// Converts elapsed seconds since 2077-04-16 01:24:00 US Pacific time,
/// discarding subseconds.
/// Returns `OutOfRange` before the epoch or beyond `u32::MAX` whole seconds.
impl TryFrom<chrono::DateTime<chrono::Utc>> for GameTime {
    type Error = chrono::format::ParseErrorKind;

    fn try_from(value: chrono::DateTime<chrono::Utc>) -> Result<Self, Self::Error> {
        let epoch = cyberpunk_epoch().to_utc();
        if value < epoch {
            return Err(chrono::format::ParseErrorKind::OutOfRange);
        }
        let seconds = u32::try_from(value.timestamp() - epoch.timestamp())
            .map_err(|_| chrono::format::ParseErrorKind::OutOfRange)?;
        Ok(Self::from(seconds))
    }
}

impl chrono::Timelike for GameTime {
    fn hour(&self) -> u32 {
        Self::hour(self)
    }

    fn minute(&self) -> u32 {
        Self::minute(self)
    }

    fn second(&self) -> u32 {
        Self::second(self)
    }

    fn nanosecond(&self) -> u32 {
        0
    }

    fn with_hour(&self, hour: u32) -> Option<Self> {
        self.with_components(hour, self.minute(), self.second())
    }

    fn with_minute(&self, min: u32) -> Option<Self> {
        self.with_components(self.hour(), min, self.second())
    }

    fn with_second(&self, sec: u32) -> Option<Self> {
        self.with_components(self.hour(), self.minute(), sec)
    }

    /// Returns `Some(*self)` for zero, and `None` for non-zero: game time has no subsecond component.
    fn with_nanosecond(&self, nano: u32) -> Option<Self> {
        (nano == 0).then_some(*self)
    }
}

impl GameTime {
    fn with_components(&self, hour: u32, minute: u32, second: u32) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        let total = self
            .day()
            .checked_mul(86_400)?
            .checked_add(hour.checked_mul(3_600)?)?
            .checked_add(minute.checked_mul(60)?)?
            .checked_add(second)?;
        Some(Self::from(total))
    }
}

#[cfg(test)]
mod tests {
    use crate::types::time::game::GameTime;

    #[test]
    fn instantiation() {
        use chrono::Timelike;
        let time = GameTime::new(2, 0, 7, 7);
        let time = time.with_minute(2).unwrap().with_second(2).unwrap();
        assert_eq!(time.day(), 2);
        assert_eq!(time.hour(), 0);
        assert_eq!(time.minute(), 2);
        assert_eq!(time.second(), 2);
        assert_eq!(time.with_nanosecond(0), Some(time));
        assert_eq!(time.with_nanosecond(1), None);
    }

    #[test]
    fn date() {
        use chrono::{DateTime, Datelike, Duration, Timelike, Utc};

        use super::cyberpunk_epoch;
        let gt = GameTime::new(2, 0, 7, 7);
        let dt = DateTime::<Utc>::from(gt);
        assert_eq!(dt.year(), 2077);
        assert_eq!(dt.month(), 4);
        assert_eq!(dt.day(), 18);
        assert_eq!(dt.hour(), 8);
        assert_eq!(dt.minute(), 31);
        assert_eq!(dt.second(), 7);

        let dt = cyberpunk_epoch().to_utc()
            + Duration::days(2)
            + Duration::minutes(7)
            + Duration::seconds(7);
        let gt = GameTime::try_from(dt).unwrap();
        assert_eq!(gt.day(), 2);
        assert_eq!(gt.hour(), 0);
        assert_eq!(gt.minute(), 7);
        assert_eq!(gt.second(), 7);
    }

    #[test]
    fn date_bounds() {
        use chrono::Duration;

        let epoch = super::cyberpunk_epoch().to_utc();
        assert!(GameTime::try_from(epoch - Duration::seconds(1)).is_err());
        assert_eq!(u32::from(GameTime::try_from(epoch).unwrap()), 0);
        let last = epoch + Duration::seconds(u32::MAX as i64);
        assert_eq!(u32::from(GameTime::try_from(last).unwrap()), u32::MAX);
        assert!(GameTime::try_from(last + Duration::seconds(1)).is_err());
        // Preserve the existing truncation of subsecond precision.
        assert_eq!(
            u32::from(GameTime::try_from(epoch + Duration::milliseconds(999)).unwrap()),
            0
        );
    }

    #[test]
    fn chrono_setters_do_not_wrap() {
        use chrono::Timelike;

        let max = GameTime::from(u32::MAX);
        assert_eq!(max.with_hour(23), None);
        assert_eq!(max.with_minute(59), None);
        assert_eq!(max.with_second(59), None);
        assert_eq!(max.with_hour(24), None);
        assert_eq!(max.with_minute(60), None);
        assert_eq!(max.with_second(60), None);

        let time = GameTime::new(1, 2, 3, 4);
        assert_eq!(time.with_hour(23).unwrap().hour(), 23);
        assert_eq!(time.with_minute(59).unwrap().minute(), 59);
        assert_eq!(time.with_second(59).unwrap().second(), 59);
    }
}
