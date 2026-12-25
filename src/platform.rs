pub use crate::unix::{command, stop};
use crate::{language::tr, ui::Action};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};
use zbus::{
    blocking::Connection,
    zvariant::{ObjectPath, Value},
};

pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
}
pub fn window(builder: &mut winit::event_loop::EventLoopBuilder<eframe::UserEvent>) {
    use winit::platform::x11::EventLoopBuilderExtX11;
    if std::env::var_os("DISPLAY").is_some() && x11rb::connect(None).is_ok() {
        builder.with_x11();
    }
}

pub fn notify(provider: &str, body: &str) -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    let service = "org.freedesktop.Notifications";
    let message = body
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    connection.call_method(
        Some(service),
        "/org/freedesktop/Notifications",
        Some(service),
        "Notify",
        &(
            "LLM Status Monitor",
            0u32,
            "dialog-warning",
            format!("{provider} · {}", tr("Kontingent", "Quota")),
            message,
            Vec::<&str>::new(),
            HashMap::<&str, zbus::zvariant::Value>::new(),
            -1i32,
        ),
    )?;
    Ok(())
}

const NAME: &str = "io.github.WaveboSF.LLMStatusMonitor";
const ITEM: &str = "/StatusNotifierItem";
const SNI: &str = "org.kde.StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const TITLE: &str = "LLM Status Monitor";
type Pixmaps = Vec<(i32, i32, Vec<u8>)>;

struct Item(Sender<Action>);
#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "llm-status-monitor"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        TITLE
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Pixmaps {
        let mut icon = crate::ui::icon();
        for pixel in icon.rgba.chunks_exact_mut(4) {
            pixel.rotate_right(1);
        }
        vec![(icon.width as i32, icon.height as i32, icon.rgba)]
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmaps, String, String) {
        (
            String::new(),
            vec![],
            format!("{TITLE} {}", crate::VERSION),
            tr(
                "Kontingente anzeigen · Rechtsklick für Aktionen",
                "Show quotas · Right-click for actions",
            )
            .into(),
        )
    }
    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::try_from("/Menu").unwrap()
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    fn activate(&self, _x: i32, _y: i32) {
        let _ = self.0.send(Action::Show);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {
        let _ = self.0.send(Action::Refresh);
    }
    fn provide_xdg_activation_token(&self, _token: &str) {}
    fn context_menu(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _delta: i32, _orientation: &str) {}
    fn choose(&self) {
        let _ = self.0.send(Action::Choose);
    }
}

