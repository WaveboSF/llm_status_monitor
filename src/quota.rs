use crate::language::tr;
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeZone};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Codex,
    Claude,
    Agy,
}

pub const ALL: [Provider; 3] = [Provider::Codex, Provider::Claude, Provider::Agy];

impl Provider {
    pub fn cli(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Agy => "agy",
        }
    }

    pub fn quota_view(self, override_view: Option<QuotaView>) -> QuotaView {
        override_view.unwrap_or(match self {
            Self::Claude => QuotaView::Used,
            Self::Codex | Self::Agy => QuotaView::Remaining,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Agy => "Antigravity",
        }
    }
}

#[derive(Debug, PartialEq, PartialOrd, Eq, Ord, Clone, Copy)]
pub enum Alert {
    Normal,
    Low,
    Critical,
    Empty,
}

#[derive(Clone, Debug)]
pub struct Limit {
    pub group: String,
    pub description: String,
    pub window: String,
    pub short: bool,
    pub remaining: f64,
    pub reset: Option<i64>,
    pub reset_text: Option<String>,
}

impl Limit {
    pub fn alert(&self) -> Alert {
        match self.remaining {
            n if n <= 0. => Alert::Empty,
            n if n <= 5. => Alert::Critical,
            n if n <= 20. => Alert::Low,
            _ => Alert::Normal,
        }
    }

    pub fn label(&self) -> String {
        if self.group.is_empty() {
            crate::language::window(&self.window)
        } else {
            format!(
                "{} · {}",
                crate::language::window(&self.group),
                crate::language::window(&self.window)
            )
        }
    }
}

// All clients report into Limit.remaining. Only the presentation can invert it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaView {
    Remaining,
    Used,
}

impl QuotaView {
    pub fn value(self, row: &Limit) -> f64 {
        match self {
            Self::Remaining => row.remaining,
            Self::Used => 100. - row.remaining,
        }
    }

    pub fn ratio(self, row: &Limit) -> f32 {
        (self.value(row) / 100.) as f32
    }

    pub fn number(self, row: &Limit, fixed: bool) -> String {
        let p = self.value(row);
        if p > 0. && p < 0.005 {
            "<0.01%".into()
        } else if (99.995..100.).contains(&p) {
            ">99.99%".into()
        } else if fixed || p.fract() != 0. {
            format!("{p:.2}%")
        } else {
            format!("{p:.0}%")
        }
    }

    pub fn percent(self, row: &Limit, fixed: bool) -> String {
        let suffix = match self {
            Self::Remaining => tr("übrig", "left"),
            Self::Used => tr("verbraucht", "used"),
        };
        format!("{} {suffix}", self.number(row, fixed))
    }

