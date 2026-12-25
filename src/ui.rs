use crate::language::tr;
use crate::{
    display::*,
    monitor::{Appearance, Column, Settings},
    quota::{ALL, Alert, Limit, Provider, QuotaView},
};
use chrono::{Local, TimeZone};
use eframe::egui::{
    self, Color32 as Color, Context, Key, Sense, Ui, Vec2, ViewportCommand as View, vec2,
};
use std::time::{Duration, Instant};

pub fn reset_label(row: &Limit, now: i64) -> String {
    let Some(t) = row.reset else {
        return row
            .reset_text
            .as_ref()
            .map(|s| format!("{} {s}", tr("Reset", "Resets")))
            .unwrap_or_default();
    };
    if t <= now {
        return tr("Reset ausstehend", "Reset pending").into();
    }
    Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| {
            d.format(tr("Reset %d.%m. %H:%M", "Resets %b %d, %H:%M"))
                .to_string()
        })
        .unwrap_or_default()
}

fn design(settings: &Settings, chooser: bool) -> Vec2 {
    if chooser {
        vec2(460., 404.)
    } else if settings.terminal {
        vec2(736., 708.)
    } else {
        vec2((settings.sources.len() as f32 * 354. + 12.).max(424.), 564.)
    }
}

pub fn icon() -> egui::IconData {
    static ICON: std::sync::LazyLock<egui::IconData> = std::sync::LazyLock::new(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
            .expect("bundled icon")
    });
    ICON.clone()
}

fn about_photo(ctx: &Context) -> egui::TextureHandle {
    let id = egui::Id::unique("about-photo");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/about-logo.png"))
        .expect("bundled toucan photo");
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let texture = ctx.load_texture("toucan", pixels, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn compact_size(settings: &Settings) -> Vec2 {
    let width = settings
        .compact_width
        .unwrap_or(320. * settings.sources.len() as f32 + 54.);
    (vec2(width, 62.) * (settings.compact_percent as f32 / 100.)).round()
}

fn native_options(app: &App) -> eframe::NativeOptions {
    let settings = &app.settings;
    let choose = app.dialog();
    let base = design(settings, choose);
    let size = if choose { base } else { base * settings.scale };
    let mut options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(crate::platform::window)),
        persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("LLM Status Monitor {}", crate::VERSION))
            .with_transparent(!choose && settings.appearance.transparency > 0)
            // Transition after mapping. Early requests can be lost, while
            // winit on Windows skips a level it thinks is already active.
            .with_window_level(egui::WindowLevel::Normal)
            .with_app_id(
                [
                    if settings.terminal {
                        "llm-status-monitor-terminal"
                    } else {
                        match settings.sources.len() {
                            1 => "llm-status-monitor-single",
                            2 => "llm-status-monitor-pair",
                            _ => "llm-status-monitor",
                        }
                    },
                    "llm-status-monitor-mini",
                    "llm-status-monitor-settings",
                    "llm-status-monitor-about",
                ][app.slot()],
            )
            .with_icon(icon())
            .with_inner_size(size)
            .with_min_inner_size(if choose { base } else { base * 0.25 })
            .with_max_inner_size(if choose { base } else { base * 2. })
            .with_maximize_button(false),
        ..Default::default()
    };
    if app.compact && !choose {
        let size = compact_size(settings);
        let zoom = settings.compact_percent as f32 / 100.;
        options.viewport = options
            .viewport
            .with_inner_size(size)
            .with_min_inner_size([220. * zoom, size.y])
            .with_max_inner_size([8192. * zoom, size.y]);
    }
    if let Some(position) = app.position() {
        options.viewport = options.viewport.with_position(position);
    }
    options
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Show,
    Choose,
    Refresh,
    Quit,
}

