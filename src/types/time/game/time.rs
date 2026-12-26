use crate::types::time::game::GameTime;

/// Extracts the time of day, discarding complete days.
impl TryFrom<GameTime> for time::Time {
    type Error = time::error::ComponentRange;

    fn try_from(value: GameTime) -> Result<Self, Self::Error> {
        Self::from_hms(
            value.hour() as u8,
            value.minute() as u8,
            value.second() as u8,
        )
    }
}

impl From<time::Time> for GameTime {
    fn from(value: time::Time) -> Self {
        Self::new(
            0,
            value.hour() as u32,
            value.minute() as u32,
            value.second() as u32,
        )
    }
}

impl std::ops::Add<time::Time> for GameTime {
    type Output = Self;

    fn add(self, rhs: time::Time) -> Self::Output {
        use std::ops::AddAssign;
        let mut copy = self;
        copy.add_assign(rhs);
        copy
    }
}

impl std::ops::AddAssign<time::Time> for GameTime {
    fn add_assign(&mut self, rhs: time::Time) {
        self.add_hours(rhs.hour() as u32);
        self.add_minutes(rhs.minute() as u32);
        self.add_seconds(rhs.second() as u32);
    }
}

impl std::ops::Sub<time::Time> for GameTime {
    type Output = Self;

    fn sub(self, rhs: time::Time) -> Self::Output {
        use std::ops::SubAssign;
        let mut copy = self;
        copy.sub_assign(rhs);
        copy
    }
}

impl std::ops::SubAssign<time::Time> for GameTime {
    fn sub_assign(&mut self, rhs: time::Time) {
        self.sub_hours(rhs.hour() as u32);
        self.sub_minutes(rhs.minute() as u32);
        self.sub_seconds(rhs.second() as u32);
    }
}

#[cfg(test)]
mod tests {
    use crate::types::time::game::GameTime;

    #[test]
    fn math() {
        let mut base = GameTime::new(2, 0, 7, 7);
        base += time::Time::from_hms(1, 2, 3).unwrap();

        assert_eq!(base.day(), 2);
        assert_eq!(base.hour(), 1);
        assert_eq!(base.minute(), 9);
        assert_eq!(base.second(), 10);

        let mut base = GameTime::new(2, 0, 7, 7);
        base += time::Time::from_hms(23, 53, 59).unwrap();

        assert_eq!(base.day(), 3);
        assert_eq!(base.hour(), 0);
        assert_eq!(base.minute(), 1);
        assert_eq!(base.second(), 6);
    }
}
