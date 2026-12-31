use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Validated runtime settings shared by the daemon and UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Hour of local day (0..=12) where a logical working day starts.
    pub day_rollover_hour: u8,
    /// Seconds without input before transitioning to idle (unless media overrides it).
    pub afk_threshold_secs: u64,
    /// Maximum seconds between durable SQLite flushes while active.
    pub flush_interval_secs: u64,
    /// Interval in milliseconds for coarse auxiliary signal checks (audio, idle).
    pub aux_check_interval_ms: u64,
    /// Optional path override for the local SQLite database.
    pub db_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            day_rollover_hour: 4,
            afk_threshold_secs: 180,
            flush_interval_secs: 30,
            aux_check_interval_ms: 5_000,
            db_path: None,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.day_rollover_hour > 12 {
            return Err(ConfigError::DayRolloverOutOfRange(self.day_rollover_hour));
        }

        if !(15..=3_600).contains(&self.afk_threshold_secs) {
            return Err(ConfigError::AfkThresholdOutOfRange(self.afk_threshold_secs));
        }

        if !(5..=300).contains(&self.flush_interval_secs) {
            return Err(ConfigError::FlushIntervalOutOfRange(
                self.flush_interval_secs,
            ));
        }

        if !(1_000..=60_000).contains(&self.aux_check_interval_ms) {
            return Err(ConfigError::AuxCheckIntervalOutOfRange(
                self.aux_check_interval_ms,
            ));
        }

        Ok(())
    }

    pub fn afk_threshold_ms(&self) -> u64 {
        self.afk_threshold_secs.saturating_mul(1_000)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("day_rollover_hour must be in 0..=12, got {0}")]
    DayRolloverOutOfRange(u8),

    #[error("afk_threshold_secs must be in 15..=3600, got {0}")]
    AfkThresholdOutOfRange(u64),

    #[error("flush_interval_secs must be in 5..=300, got {0}")]
    FlushIntervalOutOfRange(u64),

    #[error("aux_check_interval_ms must be in 1000..=60000, got {0}")]
    AuxCheckIntervalOutOfRange(u64),
}

/// Computes the logical day bucket (`YYYY-MM-DD` ordinal day index) for a UTC/local epoch ms
/// after shifting back by `rollover_hour`.
pub fn logical_day_index(timestamp_ms: i64, tz_offset_secs: i64, rollover_hour: u8) -> i64 {
    const MS_PER_HOUR: i64 = 3_600_000;
    const MS_PER_DAY: i64 = 86_400_000;

    let shifted =
        timestamp_ms + (tz_offset_secs * 1_000) - (i64::from(rollover_hour) * MS_PER_HOUR);
    shifted.div_euclid(MS_PER_DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_valid() {
        assert!(Settings::default().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_rollover_hour() {
        let settings = Settings {
            day_rollover_hour: 15,
            ..Settings::default()
        };
        assert_eq!(
            settings.validate(),
            Err(ConfigError::DayRolloverOutOfRange(15))
        );
    }

    #[test]
    fn rollover_keeps_late_night_in_previous_day() {
        const MS_PER_HOUR: i64 = 3_600_000;

        let before_rollover = 2 * MS_PER_HOUR;
        let at_rollover = 4 * MS_PER_HOUR;

        assert_eq!(logical_day_index(before_rollover, 0, 4), -1);
        assert_eq!(logical_day_index(at_rollover, 0, 4), 0);
    }
}
