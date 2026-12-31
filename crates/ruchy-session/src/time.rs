//! Strict RFC-3339 UTC timestamp validation (`YYYY-MM-DDTHH:MM:SSZ`).

use crate::SessionError;

/// Parsed UTC calendar timestamp with exact second precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UtcTimestamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Parse and validate a strict RFC-3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
pub(crate) fn parse_utc_timestamp(
    field: &'static str,
    input: &str,
) -> Result<UtcTimestamp, SessionError> {
    let bytes = input.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return Err(SessionError::InvalidTimestamp {
            field,
            value: input.to_string(),
            reason: "expected strict YYYY-MM-DDTHH:MM:SSZ format",
        });
    }

    let ts = UtcTimestamp {
        year: parse_u16_digits(field, input, &bytes[0..4])?,
        month: parse_u8_digits(field, input, &bytes[5..7])?,
        day: parse_u8_digits(field, input, &bytes[8..10])?,
        hour: parse_u8_digits(field, input, &bytes[11..13])?,
        minute: parse_u8_digits(field, input, &bytes[14..16])?,
        second: parse_u8_digits(field, input, &bytes[17..19])?,
    };
    validate_calendar_bounds(field, input, ts)?;
    Ok(ts)
}

fn validate_calendar_bounds(
    field: &'static str,
    input: &str,
    ts: UtcTimestamp,
) -> Result<(), SessionError> {
    let reason = if ts.year < 1970 {
        Some("year must be >= 1970")
    } else if !(1..=12).contains(&ts.month) {
        Some("month out of range 01..=12")
    } else if ts.day < 1 || ts.day > days_in_month(ts.year, ts.month) {
        Some("day out of range for calendar month")
    } else if ts.hour > 23 {
        Some("hour out of range 00..=23")
    } else if ts.minute > 59 {
        Some("minute out of range 00..=59")
    } else if ts.second > 59 {
        Some("second out of range 00..=59")
    } else {
        None
    };
    if let Some(reason) = reason {
        return Err(SessionError::InvalidTimestamp {
            field,
            value: input.to_string(),
            reason,
        });
    }
    Ok(())
}

fn parse_u16_digits(field: &'static str, full: &str, slice: &[u8]) -> Result<u16, SessionError> {
    let mut acc = 0u16;
    for &b in slice {
        if !b.is_ascii_digit() {
            return Err(SessionError::InvalidTimestamp {
                field,
                value: full.to_string(),
                reason: "non-digit in timestamp component",
            });
        }
        acc = acc * 10 + u16::from(b - b'0');
    }
    Ok(acc)
}

fn parse_u8_digits(field: &'static str, full: &str, slice: &[u8]) -> Result<u8, SessionError> {
    let mut acc = 0u8;
    for &b in slice {
        if !b.is_ascii_digit() {
            return Err(SessionError::InvalidTimestamp {
                field,
                value: full.to_string(),
                reason: "non-digit in timestamp component",
            });
        }
        acc = acc * 10 + (b - b'0');
    }
    Ok(acc)
}

fn is_leap_year(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_leap_and_non_leap_dates() {
        assert!(parse_utc_timestamp("ts", "2024-02-29T23:59:59Z").is_ok());
        assert!(parse_utc_timestamp("ts", "2000-02-29T00:00:00Z").is_ok());
        assert!(parse_utc_timestamp("ts", "2025-02-29T00:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2100-02-29T00:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-02-30T12:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-04-31T12:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-13-01T12:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-01-01T24:00:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-01-01T12:60:00Z").is_err());
        assert!(parse_utc_timestamp("ts", "2026-01-01T12:00:60Z").is_err());
        assert!(parse_utc_timestamp("ts", "1969-12-31T23:59:59Z").is_err());
    }
}
