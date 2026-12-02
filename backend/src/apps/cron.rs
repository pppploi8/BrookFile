use chrono::{Datelike, Local, Timelike};

#[derive(Debug, Clone)]
pub struct Cron {
    seconds: u64,
    minutes: u64,
    hours: u64,
    days: u64,
    months: u64,
    weekday: u64,
    day_restricted: bool,
    weekday_restricted: bool,
}

fn parse_field(field: &str, min: u32, max: u32) -> Option<u64> {
    let mut bits: u64 = 0;
    for part in field.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        let (range_part, step_part) = match part.split_once('/') {
            Some((r, s)) => (r, Some(s)),
            None => (part, None),
        };
        let step: u32 = match step_part {
            Some(s) => s.parse().ok().filter(|v| *v > 0)?,
            None => 1,
        };
        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            let a: u32 = a.parse().ok()?;
            let b: u32 = b.parse().ok()?;
            if a < min || b > max || a > b {
                return None;
            }
            (a, b)
        } else {
            let value: u32 = range_part.parse().ok()?;
            if value < min || value > max {
                return None;
            }
            if step_part.is_some() {
                (value, max)
            } else {
                (value, value)
            }
        };
        let mut v = start;
        while v <= end {
            bits |= 1u64 << v;
            v += step;
        }
    }
    if bits == 0 {
        return None;
    }
    Some(bits)
}

impl Cron {
    pub fn parse(expr: &str) -> Option<Cron> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if fields.len() != 6 {
            return None;
        }
        let seconds = parse_field(fields[0], 0, 59)?;
        let minutes = parse_field(fields[1], 0, 59)?;
        let hours = parse_field(fields[2], 0, 23)?;
        let days = parse_field(fields[3], 1, 31)?;
        let months = parse_field(fields[4], 1, 12)?;
        let weekday = parse_field(fields[5], 0, 6)?;
        Some(Cron {
            seconds,
            minutes,
            hours,
            days,
            months,
            weekday,
            day_restricted: fields[3] != "*",
            weekday_restricted: fields[5] != "*",
        })
    }

    pub fn matches(&self, now: &chrono::DateTime<Local>) -> bool {
        if self.seconds & (1u64 << now.second()) == 0 {
            return false;
        }
        if self.minutes & (1u64 << now.minute()) == 0 {
            return false;
        }
        if self.hours & (1u64 << now.hour()) == 0 {
            return false;
        }
        if self.months & (1u64 << now.month()) == 0 {
            return false;
        }
        let dom_ok = self.days & (1u64 << now.day()) != 0;
        let dow_ok = self.weekday & (1u64 << now.weekday().num_days_from_sunday()) != 0;
        match (self.day_restricted, self.weekday_restricted) {
            (true, true) => dom_ok || dow_ok,
            (true, false) => dom_ok,
            (false, true) => dow_ok,
            (false, false) => true,
        }
    }
}
