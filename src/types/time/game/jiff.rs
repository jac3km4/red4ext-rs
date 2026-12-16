use crate::types::time::game::GameTime;

/// Returns the epoch used by the Jiff conversions: 2077-04-16 01:24:00
/// in the US Pacific time zone. Available with the `jiff` feature.
pub fn cyberpunk_epoch() -> jiff::ZonedDateTime {
    jiff::civil::date(2077, 4, 16)
        .at(1, 24, 0, 0)
        .in_tz("US/Pacific")
        .unwrap()
}

impl From<GameTime> for jiff::Timestamp {
    fn from(value: GameTime) -> Self {
        cyberpunk_epoch().timestamp() + jiff::SignedDuration::from_secs(i64::from(value.0.seconds))
    }
}

impl From<GameTime> for jiff::ZonedDateTime {
    fn from(value: GameTime) -> Self {
        jiff::Timestamp::from(value).to_zoned_datetime(jiff::tz::TimeZone::UTC)
    }
}

impl From<GameTime> for jiff::civil::Time {
    fn from(value: GameTime) -> Self {
        Self::new(
            value.hour() as i8,
            value.minute() as i8,
            value.second() as i8,
            0,
        )
        .unwrap()
    }
}

impl TryFrom<jiff::Timestamp> for GameTime {
    type Error = jiff::Error;

    fn try_from(value: jiff::Timestamp) -> Result<Self, Self::Error> {
        let epoch = cyberpunk_epoch().timestamp();
        if value < epoch {
            return Err(jiff::Error::from_args(format_args!("Out of range")));
        }
        let seconds = u32::try_from((value - epoch).as_secs())
            .map_err(|_| jiff::Error::from_args(format_args!("Out of range")))?;
        Ok(Self::from(seconds))
    }
}

impl GameTime {
    pub fn with_time(self, time: jiff::civil::Time) -> Result<Self, jiff::Error> {
        if time.subsec_nanosecond() != 0 {
            return Err(jiff::Error::from_args(format_args!(
                "GameTime does not support subsecond precision"
            )));
        }

        let mut copy = self;

        unsafe {
            copy.0.SetHour(time.hour() as u32);
            copy.0.SetMinute(time.minute() as u32);
            copy.0.SetSecond(time.second() as u32);
        }

        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use crate::types::time::game::GameTime;

    #[test]
    fn instantiation() {
        use jiff::civil::Time;
        let time = GameTime::new(2, 0, 7, 7);
        let time = time
            .with_time(Time::from(time).with().minute(2).second(2).build().unwrap())
            .unwrap();

        assert_eq!(time.day(), 2);
        assert_eq!(time.hour(), 0);
        assert_eq!(time.minute(), 2);
        assert_eq!(time.second(), 2);

        assert_eq!(
            time.with_time(
                Time::from(time)
                    .with()
                    .subsec_nanosecond(0)
                    .build()
                    .unwrap(),
            )
            .unwrap(),
            time
        );

        assert!(
            time.with_time(
                Time::from(time)
                    .with()
                    .subsec_nanosecond(1)
                    .build()
                    .unwrap(),
            )
            .is_err()
        );
    }

    #[test]
    fn date() {
        use jiff::tz::TimeZone;
        use jiff::{SignedDuration, Timestamp};

        use super::cyberpunk_epoch;

        let gt = GameTime::new(2, 0, 7, 7);
        let dt = Timestamp::from(gt).to_zoned_datetime(TimeZone::UTC);

        assert_eq!(dt.year(), 2077);
        assert_eq!(dt.month(), 4);
        assert_eq!(dt.day(), 18);
        assert_eq!(dt.hour(), 8);
        assert_eq!(dt.minute(), 31);
        assert_eq!(dt.second(), 7);

        let dt = cyberpunk_epoch().timestamp()
            + SignedDuration::from_hours(48)
            + SignedDuration::from_mins(7)
            + SignedDuration::from_secs(7);

        let gt = GameTime::try_from(dt).unwrap();

        assert_eq!(gt.day(), 2);
        assert_eq!(gt.hour(), 0);
        assert_eq!(gt.minute(), 7);
        assert_eq!(gt.second(), 7);
    }

    #[test]
    fn date_bounds() {
        use jiff::SignedDuration;

        let epoch = super::cyberpunk_epoch().timestamp();

        assert!(GameTime::try_from(epoch - SignedDuration::from_secs(1)).is_err());

        // Reject timestamps immediately preceding the epoch.
        assert!(GameTime::try_from(epoch - SignedDuration::from_nanos(1)).is_err());

        assert_eq!(u32::from(GameTime::try_from(epoch).unwrap()), 0);

        let last = epoch + SignedDuration::from_secs(i64::from(u32::MAX));

        assert_eq!(u32::from(GameTime::try_from(last).unwrap()), u32::MAX);

        assert!(GameTime::try_from(last + SignedDuration::from_secs(1)).is_err());

        // Preserve the existing truncation of subsecond precision.
        assert_eq!(
            u32::from(GameTime::try_from(epoch + SignedDuration::from_millis(999)).unwrap()),
            0
        );

        // Preserve truncation at the upper boundary as well.
        assert_eq!(
            u32::from(GameTime::try_from(last + SignedDuration::from_millis(999)).unwrap()),
            u32::MAX
        );
    }
}