static ENTRIES: std::sync::LazyLock<[(&str, Action); 4]> = std::sync::LazyLock::new(|| {
    [
        (tr("Monitor öffnen", "Open monitor"), Action::Show),
        (tr("Aktualisieren", "Refresh"), Action::Refresh),
        ("Crew …", Action::Choose),
        (tr("Beenden", "Quit"), Action::Quit),
    ]
});
struct Menu(Sender<Action>);
type Props = HashMap<&'static str, Value<'static>>;
type Layout = (i32, Props, Vec<Value<'static>>);
fn props(id: i32) -> Props {
    if id == 0 {
        return HashMap::from([("children-display", Value::from("submenu"))]);
    }
    match ENTRIES.get(id.wrapping_sub(1) as usize) {
        Some(&(label, _)) => HashMap::from([
            ("label", Value::from(label)),
            ("enabled", Value::from(true)),
            ("visible", Value::from(true)),
        ]),
        None => Props::new(),
    }
}
#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    fn get_layout(&self, parent: i32, depth: i32, _names: Vec<String>) -> (u32, Layout) {
        let mut children = vec![];
        if parent == 0 && depth != 0 {
            for id in 1..=ENTRIES.len() as i32 {
                children.push(Value::from((id, props(id), Vec::<Value>::new())));
            }
        }
        (1, (parent, props(parent), children))
    }
    fn get_group_properties(&self, mut ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Props)> {
        if ids.is_empty() {
            ids.extend(0..=ENTRIES.len() as i32);
        }
        ids.into_iter().map(|id| (id, props(id))).collect()
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn event(&self, id: i32, event: &str, _data: Value<'_>, _timestamp: u32) {
        if event == "clicked"
            && let Some(&(_, action)) = ENTRIES.get(id.wrapping_sub(1) as usize)
        {
            let _ = self.0.send(action);
        }
    }
    fn event_group(&self, events: Vec<(i32, String, Value<'_>, u32)>) -> Vec<i32> {
        for (id, event, data, time) in events {
            self.event(id, &event, data, time);
        }
        vec![]
    }
}

pub struct Tray {
    registered: Arc<AtomicBool>,
    login_deadline: Option<Instant>,
}
impl Tray {
    fn register(connection: &Connection) -> zbus::Result<bool> {
        // A stalled watcher can leave the proxy's initial GetAll pending forever.
        // Use individual method calls with the connection's timeout instead.
        let proxy = zbus::blocking::proxy::Builder::<zbus::blocking::Proxy>::new(connection)
            .destination(WATCHER)?
            .path("/StatusNotifierWatcher")?
            .interface(WATCHER)?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        if !proxy.get_property::<bool>("IsStatusNotifierHostRegistered")? {
            return Ok(false);
        }
        proxy.call::<_, _, ()>("RegisterStatusNotifierItem", &(NAME,))?;
        let ids = proxy.get_property::<Vec<String>>("RegisteredStatusNotifierItems")?;
        Ok(ids
            .iter()
            .any(|id| id == &format!("{NAME}{ITEM}") || id == NAME))
    }
    pub fn available(&mut self) -> bool {
        if self.registered.load(Ordering::Relaxed) {
            self.login_deadline = None;
            return true;
        }
        self.login_deadline.is_some_and(|end| Instant::now() < end)
    }
    pub fn idle(&self) -> Duration {
        Duration::from_secs(1)
    }
}

pub fn connect(
    tx: Sender<Action>,
    hidden: bool,
    choose: bool,
) -> Result<Option<Tray>, Box<dyn std::error::Error>> {
    let connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(Duration::from_secs(3))
        .serve_at(ITEM, Item(tx.clone()))?
        .serve_at("/Menu", Menu(tx))?
        .build()?;
    match connection.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => {}
        Err(zbus::Error::NameTaken) => {
            if !hidden {
                if choose {
                    connection.call_method(Some(NAME), ITEM, Some(SNI), "Choose", &())?;
                } else {
                    connection.call_method(
                        Some(NAME),
                        ITEM,
                        Some(SNI),
                        "Activate",
                        &(0i32, 0i32),
                    )?;
                }
            }
            return Ok(None);
        }
        Err(err) => return Err(err.into()),
    }
    // Keep ownership of NAME and accept activation even when the tray is down.
    // A single worker handles both the initial probe and subsequent retries.
    let registered = Arc::new(AtomicBool::new(false));
    let status = Arc::downgrade(&registered);
    let login_deadline = (hidden && !choose).then(|| Instant::now() + Duration::from_secs(30));
    thread::Builder::new()
        .name("tray-watcher".into())
        .spawn(move || {
            let mut starting = login_deadline;
            while let Some(status) = status.upgrade() {
                let ready = Tray::register(&connection).unwrap_or(false);
                status.store(ready, Ordering::Relaxed);
                if ready {
                    starting = None;
                }
                thread::sleep(if starting.is_some_and(|end| Instant::now() < end) {
                    Duration::from_millis(500)
                } else {
                    Duration::from_secs(30)
                });
            }
        })?;
    Ok(Some(Tray {
        registered,
        login_deadline,
    }))
}

fn german_locale(locale: &str) -> bool {
    locale
        .split(['_', '-', '.', ':', '@'])
        .next()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("de"))
}
pub fn german() -> bool {
    ["LC_ALL", "LANGUAGE", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|s| !s.is_empty())
        .is_some_and(|s| german_locale(&s))
}