    pub fn alarm(self, row: &Limit) -> String {
        if row.alert() == Alert::Empty {
            return tr("Limit erreicht", "Limit reached").into();
        }
        let text = self.percent(row, false);
        text.replace('.', tr(",", ".")).replace('%', tr(" %", "%"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchError {
    Unavailable,
    NoTempDir,
    Incomplete,
    Timeout,
    DidNotExit,
    NoQuota,
    RequestFailed,
    Format,
    WorkerStopped,
}

pub type Quotas = Result<Vec<Limit>, FetchError>;

fn percent(v: &Value) -> Result<f64, FetchError> {
    v.as_f64()
        .filter(|x| (0.0..=100.0).contains(x))
        .ok_or(FetchError::Format)
}

pub fn parse(source: Provider, data: &Value) -> Quotas {
    let rows = match source {
        Provider::Codex => codex(data)?,
        Provider::Claude => claude(data, Local::now())?,
        Provider::Agy => agy(data)?,
    };
    if rows.is_empty() {
        // Even a successful CLI call can return costs without quota windows.
        Err(FetchError::NoQuota)
    } else {
        Ok(rows)
    }
}

fn codex(data: &Value) -> Quotas {
    let mut rows = vec![];
    let mut add = |name: &str, item: &Value| -> Result<(), FetchError> {
        let group = item["limitName"]
            .as_str()
            .unwrap_or(if name == "codex" { "" } else { name });
        for key in ["primary", "secondary"] {
            let w = &item[key];
            if w.is_null() {
                continue;
            }
            // Some accounts have a single weekly primary window.
            let minutes = w["windowDurationMins"].as_i64();
            let window = match minutes {
                Some(10080) => "Weekly".to_string(),
                Some(m) if m > 0 && m % 1440 == 0 => format!("{} days", m / 1440),
                Some(m) if m > 0 && m % 60 == 0 => format!("{} hours", m / 60),
                Some(m) if m > 0 => format!("{m} min"),
                _ => key.to_string(),
            };
            rows.push(Limit {
                group: group.to_string(),
                description: String::new(),
                window,
                short: minutes.is_some_and(|m| (1..1440).contains(&m)),
                remaining: 100. - percent(&w["usedPercent"])?,
                reset: w["resetsAt"].as_i64(),
                reset_text: None,
            });
        }
        Ok(())
    };
    if let Some(map) = data["rateLimitsByLimitId"]
        .as_object()
        .filter(|m| !m.is_empty())
    {
        for (k, v) in map {
            add(k, v)?;
        }
    } else {
        let v = &data["rateLimits"];
        add(v["limitId"].as_str().unwrap_or("codex"), v)?;
    }
    Ok(rows)
}

fn agy(data: &Value) -> Quotas {
    if data["status"] != "SUCCESS" {
        return Err(FetchError::RequestFailed);
    }
    let mut rows = vec![];
    for group in data["command"]["data"]["groups"]
        .as_array()
        .ok_or(FetchError::Format)?
    {
        let name = group["name"].as_str().ok_or(FetchError::Format)?;
        for bucket in group["buckets"].as_array().ok_or(FetchError::Format)? {
            let w = bucket["window"].as_str().ok_or(FetchError::Format)?;
            let remaining = bucket["remaining_fraction"]
                .as_f64()
                .filter(|f| (0.0..=1.0).contains(f))
                .ok_or(FetchError::Format)?
                * 100.;
            let reset = bucket["reset_time"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.timestamp());
            rows.push(Limit {
                group: name.into(),
                description: group["description"].as_str().unwrap_or("").into(),
                window: match w {
                    "weekly" => "Weekly".into(),
                    "5h" => "Five hours".into(),
                    _ => w.into(),
                },
                short: w.ends_with('h') || w.ends_with('m'),
                remaining,
                reset,
                reset_text: None,
            });
        }
    }
    Ok(rows)
}

// Only parse a known local date. Keep the provider's text when its time zone or
// date format differs, instead of guessing when a limit will be released.
fn claude_reset(s: &str, now: DateTime<Local>) -> Option<i64> {
    let (text, zone) = s.split_once(" (").unwrap_or((s, ""));
    if !zone.is_empty() && zone.trim_end_matches(')') != iana_time_zone::get_timezone().ok()? {
        return None;
    }
    let (day, time) = text.rsplit_once(", ").unwrap_or(("", text));
    let time = if !time.contains(':') && time.ends_with("m") {
        time.replace("pm", ":00pm").replace("am", ":00am")
    } else {
        time.to_string()
    };
    let t = ["%I:%M%P", "%H:%M"]
        .iter()
        .find_map(|fmt| NaiveTime::parse_from_str(&time, fmt).ok())?;
    let date = if day.is_empty() {
        let d = now.date_naive();
        if t < now.time() {
            d.checked_add_days(Days::new(1))?
        } else {
            d
        }
    } else {
        let parse = |year| NaiveDate::parse_from_str(&format!("{day} {year}"), "%b %e %Y").ok();
        let d = parse(now.year())?;
        if d < now.date_naive() {
            parse(now.year() + 1)?
        } else {
            d
        }
    };
    Local
        .from_local_datetime(&date.and_time(t))
        .single()
        .map(|d| d.timestamp())
}

fn claude(data: &Value, now: DateTime<Local>) -> Quotas {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(current session|current week|(?:current )?5[- ]hour(?: limit)?|weekly limit)(?: \(([^)]+)\))?:\s*([0-9]+(?:\.[0-9]+)?)% used\b"
    ).unwrap()
    });
    if data["is_error"] != false {
        return Err(FetchError::RequestFailed);
    }
    let mut rows = vec![];
    for line in data["result"]
        .as_str()
        .ok_or(FetchError::Format)?
        .lines()
        .map(str::trim)
    {
        let Some(c) = LINE.captures(line) else {
            continue;
        };
        let used = c[3]
            .parse::<f64>()
            .ok()
            .filter(|v| (0.0..=100.0).contains(v))
            .ok_or(FetchError::Format)?;
        let reset_text = line
            .split_once("resets ")
            .map(|(_, s)| s.split('·').next().unwrap_or("").trim().to_string());
        let reset = reset_text.as_deref().and_then(|s| claude_reset(s, now));
        let short = !c[1].to_lowercase().contains("week");
        let window = if short {
            c[1].to_string()
        } else {
            "Current week".into()
        };
        rows.push(Limit {
            group: c.get(2).map_or("", |x| x.as_str()).into(),
            description: String::new(),
            window,
            short,
            remaining: 100. - used,
            reset,
            reset_text,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_uses_duration_not_position_and_deduplicates_legacy_field() {
        let limits = json!({"primary":{"usedPercent":44,"windowDurationMins":10080,"resetsAt":1798322334},"secondary":null});
        let rows = parse(
            Provider::Codex,
            &json!({"rateLimits":limits,"rateLimitsByLimitId":{"codex":limits}}),
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].window, "Weekly");
        assert_eq!(rows[0].remaining, 56.);
        assert!(!rows[0].short);
        let secondary = json!({"secondary":{"usedPercent":95,"windowDurationMins":300}});
        let rows = parse(Provider::Codex, &json!({"rateLimits":secondary})).unwrap();
        assert_eq!(rows[0].window, "5 hours");
        assert!(rows[0].short);
        assert_eq!(rows[0].alert(), Alert::Critical);
    }

    #[test]
    fn claude_distinguishes_weekly_pools_from_advice() {
        let now = Local.with_ymd_and_hms(2026, 12, 22, 10, 5, 0).unwrap();
        let rows=claude(&json!({"is_error":false,"result":
            "Current week (all models): 88% used · day 7 of 7 · resets Dec 22, 8pm\nCurrent week (Fable): 100% used · resets Dec 22, 8pm\n  100%  Check which models your subagents use\nTop skills: 9% used"
        }),now).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].remaining, 12.);
        assert_eq!(
            rows[0].reset,
            Some(
                Local
                    .with_ymd_and_hms(2026, 12, 22, 20, 0, 0)
                    .unwrap()
                    .timestamp()
            )
        );
        assert_eq!(rows[1].group, "Fable");
        assert_eq!(rows[1].alert(), Alert::Empty);
        assert!(rows.iter().all(|r| !r.short));
    }

