use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// A positive span of time written in config as `<number><unit>` pieces, for example
/// `"90s"`, `"30m"`, `"4h"`, `"2d"` or `"1h30m"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConfigDuration(Duration);

const MAX_CONFIG_DURATION_SECS: u64 = 365 * 24 * 60 * 60;

impl ConfigDuration {
    pub fn from_secs(secs: u64) -> Self {
        Self(Duration::from_secs(secs))
    }

    pub fn as_secs(self) -> u64 {
        self.0.as_secs()
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let text = raw.trim();
        if text.is_empty() {
            return Err("duration must not be empty".to_string());
        }
        let mut total: u64 = 0;
        let mut digits = String::new();
        for ch in text.chars() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                continue;
            }
            let unit = match ch {
                's' => 1,
                'm' => 60,
                'h' => 60 * 60,
                'd' => 24 * 60 * 60,
                _ => {
                    return Err(format!(
                        "invalid duration {raw:?}: use numbers with s, m, h or d, like \"4h\" or \"1h30m\""
                    ))
                }
            };
            let value: u64 = digits
                .parse()
                .map_err(|_| format!("invalid duration {raw:?}: a number must precede {ch:?}"))?;
            digits.clear();
            total = value
                .checked_mul(unit)
                .and_then(|secs| total.checked_add(secs))
                .ok_or_else(|| format!("duration {raw:?} is too long"))?;
        }
        if !digits.is_empty() {
            return Err(format!(
                "invalid duration {raw:?}: {digits} needs a unit (s, m, h or d)"
            ));
        }
        if total == 0 {
            return Err(format!("duration {raw:?} must be greater than zero"));
        }
        if total > MAX_CONFIG_DURATION_SECS {
            return Err(format!("duration {raw:?} must be at most 365d"));
        }
        Ok(Self::from_secs(total))
    }
}

impl fmt::Display for ConfigDuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.as_secs();
        for (unit, suffix) in [(24 * 60 * 60, 'd'), (60 * 60, 'h'), (60, 'm'), (1, 's')] {
            if rest >= unit {
                write!(f, "{}{suffix}", rest / unit)?;
                rest %= unit;
            }
        }
        Ok(())
    }
}

impl Serialize for ConfigDuration {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ConfigDuration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_and_compound_units() {
        assert_eq!(ConfigDuration::parse("90s").unwrap().as_secs(), 90);
        assert_eq!(ConfigDuration::parse("30m").unwrap().as_secs(), 1_800);
        assert_eq!(ConfigDuration::parse("4h").unwrap().as_secs(), 14_400);
        assert_eq!(ConfigDuration::parse("2d").unwrap().as_secs(), 172_800);
        assert_eq!(ConfigDuration::parse(" 1h30m ").unwrap().as_secs(), 5_400);
    }

    #[test]
    fn rejects_malformed_zero_and_huge_values() {
        for raw in [
            "",
            "4",
            "h",
            "4x",
            "4 h",
            "-4h",
            "0m",
            "366d",
            "99999999999999999999d",
        ] {
            assert!(ConfigDuration::parse(raw).is_err(), "{raw:?} should fail");
        }
    }

    #[test]
    fn displays_in_canonical_units_and_round_trips_through_toml() {
        assert_eq!(ConfigDuration::from_secs(5_400).to_string(), "1h30m");
        assert_eq!(ConfigDuration::from_secs(14_400).to_string(), "4h");
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Wrapper {
            after: ConfigDuration,
        }
        let parsed: Wrapper = toml::from_str("after = \"4h\"").unwrap();
        assert_eq!(parsed.after.as_secs(), 14_400);
        assert_eq!(toml::to_string(&parsed).unwrap().trim(), "after = \"4h\"");
    }
}