pub fn run(settings: Settings, choose: bool, persist: bool, hidden: bool) -> eframe::Result {
    let mut app = App::new(settings, choose, persist);
    let (tx, rx) = std::sync::mpsc::channel();
    app.tray = match crate::platform::connect(tx, hidden, choose) {
        Ok(Some(tray)) => Some(tray),
        Ok(None) => return Ok(()), // Another instance received the request.
        Err(err) => {
            eprintln!("System tray unavailable: {err}");
            None
        }
    };
    app.actions = Some(rx);
    let mut visible = !hidden || choose || app.tray.is_none();
    loop {
        if visible {
            app.level_pending = true;
            app.startup = None;
            app.compact_drag = None;
            app.size = None;
            app.resizing = None;
            app.requested = None;
            app.reopen = false;
            app.placement = None;
            let options = native_options(&app);
            eframe::run_native(
                "LLM Status Monitor",
                options,
                Box::new(|cc| {
                    app.startup = Some(Instant::now());
                    crate::fonts::install(&cc.egui_ctx);
                    crate::platform::theme(&cc.egui_ctx);
                    Ok(Box::new(&mut app))
                }),
            )?;
            if app.dirty {
                app.store();
            }
            if app.reopen && !app.quit {
                continue;
            }
            if app.quit || app.tray.is_none() || app.columns.is_empty() {
                return Ok(());
            }
            app.compact = false;
            app.about = false;
            app.draft = None;
            visible = false;
        }
        // Keep the measurements and their deadlines alive without a GPU window.
        app.poll(None);
        if app.tray.is_none() {
            visible = true;
            continue;
        }
        let wait = app.tray.as_ref().unwrap().idle();
        match app.actions.as_ref().unwrap().recv_timeout(wait) {
            Ok(Action::Quit) => return Ok(()),
            Ok(Action::Refresh) => app.refresh(),
            Ok(action) => {
                if action == Action::Choose {
                    app.appearance_tab = false;
                    app.draft = Some(app.settings.clone());
                }
                visible = true;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(_) => {}
        }
    }
}

fn provider_row(
    c: &Canvas,
    p: Provider,
    y: f32,
    selected: &[Provider],
    hover: bool,
    dragging: bool,
) {
    let draggable = selected.len() > 1 && selected.contains(&p);
    let selected = selected.contains(&p);
    let rect = c.rect(20., y, c.w - 40., 37.);
    c.fill(
        rect,
        7.,
        if dragging {
            Color::from_rgb(57, 75, 120)
        } else if hover {
            Color::from_rgb(50, 56, 70)
        } else {
            PANEL
        },
    );
    c.fill(
        c.rect(34., y + 9., 19., 19.),
        4.,
        if selected {
            c.appearance.accent(p, accent(p))
        } else {
            DIM
        },
    );
    if selected {
        c.p.line_segment([c.at(38., y + 18.), c.at(42., y + 22.)], (2. * c.s, BG));
        c.p.line_segment([c.at(42., y + 22.), c.at(49., y + 14.)], (2. * c.s, BG));
    } else {
        c.fill(c.rect(36., y + 11., 15., 15.), 3., BG);
    }
    c.text(68., y + 18., p.title(), 17., TEXT);
    c.right(c.w - 63., y + 18., p.cli(), 14., DIM);

    if draggable {
        for x in [c.w - 43., c.w - 37.] {
            for dy in [12., 18., 24.] {
                c.p.circle_filled(c.at(x, y + dy), 1.6 * c.s, c.color(DIM));
            }
        }
    }
}

fn provider_list(ui: &mut Ui, c: &Canvas, sources: &mut Vec<Provider>) {
    const TOP: f32 = 76.;
    const STEP: f32 = 42.;
    let y = |i: usize| TOP + STEP * i as f32;
    let mut rows = sources.clone();
    rows.extend(ALL.into_iter().filter(|p| !sources.contains(p)));
    let mut hover = None;
    let mut floating = None;
    for (i, &p) in rows.iter().enumerate() {
        let draggable = i < sources.len() && sources.len() > 1;
        let sense = if draggable {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        // Keep the grab attached to the provider when it changes rows.
        let response = ui
            .interact(
                c.rect(20., y(i), c.w - 40., 37.),
                ui.scope_id().with(("select", p.cli())),
                sense,
            )
            .on_hover_cursor(if draggable {
                egui::CursorIcon::Grab
            } else {
                egui::CursorIcon::PointingHand
            });
        if response.hovered() || response.has_focus() {
            hover = Some(p);
        }
        if response.clicked() {
            if i < sources.len() {
                sources.remove(i);
            } else if sources.len() < crate::monitor::MAX_PROVIDERS {
                sources.push(p);
            }
            ui.ctx().request_repaint();
            break;
        }
        if draggable
            && (response.dragged() || response.drag_stopped())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let pointer_y = (pos.y - c.origin.y) / c.s;
            let target = (((pointer_y - TOP) / STEP) as usize).min(sources.len() - 1);
            if i != target {
                sources.remove(i);
                sources.insert(target, p);
                rows[..sources.len()].copy_from_slice(sources);
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                floating = Some((p, (pointer_y - 18.).clamp(TOP, y(sources.len() - 1))));
            }
            break;
        }
    }
    for (i, &p) in rows.iter().enumerate() {
        if floating.is_some_and(|(grabbed, _)| grabbed == p) {
            c.fill(
                c.rect(20., y(i), c.w - 40., 37.),
                7.,
                Color::from_rgb(56, 62, 76),
            );
        } else {
            provider_row(c, p, y(i), sources, hover == Some(p), false);
        }
    }
    if let Some((p, top)) = floating {
        provider_row(c, p, top, sources, false, true);
    }
}

fn appearance_picker(ui: &mut Ui, c: &Canvas, draft: &mut Settings) {
    let a = &mut draft.appearance;
    c.text(
        22.,
        64.,
        tr(
            "Farben · der erste Kreis stellt den Standard wieder her",
            "Colors · the first circle restores the default",
        ),
        14.,
        DIM,
    );
    for row in 0..=ALL.len() {
        let y = 95. + row as f32 * 36.;
        let (label, choice) = match ALL.get(row) {
            Some(&p) => (p.title(), &mut a.colors[p as usize]),
            None => (tr("Hintergrund", "Background"), &mut a.background),
        };
        c.text(22., y, label, 15., TEXT);
        for n in 0..=PALETTE.len() {
            let x = 154. + n as f32 * 34.;
            let pos = c.at(x, y);
            let (col, tip) = if n == 0 {
                (PANEL, tr("Standard", "Default"))
            } else {
                let (dark, _, de, en) = PALETTE[n - 1];
                (dark, tr(de, en))
            };
            let r = ui
                .interact(
                    c.rect(x - 16., y - 16., 32., 32.),
                    ui.scope_id().with(("color", row, n)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip);
            if r.clicked() {
                *choice = n;
            }
            c.p.circle_filled(pos, 10. * c.s, c.color(col));
            if n == 0 {
                c.p.line_segment(
                    [c.at(x - 5., y + 5.), c.at(x + 5., y - 5.)],
                    (1.7 * c.s, c.color(DIM)),
                );
            }
            if *choice == n || r.hovered() || r.has_focus() {
                c.p.circle_stroke(
                    pos,
                    13. * c.s,
                    (1.8 * c.s, c.color(if *choice == n { TEXT } else { DIM })),
                );
            }
        }
    }
    for (i, (label, mut val, lo, hi)) in [
        (
            tr("Transparenz", "Transparency"),
            a.transparency as u16,
            0,
            Appearance::MAX_TRANSPARENCY as u16,
        ),
        (
            tr("Kompaktgröße", "Compact size"),
            draft.compact_percent,
            50,
            160,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 239. + i as f32 * 35.;
        c.text(22., y, label, 15., TEXT);
        let slider = ui
            .interact(
                c.rect(146., y - 15., 232., 30.),
                ui.scope_id().with(("appearance-slider", i)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let span = (hi - lo) as f32;
        if (slider.clicked() || slider.dragged() || slider.drag_stopped())
            && let Some(pos) = slider.interact_pointer_pos()
        {
            let ratio = ((pos.x - c.at(156., y).x) / (208. * c.s)).clamp(0., 1.);
            val = lo + (ratio * span).round() as u16;
        }
        if slider.has_focus() {
            let delta = ui.input(|k| {
                k.key_pressed(Key::ArrowRight) as i32 - k.key_pressed(Key::ArrowLeft) as i32
            });
            val = (val as i32 + delta).clamp(lo as i32, hi as i32) as u16;
        }
        let length = 208. * (val - lo) as f32 / span;
        c.fill(
            c.rect(150., y - 4., 220., 8.),
            4.,
            Color::from_rgb(61, 65, 75),
        );
        c.fill(c.rect(150., y - 4., length + 6., 8.), 4., BLUE);
        let center = c.at(156. + length, y);
        c.p.circle_filled(
            center,
            7. * c.s,
            c.color(if slider.hovered() || slider.has_focus() {
                BLUE
            } else {
                TEXT
            }),
        );
        c.p.circle_stroke(center, 7. * c.s, (c.s, c.color(BG)));
        c.right(435., y, format!("{val} %"), 14., TEXT);
        if i == 0 {
            a.transparency = val as u8;
        } else {
            draft.compact_percent = val;
        }
    }
    let toggle = ui
        .interact(
            c.rect(20., 292., 420., 36.),
            ui.scope_id().with("on-top"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if toggle.clicked() {
        a.on_top = !a.on_top;
    }
    c.fill(
        c.rect(22., 301., 32., 18.),
        9.,
        if a.on_top { BLUE } else { DIM },
    );
    c.fill(
        c.rect(if a.on_top { 38. } else { 24. }, 303., 14., 14.),
        7.,
        BG,
    );
    c.text(
        66.,
        310.,
        tr("Immer im Vordergrund", "Always on top"),
        15.,
        if toggle.hovered() || toggle.has_focus() {
            BLUE
        } else {
            TEXT
        },
    );
}

struct App {
    level_pending: bool,
    compact_drag: Option<u16>,
    appearance_tab: bool,
    compact: bool,
    about: bool,
    reopen: bool,
    dirty: bool,
    tray: Option<crate::platform::Tray>,
    actions: Option<std::sync::mpsc::Receiver<Action>>,
    quit: bool,

    settings: Settings,
    draft: Option<Settings>,
    columns: Vec<Column>,
    focus: Option<usize>,
    persist: bool,
    save_failed: bool,
    size: Option<Vec2>,
    resizing: Option<(Vec2, Instant)>,
    requested: Option<Instant>,
    placement: Option<(Instant, egui::Pos2)>,
    startup: Option<Instant>,
}

impl App {
    fn new(settings: Settings, choose: bool, persist: bool) -> Self {
        let columns = if choose {
            vec![]
        } else {
            settings.sources.iter().copied().map(Column::new).collect()
        };
        Self {
            level_pending: true,
            compact_drag: None,
            appearance_tab: false,
            compact: false,
            about: false,
            reopen: false,
            dirty: false,
            tray: None,
            actions: None,
            quit: false,
            draft: choose.then(|| settings.clone()),
            columns,
            settings,
            focus: None,
            persist,
            save_failed: false,
            size: None,
            resizing: None,
            requested: None,
            placement: None,
            startup: Some(Instant::now()),
        }
    }
    fn dialog(&self) -> bool {
        self.about || self.draft.is_some()
    }
    fn slot(&self) -> usize {
        if self.about {
            3
        } else if self.draft.is_some() {
            2
        } else if self.compact {
            1
        } else {
            0
        }
    }
    fn position(&self) -> Option<egui::Pos2> {
        self.settings.positions[self.slot()]
            .or(self.settings.positions[0])
            .filter(|pos| pos.iter().all(|n| n.is_finite() && n.abs() < 32000.))
            .map(egui::Pos2::from)
    }
    fn mapped_level(&mut self, elapsed: Duration) -> Option<egui::WindowLevel> {
        if !self.level_pending || elapsed < Duration::from_millis(150) {
            return None;
        }
        self.level_pending = false;
        Some(if self.settings.appearance.on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        })
    }
    fn restore(&mut self, ctx: &Context) {
        if let Some(start) = self.startup
            && let Some(level) = self.mapped_level(start.elapsed())
        {
            ctx.send_viewport_cmd(View::WindowLevel(level));
        }
        // Some window managers report the client origin but move the outer
        // frame. Compensate for the measured decoration offset once.
        if let Some((sent, target)) = self.placement {
            if sent.elapsed() < Duration::from_millis(130) {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            self.placement = None;
            if let Some(actual) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
                let delta = target - actual;
                if (1.0..96.0).contains(&delta.abs().max_elem()) {
                    ctx.send_viewport_cmd(View::OuterPosition(target + delta));
                    self.requested = Some(Instant::now());
                }
            }
        }

        let Some(start) = self.startup else {
            return;
        };
        // Window managers can replay saved geometry in several passes after
        // mapping. Do not treat their intermediate sizes as a user drag.
        let delay = if std::env::var_os("KDE_FULL_SESSION").is_some() {
            2100
        } else {
            260
        };
        if start.elapsed() < Duration::from_millis(delay) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.startup = None;
        let mut size = design(&self.settings, self.dialog());
        if self.compact {
            size = compact_size(&self.settings);
        } else if !self.dialog() {
            size *= self.settings.scale;
        }
        if ctx.input(|i| {
            i.viewport()
                .inner_rect
                .is_some_and(|r| (r.size() - size).abs().max_elem() > 1.)
        }) {
            ctx.send_viewport_cmd(View::InnerSize(size));
        }
        if let Some(position) = self.position()
            && ctx.input(|i| {
                i.viewport()
                    .outer_rect
                    .is_some_and(|r| (r.min - position).abs().max_elem() > 0.9)
            })
        {
            self.placement = Some((Instant::now(), position));
            ctx.send_viewport_cmd(View::OuterPosition(position));
        }
        self.requested = Some(Instant::now());
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    fn track_position(&mut self, ctx: &Context) {
        if self.reopen
            || self.placement.is_some()
            || self.startup.is_some()
            || self
                .requested
                .is_some_and(|t| t.elapsed() < Duration::from_millis(300))
        {
            return;
        }
        let Some(rect) = ctx.input(|i| i.viewport().outer_rect) else {
            return;
        };
        let slot = self.slot();
        let pos = Some([rect.min.x, rect.min.y]);
        if self.settings.positions[slot] != pos {
            self.settings.positions[slot] = pos;
            self.dirty = true;
        }
        if slot == 1 && self.compact_drag.is_none() {
            let width = ctx.input(|i| {
                i.viewport().inner_rect.map(|r| {
                    (r.width() * 100. / self.settings.compact_percent as f32).clamp(220., 8192.)
                })
            });
            if width.is_some()
                && ctx.input(|i| {
                    i.viewport()
                        .inner_rect
                        .is_some_and(|r| (r.width() - compact_size(&self.settings).x).abs() > 0.9)
                })
            {
                self.settings.compact_width = width;
                self.dirty = true;
            }
        }
        if self.dirty && ctx.input(|i| i.viewport().close_requested()) {
            self.store();
        }
    }
    fn reopen(&mut self, ctx: &Context) {
        self.reopen = true;
        ctx.send_viewport_cmd(View::Close);
    }
    fn minimize(&mut self, ctx: &Context) {
        if self.columns.is_empty() || self.reopen {
            return;
        }
        if self.compact {
            if self.tray.is_some() {
                ctx.send_viewport_cmd(View::Close);
            }
            return;
        }
        self.draft = None;
        self.about = false;
        self.compact = true;
        self.reopen(ctx);
    }
    fn refresh(&mut self) {
        for col in &mut self.columns {
            col.due = 0;
        }
    }
    fn poll(&mut self, ctx: Option<&Context>) {
        let now = Local::now().timestamp();
        for col in &mut self.columns {
            col.tick(ctx, now, &self.settings);
        }
        if self.tray.as_mut().is_some_and(|t| !t.available()) {
            self.tray = None;
        }
    }
    fn store(&mut self) {
        self.dirty = false;
        if self.persist {
            self.save_failed = self.settings.save().is_err();
        }
    }
    fn select(&mut self, mut settings: Settings) {
        settings.positions = self.settings.positions;
        if settings.sources.len() != self.settings.sources.len()
            || settings
                .sources
                .iter()
                .any(|p| !self.settings.sources.contains(p))
        {
            settings.compact_width = None;
        }

        let mut old = std::mem::take(&mut self.columns);
        self.columns = settings
            .sources
            .iter()
            .map(|&p| {
                old.iter()
                    .position(|c| c.provider == p)
                    .map(|i| old.remove(i))
                    .unwrap_or_else(|| Column::new(p))
            })
            .collect();
        let change = (settings.minutes - self.settings.minutes) * 60;
        for col in &mut self.columns {
            if col.due > 0 {
                col.due += change;
            }
        }
        if settings.sources != self.settings.sources {
            self.focus = None;
        }
        self.settings = settings;
        self.draft = None;
        self.store();
    }
    fn resize(&mut self, ctx: &Context) {
        let base = design(&self.settings, self.dialog());
        let scale = if self.dialog() {
            1.
        } else {
            self.settings.scale
        };
        ctx.send_viewport_cmd(View::MinInnerSize(if self.dialog() {
            base
        } else {
            base * 0.25
        }));
        ctx.send_viewport_cmd(View::MaxInnerSize(if self.dialog() {
            base
        } else {
            base * 2.
        }));
        ctx.send_viewport_cmd(View::InnerSize(base * scale));
        self.resizing = None;
        self.requested = Some(Instant::now());
        ctx.request_repaint();
    }
    fn canvas(&mut self, ui: &Ui) -> Canvas {
        let base = design(&self.settings, self.dialog());
        let area = ui.max_rect();
        let size = area.size();
        let last = self.size.replace(size).unwrap_or(size);
        if self
            .requested
            .is_some_and(|t| t.elapsed() > Duration::from_millis(600))
        {
            self.requested = None;
        }
        if last != size && self.startup.is_none() && self.requested.is_none() && !self.dialog() {
            let start = self.resizing.map_or(last, |r| r.0);
            self.resizing = Some((start, Instant::now()));
        }
        if let Some((start, since)) = self.resizing {
            if since.elapsed() > Duration::from_millis(230) {
                let delta = (size - start).abs();
                self.settings.scale = if delta.x < 1. {
                    size.y / base.y
                } else if delta.y < 1. {
                    size.x / base.x
                } else {
                    (size / base).min_elem()
                }
                .clamp(0.25, 2.);
                self.store();
                self.resize(ui.ctx());
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(60));
            }
        }
        let s = (size / base).min_elem();
        Canvas {
            appearance: self.draft.as_ref().unwrap_or(&self.settings).appearance,
            quota_view: self.settings.quota_view,
            origin: area.center() - base * s / 2.,
            p: ui.painter().clone(),
            w: base.x,
            h: base.y,
            s,
        }
    }
    fn picker(&mut self, ui: &mut Ui, c: &Canvas) {
        let draft = self.draft.as_mut().unwrap();
        if c.crew_button(ui, c.rect(20., 12., 205., 34.), !self.appearance_tab) {
            self.appearance_tab = false;
        }
        if c.button(
            ui,
            "appearance-tab",
            c.rect(231., 12., 209., 34.),
            tr("Darstellung", "Appearance"),
            self.appearance_tab,
        ) {
            self.appearance_tab = true;
        }
        if self.appearance_tab {
            appearance_picker(ui, c, draft);
        } else {
            c.text(
                22.,
                59.,
                tr(
                    "Anklicken zum Auswählen, ziehen zum Sortieren.",
                    "Click to select. Drag selected providers to reorder.",
                ),
                14.,
                DIM,
            );
            provider_list(ui, c, &mut draft.sources);
            let rect = c.rect(20., 207., c.w - 40., 34.);
            let toggle = ui
                .interact(rect, ui.scope_id().with("notify"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr(
                    "Auch bei fehlenden Kontingenten einmal an die Anmeldung erinnern.",
                    "Also remind me once to check my login if quota data is missing.",
                ));
            c.fill(
                c.rect(22., 215., 32., 18.),
                9.,
                if draft.notify { BLUE } else { DIM },
            );
            c.fill(
                c.rect(if draft.notify { 38. } else { 24. }, 217., 14., 14.),
                7.,
                BG,
            );
            c.text(
                66.,
                224.,
                match draft.quota_view {
                    Some(QuotaView::Remaining) | None => tr(
                        "Desktop-Hinweis bei 20 %, 5 % und 0 % Rest",
                        "Notify me at 20%, 5% and 0% remaining",
                    ),
                    Some(QuotaView::Used) => tr(
                        "Hinweis bei 80 %, 95 % und 100 % Verbrauch",
                        "Notify me at 80%, 95% and 100% used",
                    ),
                },
                15.,
                if toggle.hovered() || toggle.has_focus() {
                    BLUE
                } else {
                    TEXT
                },
            );
            if toggle.clicked() {
                draft.notify = !draft.notify;
            }
            let mode = if draft.quota_view.is_none() {
                tr("Wie beim Anbieter", "Client default")
            } else {
                tr("Anzeige für alle", "Show for all")
            };
            c.text(22., 266., mode, 15., TEXT);
            for (x, id, label, view) in [
                (
                    170.,
                    "remaining",
                    tr("Übrig", "Remaining"),
                    QuotaView::Remaining,
                ),
                (307., "used", tr("Verbraucht", "Used"), QuotaView::Used),
            ] {
                let active = draft.quota_view == Some(view);
                if c.button_response(ui, id, c.rect(x, 249., 133., 34.), label, active)
                    .on_hover_text(tr(
                        "Erneut anklicken für die Anzeige des jeweiligen Anbieters.",
                        "Click the active button again to use each client's default.",
                    ))
                    .clicked()
                {
                    draft.quota_view = (!active).then_some(view);
                    ui.ctx().request_repaint();
                }
            }
            c.text(
                22.,
                309.,
                tr("Aktualisieren alle", "Refresh every"),
                15.,
                TEXT,
            );
            if c.button(ui, "slower", c.rect(170., 292., 34., 34.), "−", false) {
                draft.minutes = (draft.minutes - 1).max(*crate::monitor::MINUTES.start());
            }
            ui.put(
                c.rect(210., 292., 56., 34.),
                egui::DragValue::new(&mut draft.minutes)
                    .range(crate::monitor::MINUTES)
                    .speed(0.25),
            );
            if c.button(ui, "faster", c.rect(272., 292., 34., 34.), "+", false) {
                draft.minutes = (draft.minutes + 1).min(*crate::monitor::MINUTES.end());
            }
            c.text(316., 309., tr("Min. (5–99)", "min (5–99)"), 15., DIM);
        }
        let n = draft.sources.len();
        if self.appearance_tab && n > 0 {
            if c.button(
                ui,
                "defaults",
                c.rect(20., 342., 138., 40.),
                tr("Zurücksetzen", "Reset appearance"),
                false,
            ) {
                draft.appearance = Appearance::default();
                draft.compact_percent = 100;
            }
        } else {
            c.text(
                22.,
                362.,
                match n {
                    0 => tr("Bitte auswählen", "Select a client"),
                    1 => tr("1 Spalte", "1 column"),
                    2 => tr("2 Spalten", "2 columns"),
                    _ => tr("3 Spalten", "3 columns"),
                },
                15.,
                if n == 0 { AMBER } else { DIM },
            );
        }
        let first = self.columns.is_empty();
        let cancel = !first
            && (c.button(
                ui,
                "cancel",
                c.rect(176., 342., 112., 40.),
                tr("Abbrechen", "Cancel"),
                false,
            ) || ui.input(|i| i.key_pressed(Key::Escape)));
        let submit = c.button(
            ui,
            "apply",
            c.rect(298., 342., 142., 40.),
            if first {
                tr("Monitor starten", "Start monitor")
            } else {
                tr("Übernehmen", "Apply")
            },
            n != 0,
        );
        if cancel {
            self.draft = None;
            self.reopen(ui.ctx());
        } else if n > 0
            && (submit
                || (ui.input(|i| i.key_pressed(Key::Enter))
                    && ui.memory(|m| m.focused().is_none())))
        {
            let next = self.draft.take().unwrap();
            self.select(next);
            self.reopen(ui.ctx());
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, c: &Canvas) -> bool {
        let term = self.settings.terminal;
        // A single column has 400 points between the two outer margins.
        let narrow = c.w < 560.;
        let [columns, terminal, compact, providers, appearance, refresh] = if narrow {
            [60., 63., 66., 64., 78., 49.]
        } else {
            [82., 88., 80., 85., 102., 108.]
        };
        let terminal_x = 12. + columns + 4.;
        let compact_x = terminal_x + terminal + 4.;
        let refresh_x = c.w - 12. - refresh;
        let appearance_x = refresh_x - 4. - appearance;
        let providers_x = appearance_x - 4. - providers;
        let a = c.button(
            ui,
            "columns",
            c.rect(12., 11., columns, 34.),
            tr("Spalten", "Columns"),
            !term,
        );
        let b = c.button(
            ui,
            "term",
            c.rect(terminal_x, 11., terminal, 34.),
            "Terminal",
            term,
        );
        if (a && term) || (b && !term) || ui.input(|i| i.key_pressed(Key::T)) {
            self.settings.terminal = !term;
            self.focus = None;
            self.store();
            self.resize(ui.ctx());
            return true;
        }
        if c.button(
            ui,
            "compact",
            c.rect(compact_x, 11., compact, 34.),
            tr("Kompakt", "Compact"),
            false,
        ) || ui.input(|i| i.key_pressed(Key::M))
        {
            self.minimize(ui.ctx());
            return true;
        }
        let choose = c.crew_button(ui, c.rect(providers_x, 11., providers, 34.), false);
        let customize = c.button(
            ui,
            "appearance",
            c.rect(appearance_x, 11., appearance, 34.),
            tr("Darstellung", "Appearance"),
            false,
        );
        if choose || customize {
            self.appearance_tab = customize;
            self.draft = Some(self.settings.clone());
            self.reopen(ui.ctx());
            return true;
        }
        let busy = self.columns.iter().any(Column::busy);
        if c.button(
            ui,
            "refresh",
            c.rect(refresh_x, 11., refresh, 34.),
            if narrow && busy {
                "…"
            } else if narrow {
                tr("Abruf", "Refresh")
            } else if busy {
                tr("Abruf …", "Checking …")
            } else {
                tr("Aktualisieren", "Refresh")
            },
            false,
        ) || ui.input(|i| i.key_pressed(Key::F5))
        {
            self.refresh();
            ui.ctx().request_repaint();
        }
        if c.w >= 700. {
            let text = if self.save_failed {
                Some((
                    tr(
                        "Einstellungen nicht gespeichert",
                        "Settings could not be saved",
                    )
                    .into(),
                    RED,
                ))
            } else {
                self.columns
                    .iter()
                    .filter(|col| col.error.is_none())
                    .flat_map(|col| col.rows.iter().map(move |row| (col.provider, row)))
                    .filter(|(_, r)| {
                        r.alert() != Alert::Normal
                            && r.reset.is_none_or(|t| t > Local::now().timestamp())
                    })
                    .max_by_key(|(_, r)| (r.short, r.alert()))
                    .map(|(provider, r)| {
                        let view = provider.quota_view(self.settings.quota_view);
                        let text = if c.w < 900. {
                            format!("{}\n{}", compact_label(provider, r), view.alarm(r))
                        } else {
                            format!("{} · {} · {}", provider.title(), r.label(), view.alarm(r))
                        };
                        (text, level_color(r.alert(), TEXT))
                    })
            };
            if let Some((text, color)) = text {
                let left = compact_x + compact + 8.;
                let rect = c.rect(left, 11., providers_x - left - 8., 34.);
                let font = egui::FontId::proportional(14. * c.s);
                let galley = c.p.layout_no_wrap(text.clone(), font, c.color(color));
                let galley = if galley.size().x > rect.width() || galley.size().y > rect.height() {
                    c.p.layout(
                        text,
                        egui::FontId::proportional(12. * c.s),
                        c.color(color),
                        rect.width(),
                    )
                } else {
                    galley
                };
                c.p.with_clip_rect(rect)
                    .galley(rect.center() - galley.size() / 2., galley, color);
            }
        } else if self.save_failed {
            c.text(238., c.h - 23., "!", 14., RED);
        }
        false
    }

    fn terminal_view(&mut self, ui: &mut Ui, c: &Canvas, now: i64) {
        let mut x = 12.;
        if self.columns.len() > 1 {
            for (index, title) in std::iter::once((None, tr("Alle", "All"))).chain(
                self.columns
                    .iter()
                    .enumerate()
                    .map(|(i, col)| (Some(i), col.provider.title())),
            ) {
                let w = if index.is_none() { 62. } else { 126. };
                if c.button(
                    ui,
                    title,
                    c.rect(x, 54., w, 30.),
                    title,
                    self.focus == index,
                ) {
                    self.focus = index;
                }
                x += w + 5.;
            }
        }
        let y = if self.columns.len() > 1 { 94. } else { 56. };
        let rect = c.rect(12., y, c.w - 24., c.h - y - 46.);
        c.panel(rect, 5., BLACK);
        let key = format!("terminal-{:?}-{}", self.focus, self.columns.len());
        scrolled(ui, rect, c, &key, true, |body| {
            terminal(body, &self.columns, self.focus, now)
        });
    }

    fn about(&mut self, ui: &mut Ui, c: &Canvas) {
        c.p.image(
            about_photo(ui.ctx()).id(),
            c.rect(18., 15., 94., 94.),
            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
            Color::WHITE,
        );
        c.text(126., 32., "LLM Status Monitor", 22., TEXT);
        c.right(c.w - 20., 32., format!("v{}", crate::VERSION), 18., BLUE);
        c.text(126., 68., "Copyright © 2026 S.F. WaveboSF", 16., TEXT);
        c.text(
            126.,
            98.,
            tr(
                "Veröffentlicht unter der MIT-Lizenz",
                "Released under the MIT License",
            ),
            15.,
            BLUE,
        );
        let rect = c.rect(18., 126., c.w - 36., 205.);
        c.fill(rect, 6., PANEL);
        scrolled(ui, rect, c, "license", true, |body| {
            22. + body.wrapped(
                12.,
                10.,
                &include_str!("../LICENSE")
                    .split("\n\n")
                    .map(|p| p.replace('\n', " "))
                    .collect::<Vec<_>>()
                    .join("\n\n"),
                13.,
                TEXT,
            )
        });
        if c.button(
            ui,
            "back",
            c.rect(c.w - 142., 348., 124., 36.),
            tr("Zurück", "Back"),
            true,
        ) || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.about = false;
            self.reopen(ui.ctx());
        }
    }
    fn footer(&mut self, ui: &mut Ui, c: &Canvas, now: i64) {
        let y = c.h - 23.;
        let next = self
            .columns
            .iter()
            .filter(|col| !col.busy())
            .map(|col| col.due)
            .min()
            .unwrap_or(now);
        let seconds = (next - now).max(0);
        let narrow = c.w < 560.;
        let font = if narrow { 12.5 } else { 14. };
        c.mono(
            12.,
            y,
            format!("Auto {:02}:{:02}", seconds / 60, seconds % 60),
            font,
            DIM,
        );
        if let Some(local) = Local.timestamp_opt(now, 0).single() {
            let stamp = local.format(tr("%d.%m.%Y %H:%M", "%Y-%m-%d %H:%M"));
            c.mono(if narrow { 96. } else { 114. }, y, stamp, font, TEXT);
        }
        if c.w >= 700. {
            let hints = if c.w >= 900. {
                tr(
                    "F5   Abruf      T   Ansicht      M   Mini",
                    "F5   Refresh      T   View      M   Mini",
                )
            } else {
                tr("F5   Abruf     T   Ansicht", "F5   Refresh     T   View")
            };
            c.text(280., y, hints, 13., DIM);
        }
        if c.button(
            ui,
            "about",
            if narrow {
                c.rect(c.w - 155., c.h - 39., 56., 31.)
            } else {
                c.rect(c.w - 193., c.h - 39., 76., 31.)
            },
            tr("Info", "About"),
            false,
        ) {
            self.about = true;
            self.reopen(ui.ctx());
        }
        let r = if narrow {
            c.rect(c.w - 94., c.h - 39., 82., 31.)
        } else {
            c.rect(c.w - 110., c.h - 39., 98., 31.)
        };
        let scale = ui
            .interact(r, ui.scope_id().with("scale"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text(tr(
                "Ziehen zum Skalieren · Klick für 100 %",
                "Drag to scale · Click for 100%",
            ));
        c.fill(r, 6., PANEL);
        c.right(
            c.w - 23.,
            y,
            format!("↔ {:3.0} %", c.s * 100.),
            15.,
            if scale.hovered() { TEXT } else { BLUE },
        );
        let delta = ui.input(|i| {
            if i.key_pressed(Key::Plus) {
                0.1
            } else if i.key_pressed(Key::Minus) {
                -0.1
            } else {
                0.
            }
        });
        if scale.clicked() || scale.dragged() || delta != 0. {
            self.settings.scale = if scale.clicked() {
                1.
            } else {
                (self.settings.scale + scale.drag_delta().x / c.w + delta).clamp(0.25, 2.)
            };
            self.resize(ui.ctx());
            if !scale.dragged() {
                self.store();
            }
        }
        if scale.drag_stopped() {
            self.store();
        }
    }
}

impl eframe::App for &mut App {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.dialog() {
            themed(BG, visuals.dark_mode)
        } else {
            self.settings
                .appearance
                .surface(BG, visuals.dark_mode, false)
        }
        .to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        crate::platform::theme(ctx);
        self.poll(Some(ctx));
        self.restore(ctx);
        self.track_position(ctx);
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.minimize(ctx);
        }
        if self.tray.is_some() {
            while let Ok(action) = self.actions.as_ref().unwrap().try_recv() {
                match action {
                    Action::Show | Action::Choose => {
                        if action == Action::Choose {
                            self.appearance_tab = false;
                            self.draft = Some(self.settings.clone());
                            self.about = false;
                            self.compact = false;
                            self.reopen(ctx);
                        } else if self.compact {
                            self.compact = false;
                            self.reopen(ctx);
                        }
                        ctx.send_viewport_cmd(View::Minimized(false));
                        ctx.send_viewport_cmd(View::Focus);
                    }
                    Action::Refresh => self.refresh(),
                    Action::Quit => {
                        self.quit = true;
                        ctx.send_viewport_cmd(View::Close);
                    }
                }
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        if self.reopen {
            return;
        }
        if self.compact {
            let step = ui.input(|i| {
                if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                    10
                } else if i.key_pressed(Key::Minus) {
                    -10
                } else {
                    0
                }
            });
            let (expand, handle) =
                compact_view(ui, &self.columns, Local::now().timestamp(), &self.settings);
            let old = self.settings.compact_percent;
            let mut next = old as i32 + step;
            if handle.clicked() {
                next = 100;
            } else if handle.dragged() {
                let start = *self.compact_drag.get_or_insert(old);
                let width = compact_size(&self.settings).x * 100. / old as f32;
                next = start as i32
                    + (handle.total_drag_delta().unwrap_or_default().x * 100. / width).round()
                        as i32;
            }
            if !handle.dragged() {
                self.compact_drag = None;
            }
            let next = next.clamp(50, 160) as u16;
            if next != old {
                self.settings.compact_percent = next;
                let size = compact_size(&self.settings);
                let zoom = next as f32 / 100.;
                let min = View::MinInnerSize(vec2(220. * zoom, size.y));
                let max = View::MaxInnerSize(vec2(8192. * zoom, size.y));
                // Relax the old bound before tightening the other one.
                for cmd in if next > old { [max, min] } else { [min, max] } {
                    ui.ctx().send_viewport_cmd(cmd);
                }
                ui.ctx().send_viewport_cmd(View::InnerSize(size));
                self.requested = Some(Instant::now());
                self.dirty = true;
                ui.ctx().request_repaint();
            }
            if (next != old && !handle.dragged()) || handle.drag_stopped() {
                self.store();
            }
            if expand || ui.input(|i| i.key_pressed(Key::M) || i.key_pressed(Key::Escape)) {
                self.compact = false;
                self.reopen(ui.ctx());
            } else if ui.input(|i| {
                (!handle.hovered()
                    && i.pointer
                        .button_double_clicked(egui::PointerButton::Primary))
                    || i.key_pressed(Key::F5)
            }) {
                self.refresh();
                ui.ctx().request_repaint();
            }
            return;
        }
        let c = self.canvas(ui);
        if self.about {
            self.about(ui, &c);
            return;
        }
        if self.draft.is_some() {
            self.picker(ui, &c);
            return;
        }
        let body = c.rect(
            12.,
            if self.settings.terminal && self.columns.len() > 1 {
                94.
            } else {
                56.
            },
            c.w - 24.,
            c.h - if self.settings.terminal && self.columns.len() > 1 {
                140.
            } else {
                102.
            },
        );
        if ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
                && i.pointer.interact_pos().is_some_and(|p| body.contains(p))
        }) {
            self.refresh();
            ui.ctx().request_repaint();
        }
        if self.toolbar(ui, &c) {
            return;
        }
        let now = Local::now().timestamp();
        if self.settings.terminal {
            self.terminal_view(ui, &c, now);
        } else if let Some(index) = columns(ui, &c, &self.columns, now) {
            self.focus = Some(index);
            self.settings.terminal = true;
            self.store();
            self.resize(ui.ctx());
        }
        self.footer(ui, &c, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::Provider::*;
    #[test]
    fn compact_scale_is_independent_and_windows_use_appearance() {
        let mut app = App::new(Settings::default(), false, false);
        assert_eq!(
            native_options(&app).viewport.window_level,
            Some(egui::WindowLevel::Normal)
        );
        app.settings.scale = 1.5;
        app.settings.compact_percent = 50;
        app.settings.appearance.transparency = 40;
        app.settings.appearance.on_top = true;
        for mini in [false, true] {
            app.compact = mini;
            let opts = native_options(&app).viewport;
            assert_eq!(
                opts.title,
                Some(format!("LLM Status Monitor {}", crate::VERSION))
            );
            assert_eq!(opts.transparent, Some(true));
            assert_eq!(opts.window_level, Some(egui::WindowLevel::Normal));
            app.level_pending = true;
            assert_eq!(app.mapped_level(Duration::ZERO), None);
            assert_eq!(
                app.mapped_level(Duration::from_millis(200)),
                Some(egui::WindowLevel::AlwaysOnTop)
            );
            assert_eq!(app.mapped_level(Duration::from_secs(2)), None);
            assert_eq!(
                opts.inner_size,
                Some(if mini {
                    vec2(507., 31.)
                } else {
                    vec2(1611., 846.)
                })
            );
        }
        app.compact = false;
        app.draft = Some(app.settings.clone());
        assert_eq!(native_options(&app).viewport.transparent, Some(false));
    }

    #[test]
    fn switching_quota_view_keeps_the_focused_client_and_deadline() {
        let mut app = App::new(Settings::default(), false, false);
        app.focus = Some(1);
        app.columns[1].due = 1210;
        let mut draft = app.settings.clone();
        draft.quota_view = Some(QuotaView::Used);
        app.select(draft);
        assert_eq!(app.settings.quota_view, Some(QuotaView::Used));
        assert_eq!(app.focus, Some(1));
        assert_eq!(app.columns[1].due, 1210);
    }

    #[test]
    fn applying_a_new_order_moves_readings_without_restarting_polling() {
        let mut app = App::new(Settings::default(), false, false);
        app.settings.compact_width = Some(820.);
        app.focus = Some(2);
        for (i, col) in app.columns.iter_mut().enumerate() {
            col.due = 100 + i as i64;
        }
        let mut draft = app.settings.clone();
        draft.sources = vec![Agy, Codex, Claude];
        app.select(draft);
        assert_eq!(app.settings.compact_width, Some(820.));
        assert_eq!(app.focus, None);
        assert_eq!(
            app.columns
                .iter()
                .map(|c| (c.provider, c.due))
                .collect::<Vec<_>>(),
            vec![(Agy, 102), (Codex, 100), (Claude, 101)]
        );
    }

    #[test]
    fn picker_is_quiet_and_changes_preserve_existing_poll_deadlines() {
        let mut app = App::new(Settings::default(), true, false);
        assert!(app.columns.is_empty());
        app.select(Settings::default());
        let wide = design(&app.settings, false);
        assert_eq!(app.columns.len(), 3);
        app.columns[2].due = 1042;
        app.select(Settings {
            sources: vec![Claude, Agy],
            ..Settings::default()
        });
        let mid = design(&app.settings, false);
        assert_eq!(app.columns.len(), 2);
        assert_eq!(app.columns[1].due, 1042);
        app.select(Settings {
            sources: vec![Agy],
            ..Settings::default()
        });
        let small = design(&app.settings, false);
        assert!(wide.x > mid.x && mid.x > small.x);
        assert_eq!(app.columns.len(), 1);
        assert_eq!(app.columns[0].due, 1042);
        app.select(Settings {
            sources: vec![Codex, Agy],
            terminal: true,
            ..Settings::default()
        });
        assert_eq!(app.columns[0].due, 0);
        assert_eq!(app.columns[1].due, 1042);
        app.select(Settings {
            minutes: 99,
            ..app.settings.clone()
        });
        assert_eq!(app.columns[0].due, 0);
        assert_eq!(app.columns[1].due, 1042 + (99 - 15) * 60);
    }
}
