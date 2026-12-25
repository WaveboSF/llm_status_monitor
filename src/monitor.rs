use crate::{
    cli,
    quota::{ALL, Alert, FetchError, Limit, Provider, QuotaView, Quotas},
};
use eframe::egui;
use std::{fs, io, path::PathBuf, sync::mpsc, thread};

pub const MAX_PROVIDERS: usize = 8;
pub const DEFAULT_MINUTES: i64 = 15;
pub const MINUTES: std::ops::RangeInclusive<i64> = 5..=99;
fn minutes(value: Option<i64>) -> i64 {
    value
        .unwrap_or(DEFAULT_MINUTES)
        .clamp(*MINUTES.start(), *MINUTES.end())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Appearance {
    // Index zero restores the original colors for each view.
    pub colors: [usize; ALL.len()],
    pub background: usize,
    pub transparency: u8,
    pub on_top: bool,
}

impl Appearance {
    pub const MAX_TRANSPARENCY: u8 = 90;

    fn load(value: &serde_json::Value) -> Self {
        let color = |key: &str| {
            value["colors"][key]
                .as_u64()
                .filter(|&n| n <= crate::display::PALETTE.len() as u64)
                .unwrap_or_default() as usize
        };
        Self {
            colors: ALL.map(|p| color(p.cli())),
            background: color("background"),
            transparency: value["transparency"]
                .as_u64()
                .unwrap_or_default()
                .min(Self::MAX_TRANSPARENCY as u64) as u8,
            on_top: value["always_on_top"].as_bool().unwrap_or(false),
        }
    }

    fn json(self) -> serde_json::Value {
        let mut colors = serde_json::json!({"background": self.background});
        for p in ALL {
            colors[p.cli()] = self.colors[p as usize].into();
        }
        serde_json::json!({"colors":colors, "transparency":self.transparency, "always_on_top":self.on_top})
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub appearance: Appearance,
    pub quota_view: Option<QuotaView>,
    pub sources: Vec<Provider>,
    pub terminal: bool,
    pub notify: bool,
    pub minutes: i64,
    pub scale: f32,
    pub positions: [Option<[f32; 2]>; 4],
    pub compact_percent: u16,
    pub compact_width: Option<f32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            quota_view: Some(QuotaView::Remaining),
            sources: ALL.iter().take(MAX_PROVIDERS).copied().collect(),
            terminal: false,
            notify: true,
            minutes: DEFAULT_MINUTES,
            scale: 1.,
            positions: [None; 4],
            compact_percent: 100,
            compact_width: None,
        }
    }
}

pub fn selection(names: &str) -> Option<Vec<Provider>> {
    // Bound parsing as well as fan-out. Reject oversized lists without
    // silently starting a subset of the requested clients.
    let names = names
        .split(',')
        .take(MAX_PROVIDERS + 1)
        .map(str::trim)
        .collect::<Vec<_>>();
    if names.len() > MAX_PROVIDERS {
        return None;
    }
    let mut sources = Vec::new();
    for name in names {
        let provider = ALL.into_iter().find(|p| p.cli() == name)?;
        if !sources.contains(&provider) {
            sources.push(provider);
        }
    }
    Some(sources)
}

fn settings_path() -> io::Result<PathBuf> {
    let base = crate::platform::config_dir().ok_or(io::ErrorKind::NotFound)?;
    Ok(base.join("llm-status-monitor/settings.json"))
}

impl Settings {
    pub fn load() -> Option<Self> {
        let value: serde_json::Value =
            serde_json::from_slice(&fs::read(settings_path().ok()?).ok()?).ok()?;
        Some(Self {
            appearance: Appearance::load(&value["appearance"]),
            quota_view: match value["quota_view"].as_str() {
                Some("used") => Some(QuotaView::Used),
                Some("provider") => None,
                _ => Some(QuotaView::Remaining),
            },
            // An invalid saved list must never fall back to polling all clients.
            sources: selection(value["providers"].as_str()?).unwrap_or_default(),
            terminal: value["terminal"].as_bool().unwrap_or(false),
            minutes: minutes(value["minutes"].as_i64()),
            notify: value["notifications"].as_bool().unwrap_or(true),
            positions: serde_json::from_value(value["positions"].clone()).unwrap_or_default(),
            compact_percent: value["compact_percent"]
                .as_u64()
                .unwrap_or(100)
                .clamp(50, 160) as u16,
            compact_width: value["compact_width"]
                .as_f64()
                .filter(|v| (220.0..=8192.).contains(v))
                .map(|v| v as f32),
            scale: (value["scale"].as_f64().unwrap_or(1.) as f32).clamp(0.25, 2.),
        })
    }