// X11 itself has no appearance hint. Query the desktop portal outside the UI thread.
pub fn theme(ctx: &eframe::egui::Context) {
    use eframe::egui::{Id, Theme};
    if ctx.system_theme().is_some() {
        return;
    }
    let due = ctx.data_mut(|d| {
        let id = Id::unique("theme-check");
        if d.get_temp::<Instant>(id)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return false;
        }
        d.insert_temp(id, Instant::now());
        true
    });
    if !due {
        return;
    }
    let ctx = ctx.clone();
    thread::spawn(move || {
        let Ok(connection) = zbus::blocking::connection::Builder::session()
            .and_then(|b| b.method_timeout(Duration::from_secs(2)).build())
        else {
            return;
        };
        if let Ok(reply) = connection.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        ) && let Ok(value) = reply.body().deserialize::<zbus::zvariant::OwnedValue>()
            && let Ok(code) = u32::try_from(value)
        {
            let theme = match code {
                1 => Theme::Dark,
                2 => Theme::Light,
                _ => return,
            };
            if ctx.theme() != theme {
                ctx.set_theme(theme);
                ctx.request_repaint();
            }
        }
    });
}

fn desktop_font(mono: bool) -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    if desktop.contains("KDE") {
        let config = std::fs::read_to_string(config_dir()?.join("kdeglobals")).ok()?;
        let key = if mono { "fixed=" } else { "font=" };
        let section = config.split_once("[General]")?.1;
        return section
            .lines()
            .take_while(|line| !line.starts_with('['))
            .find_map(|line| line.strip_prefix(key))
            .and_then(|v| v.split(',').next())
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
    }
    if desktop.contains("GNOME") {
        let key = if mono {
            "monospace-font-name"
        } else {
            "font-name"
        };
        let result = std::process::Command::new("/usr/bin/gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .output()
            .ok()?;
        let value = String::from_utf8(result.stdout).ok()?;
        return value
            .trim()
            .trim_matches('\'')
            .rsplit_once(' ')
            .map(|(family, _)| family.into());
    }
    None
}

pub fn font(mono: bool) -> Option<(Vec<u8>, u32)> {
    let family =
        desktop_font(mono).unwrap_or_else(|| if mono { "monospace" } else { "sans-serif" }.into());
    let result = std::process::Command::new("/usr/bin/fc-match")
        .args(["--format", "%{file}\n%{index}", "--", &family])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let value = String::from_utf8(result.stdout).ok()?;
    let (file, index) = value.split_once('\n')?;
    let attrs = std::fs::metadata(file).ok()?;
    if !attrs.is_file() || attrs.len() > 64 * 1024 * 1024 {
        return None;
    }
    Some((
        std::fs::read(file).ok()?,
        index.trim().parse::<u32>().ok()? & 0xffff,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_grace_is_limited_to_login_and_ends_on_registration() {
        let mut tray = Tray {
            registered: Arc::new(AtomicBool::new(false)),
            login_deadline: None,
        };
        assert!(!tray.available());
        tray.login_deadline = Some(Instant::now());
        assert!(!tray.available());
        tray.login_deadline = Some(Instant::now() + Duration::from_secs(30));
        assert!(tray.available());
        tray.registered.store(true, Ordering::Relaxed);
        assert!(tray.available());
        tray.registered.store(false, Ordering::Relaxed);
        assert!(!tray.available());
        tray.registered.store(true, Ordering::Relaxed);
        assert!(tray.available());
    }

    #[test]
    fn locales() {
        for name in ["de_DE.UTF-8", "de-AT", "de:en", "de_CH", "DE"] {
            assert!(german_locale(name));
        }
        for name in ["C", "en_DE", "fr", ""] {
            assert!(!german_locale(name));
        }
    }
}