    #[test]
    fn claude_handles_short_windows_and_new_year() {
        let now = Local.with_ymd_and_hms(2026, 12, 31, 23, 55, 0).unwrap();
        let rows=claude(&json!({"is_error":false,"result":"Current session: 98% used · resets 12:45am\nCurrent week (all models): 4% used · resets Jan 3, 5pm"}),now).unwrap();
        assert!(rows[0].short);
        assert_eq!(
            rows[0].reset,
            Some(
                Local
                    .with_ymd_and_hms(2027, 1, 1, 0, 45, 0)
                    .unwrap()
                    .timestamp()
            )
        );
        assert_eq!(
            rows[1].reset,
            Some(
                Local
                    .with_ymd_and_hms(2027, 1, 3, 17, 0, 0)
                    .unwrap()
                    .timestamp()
            )
        );
    }

    #[test]
    fn agy_does_not_invent_resets_or_group_limits() {
        let rows=parse(Provider::Agy,&json!({"status":"SUCCESS","command":{"data":{"groups":[
            {"name":"Gemini Models","buckets":[{"window":"weekly","remaining_fraction":0.96017855,"reset_time":"2026-12-29T06:02:19Z"},{"window":"5h","remaining_fraction":0.8407142}]},
            {"name":"Claude and GPT models","buckets":[{"window":"5h","remaining_fraction":1}]}
        ]}}})).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(QuotaView::Remaining.number(&rows[0], true), "96.02%");
        assert!(rows[0].reset.is_some());
        assert!(rows[1].short);
        assert_eq!(QuotaView::Remaining.number(&rows[1], true), "84.07%");
        assert_eq!(rows[2].remaining, 100.);
        assert_eq!(rows[2].reset, None);
    }

    #[test]
    fn missing_quotas_are_distinct_from_invalid_values_for_all_clients() {
        let cost = json!({"is_error":false,"result":"Estimated cost: $0.00\nTotal duration: 0s"});
        assert_eq!(
            parse(Provider::Claude, &cost).unwrap_err(),
            FetchError::NoQuota
        );
        let empty = json!({"status":"SUCCESS","command":{"data":{"groups":[]}}});
        assert_eq!(
            parse(Provider::Agy, &empty).unwrap_err(),
            FetchError::NoQuota
        );
        let invalid = json!({"is_error":false,"result":"Current week: 101% used"});
        assert_eq!(
            parse(Provider::Claude, &invalid).unwrap_err(),
            FetchError::Format
        );
        assert_eq!(
            parse(Provider::Codex, &json!({})).unwrap_err(),
            FetchError::NoQuota
        );
    }

    #[test]
    fn unknown_or_invalid_does_not_turn_into_zero() {
        assert!(
            parse(
                Provider::Claude,
                &json!({"is_error":false,"result":"100%  Suggestions"})
            )
            .is_err()
        );
        assert!(
            parse(
                Provider::Codex,
                &json!({"rateLimits":{"primary":{"usedPercent":102}}})
            )
            .is_err()
        );
        assert!(
            parse(
                Provider::Agy,
                &json!({"status":"SUCCESS","command":{"data":{"groups":[]}}})
            )
            .is_err()
        );
        assert!(parse(Provider::Agy, &json!({"status":"ERROR"})).is_err());
    }
}
