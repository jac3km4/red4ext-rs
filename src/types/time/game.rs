use std::hash::Hash;

use crate::raw::root::RED4ext as red;

#[cfg(feature = "chrono")]
#[cfg_attr(
    not(test),
    deprecated(since = "0.12.0", note = "Use the `time` or `jiff` feature instead")
)]
mod chrono;

#[cfg(feature = "jiff")]
mod jiff;

#[cfg(feature = "time")]
mod time;

/// Game-clock seconds.
/// Rust addition and subtraction methods saturate at the `u32` bounds.
///
/// SDK: [GameTime](https://github.com/WopsS/RED4ext.SDK/blob/2216befc23924b46996a9335043aebb31ba6a757/include/RED4ext/Scripting/Natives/GameTime.hpp).
#[derive(Default, Clone, Copy, Debug)]
#[repr(transparent)]
pub struct GameTime(red::GameTime);

impl GameTime {
    /// Sums time components, saturating at `u32::MAX` seconds.
    /// Components need not be restricted to clock ranges such as 0–23 hours.
    pub fn new(days: u32, hours: u32, minutes: u32, seconds: u32) -> Self {
        let mut this = Self::default();
        this.add_days(days);
        this.add_hours(hours);
        this.add_minutes(minutes);
        this.add_seconds(seconds);
        this
    }

    /// Adds 24-hour days, saturating at `u32::MAX` seconds.
    pub fn add_days(&mut self, days: u32) {
        self.0.seconds = self.0.seconds.saturating_add(
            days.saturating_mul(24)
                .saturating_mul(60)
                .saturating_mul(60),
        );
    }

    /// Adds hours, saturating at `u32::MAX` seconds.
    pub fn add_hours(&mut self, hours: u32) {
        self.0.seconds = self
            .0
            .seconds
            .saturating_add(hours.saturating_mul(60).saturating_mul(60));
    }

    /// Adds minutes, saturating at `u32::MAX` seconds.
    pub fn add_minutes(&mut self, minutes: u32) {
        self.0.seconds = self.0.seconds.saturating_add(minutes.saturating_mul(60));
    }

    /// Adds seconds, saturating at `u32::MAX`.
    pub fn add_seconds(&mut self, seconds: u32) {
        self.0.seconds = self.0.seconds.saturating_add(seconds);
    }

    /// Subtracts 24-hour days, saturating at zero seconds.
    pub fn sub_days(&mut self, days: u32) {
        self.0.seconds = self.0.seconds.saturating_sub(
            days.saturating_mul(24)
                .saturating_mul(60)
                .saturating_mul(60),
        );
    }

    /// Subtracts hours, saturating at zero seconds.
    pub fn sub_hours(&mut self, hours: u32) {
        self.0.seconds = self
            .0
            .seconds
            .saturating_sub(hours.saturating_mul(60).saturating_mul(60));
    }

    /// Subtracts minutes, saturating at zero seconds.
    pub fn sub_minutes(&mut self, minutes: u32) {
        self.0.seconds = self.0.seconds.saturating_sub(minutes.saturating_mul(60));
    }

    /// Subtracts seconds, saturating at zero.
    pub fn sub_seconds(&mut self, seconds: u32) {
        self.0.seconds = self.0.seconds.saturating_sub(seconds);
    }

    /// Returns the total number of complete 24-hour days, starting at zero.
    pub fn day(&self) -> u32 {
        unsafe { self.0.GetDay() }
    }

    /// Returns the hour within the current day (0–23).
    pub fn hour(&self) -> u32 {
        unsafe { self.0.GetHour() }
    }

    /// Returns the minute within the current hour (0–59).
    pub fn minute(&self) -> u32 {
        unsafe { self.0.GetMinute() }
    }

    /// Returns the second within the current minute (0–59).
    pub fn second(&self) -> u32 {
        unsafe { self.0.GetSecond() }
    }
}

impl std::fmt::Display for GameTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}T{:02}:{:02}:{:02}",
            self.day(),
            self.hour(),
            self.minute(),
            self.second()
        )
    }
}

impl PartialEq for GameTime {
    fn eq(&self, other: &Self) -> bool {
        self.0.seconds.eq(&other.0.seconds)
    }
}

impl Eq for GameTime {}

impl PartialOrd for GameTime {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GameTime {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.seconds.cmp(&other.0.seconds)
    }
}

impl Hash for GameTime {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.seconds.hash(state);
    }
}

impl From<u32> for GameTime {
    fn from(seconds: u32) -> Self {
        Self(red::GameTime { seconds })
    }
}

impl From<GameTime> for u32 {
    fn from(value: GameTime) -> Self {
        value.0.seconds
    }
}

#[cfg(test)]
mod tests {
    use super::GameTime;

    #[test]
    fn display() {
        let time = GameTime::new(2, 0, 7, 7);
        assert_eq!(format!("{time}"), "2T00:07:07");
    }

    #[test]
    fn instantiation() {
        let time = GameTime::new(2, 0, 7, 7);
        assert_eq!(time.day(), 2);
        assert_eq!(time.hour(), 0);
        assert_eq!(time.minute(), 7);
        assert_eq!(time.second(), 7);
    }
}