    pub fn save(&self) -> io::Result<()> {
        let path = settings_path()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            &file,
            &serde_json::json!({
                "appearance": self.appearance.json(),
                "quota_view": match self.quota_view {
                    Some(QuotaView::Remaining) => "remaining",
                    Some(QuotaView::Used) => "used",
                    None => "provider",
                },
                "compact_percent":self.compact_percent,
                "providers": self.sources.iter().map(|p|p.cli()).collect::<Vec<_>>().join(","),
                "minutes":self.minutes,"notifications":self.notify, "terminal":self.terminal,"scale":self.scale,"positions":self.positions,"compact_width":self.compact_width
            }),
        )?;
        file.persist(path)?;
        Ok(())
    }
}

// An individual receiver belongs to one refresh of one selected column. Removing
// a column also discards its pending result and its next scheduled refresh.
pub struct Column {
    pub provider: Provider,
    pub rows: Vec<Limit>,
    pub updated: Option<i64>,
    pub error: Option<FetchError>,
    pub due: i64,
    pending: Option<mpsc::Receiver<Quotas>>,
}

impl Column {
    pub fn new(provider: Provider) -> Self {
        Self {
            provider,
            rows: vec![],
            updated: None,
            error: None,
            due: 0,
            pending: None,
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn update(
        &mut self,
        result: Quotas,
        now: i64,
        interval: i64,
        view: QuotaView,
    ) -> Vec<String> {
        self.due = now + interval * 60;
        match result {
            Err(error) => {
                let previous = self.error.replace(error);
                if error.check_login() && !previous.is_some_and(FetchError::check_login) {
                    return vec![error.message().into()];
                }
                vec![]
            }
            Ok(rows) => {
                let mut alerts = vec![];
                for row in &rows {
                    if row.alert() == Alert::Normal || row.reset.is_some_and(|t| t <= now) {
                        continue;
                    }
                    let old = self
                        .rows
                        .iter()
                        .find(|r| r.group == row.group && r.window == row.window);
                    if old.is_none_or(|r| {
                        row.alert() > r.alert() || r.reset.is_some_and(|t| t <= now)
                    }) {
                        alerts.push(format!("{} · {}", row.label(), view.alarm(row)));
                    }
                }

                self.updated = Some(now);
                self.rows = rows;
                self.error = None;
                alerts
            }
        }
    }

    pub fn tick(&mut self, ctx: Option<&egui::Context>, now: i64, settings: &Settings) {
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(q) => q,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err(FetchError::WorkerStopped),
            };
            self.pending = None;
            let view = self.provider.quota_view(settings.quota_view);
            let alerts = self.update(result, now, settings.minutes, view);
            if settings.notify && !alerts.is_empty() {
                let title = self.provider.title();
                thread::spawn(move || {
                    if let Err(e) = crate::platform::notify(title, &alerts.join("\n")) {
                        eprintln!("Desktop notification: {e}");
                    }
                });
            }
        }
        if now >= self.due {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let provider = self.provider;
            let ctx = ctx.cloned();
            thread::spawn(move || {
                let _ = tx.send(cli::fetch(provider));
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn values(left: f64) -> Quotas {
        Ok(vec![Limit {
            group: "test".into(),
            window: "5h".into(),
            short: true,
            remaining: left,
            reset: None,
            reset_text: None,
            description: String::new(),
        }])
    }

    #[test]
    fn appearance_is_optional_bounded_and_keyed_by_provider() {
        assert_eq!(
            Appearance::load(&serde_json::Value::Null),
            Appearance::default()
        );
        let a = Appearance::load(
            &serde_json::json!({"colors":{"agy":3,"background":4,"codex":12345,"claude":-1},"always_on_top":true,"transparency":400}),
        );
        assert_eq!(a.colors, [0, 0, 3]);
        assert_eq!(a.background, 4);
        assert!(a.on_top);
        assert_eq!(a.transparency, 90);
        assert_eq!(Appearance::load(&a.json()), a);
    }
    #[test]
    fn login_hint_is_sent_once_until_recovery() {
        for provider in ALL {
            let mut col = Column::new(provider);
            let view = QuotaView::Remaining;
            assert!(
                col.update(Err(FetchError::Timeout), 50, 15, view)
                    .is_empty()
            );
            let warning = col.update(Err(FetchError::NoQuota), 100, 15, view);
            assert_eq!(warning, [FetchError::NoQuota.message()]);
            assert!(col.rows.is_empty());
            for error in [FetchError::NoQuota, FetchError::RequestFailed] {
                assert!(col.update(Err(error), 200, 15, QuotaView::Used).is_empty());
            }
            assert!(col.update(values(72.), 300, 15, view).is_empty());
            assert_eq!(col.error, None);
            assert_eq!(col.update(Err(FetchError::NoQuota), 400, 15, view), warning);
            assert_eq!(col.rows[0].remaining, 72.);
        }
    }

    #[test]
    fn notify_only_on_entry_escalation_or_reentry() {
        for (view, warning) in [(QuotaView::Remaining, "20"), (QuotaView::Used, "80")] {
            let mut col = Column::new(Provider::Claude);
            for (left, count) in [
                (100., 0),
                (20., 1),
                (19., 0),
                (5., 1),
                (1., 0),
                (0., 1),
                (0., 0),
                (98., 0),
                (19., 1),
            ] {
                let alerts = col.update(values(left), 1000, DEFAULT_MINUTES, view);
                assert_eq!(alerts.len(), count);
                if left == 20. {
                    assert!(alerts[0].contains(warning));
                }
                assert_eq!(col.due, 1900);
            }
        }
    }

    #[test]
    fn interval_applies_to_success_failure_and_reset() {
        assert_eq!(minutes(None), 15);
        for (input, expected) in [(-1, 5), (5, 5), (15, 15), (60, 60), (99, 99), (100, 99)] {
            let period = minutes(Some(input));
            assert_eq!(period, expected);
            let mut rows = values(4.).unwrap();
            rows[0].reset = Some(150);
            let mut col = Column::new(Provider::Agy);
            assert!(
                col.update(Ok(rows), 151, period, QuotaView::Remaining)
                    .is_empty()
            );
            assert_eq!(col.due, 151 + expected * 60);
            col.update(Err(FetchError::Timeout), 200, period, QuotaView::Remaining);
            assert_eq!(col.due, 200 + expected * 60);
        }
    }

    #[test]
    fn stale_keeps_last_time_and_recovery_replaces_the_whole_snapshot() {
        let mut col = Column::new(Provider::Codex);
        assert_eq!(
            col.update(values(1.), 100, 15, QuotaView::Remaining).len(),
            1
        );
        col.update(Err(FetchError::Timeout), 200, 15, QuotaView::Remaining);
        assert_eq!(col.updated, Some(100));
        assert_eq!(col.error, Some(FetchError::Timeout));
        assert_eq!(col.rows[0].remaining, 1.);
        assert_eq!(col.due, 1100);
        assert!(
            col.update(values(1.), 321, 15, QuotaView::Remaining)
                .is_empty()
        );
        let mut other = values(40.).unwrap();
        other[0].short = false;
        other[0].window = "weekly".into();
        col.update(Ok(other), 401, 15, QuotaView::Remaining);
        assert!(col.error.is_none());
        assert_eq!(col.rows.len(), 1);
        assert_eq!(col.rows[0].window, "weekly");
    }

    #[test]
    fn provider_limit_is_checked_before_deduplication() {
        let eight = ["agy"; 8].join(",");
        assert_eq!(selection(&eight), Some(vec![Provider::Agy]));
        assert!(selection(&format!("{eight},codex")).is_none());
        assert!(Settings::default().sources.len() <= MAX_PROVIDERS);
    }

    #[test]
    fn selection_is_ordered_unique_and_never_implicitly_expanded() {
        assert!(selection("").is_none());
        assert!(selection("other").is_none());
        assert_eq!(selection("agy").unwrap(), vec![Provider::Agy]);
        assert_eq!(
            selection("agy,claude,agy").unwrap(),
            vec![Provider::Agy, Provider::Claude]
        );
        assert_eq!(
            selection(" claude, agy, codex ").unwrap(),
            vec![Provider::Claude, Provider::Agy, Provider::Codex]
        );
        assert!(selection("agy,other,codex").is_none());
    }
}
