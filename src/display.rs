use crate::language::tr;
use crate::{
    monitor::{Appearance, Column, Settings},
    quota::{Alert, Limit, Provider, QuotaView},
    ui::reset_label,
};
use chrono::{Local, TimeZone};
use eframe::egui::{
    self, Align2, Color32 as Color, FontId, Painter, Pos2, Rect, Sense, Ui, Vec2, vec2,
};

pub const BG: Color = Color::from_rgb(15, 17, 22);
pub const PANEL: Color = Color::from_rgb(33, 37, 46);
pub const DIM: Color = Color::from_rgb(161, 172, 190);
pub const TEXT: Color = Color::from_rgb(237, 241, 248);
pub const BLUE: Color = Color::from_rgb(151, 177, 255);
pub const GREEN: Color = Color::from_rgb(93, 248, 99);
pub const RED: Color = Color::from_rgb(255, 117, 111);
pub const AMBER: Color = Color::from_rgb(255, 199, 98);
pub const BLACK: Color = Color::from_rgb(5, 6, 11);

// Dark and light variants keep accent text legible in either system theme.
pub const PALETTE: [(Color, Color, &str, &str); 8] = [
    (
        Color::from_rgb(99, 226, 197),
        Color::from_rgb(0, 104, 89),
        "Mint",
        "Mint",
    ),
    (
        Color::from_rgb(112, 208, 255),
        Color::from_rgb(0, 97, 145),
        "Himmelblau",
        "Sky",
    ),
    (
        Color::from_rgb(143, 173, 255),
        Color::from_rgb(36, 75, 177),
        "Blau",
        "Blue",
    ),
    (
        Color::from_rgb(197, 162, 255),
        Color::from_rgb(103, 60, 159),
        "Violett",
        "Violet",
    ),
    (
        Color::from_rgb(255, 154, 207),
        Color::from_rgb(163, 39, 103),
        "Rosa",
        "Pink",
    ),
    (
        Color::from_rgb(255, 170, 123),
        Color::from_rgb(152, 64, 15),
        "Pfirsich",
        "Peach",
    ),
    (
        Color::from_rgb(243, 220, 114),
        Color::from_rgb(116, 84, 0),
        "Gold",
        "Gold",
    ),
    (
        Color::from_rgb(147, 232, 115),
        Color::from_rgb(42, 105, 14),
        "Grün",
        "Green",
    ),
];

impl Appearance {
    pub fn accent(self, p: Provider, default: Color) -> Color {
        match self.colors[p as usize] {
            0 => default,
            n => PALETTE[n - 1].0,
        }
    }

    pub fn surface(self, base: Color, dark: bool, panel: bool) -> Color {
        let mut color = themed(base, dark);
        if self.background != 0 {
            let tint = themed(PALETTE[self.background - 1].0, dark);
            color = color.lerp_to_gamma(tint, if panel { 0.14 } else { 0.095 });
        }
        // Panel and clear layers compose to the requested transparency.
        let t = self.transparency as f32 / 100.;
        let pass = t.sqrt();
        color.gamma_multiply(1. - pass)
    }
}

pub fn themed(color: Color, dark: bool) -> Color {
    if dark {
        return color;
    }
    if let Some(entry) = PALETTE.iter().find(|entry| entry.0 == color) {
        return entry.1;
    }
    match color {
        BG => Color::from_rgb(240, 244, 249),
        PANEL => Color::from_rgb(220, 227, 237),
        BLACK => Color::WHITE,
        TEXT => Color::from_rgb(23, 33, 48),
        DIM => Color::from_rgb(73, 89, 108),
        GREEN => Color::from_rgb(15, 128, 56),
        BLUE => Color::from_rgb(36, 80, 172),
        RED => Color::from_rgb(188, 41, 38),
        AMBER => Color::from_rgb(155, 87, 0),
        _ => match color.to_array() {
            [18, 30, 34, _] => Color::from_rgb(249, 255, 253),
            [32, 27, 32, _] => Color::from_rgb(255, 251, 249),
            [100, 222, 194, _] => Color::from_rgb(0, 115, 98),
            [247, 158, 118, _] => Color::from_rgb(175, 77, 32),
            [174, 157, 254, _] => Color::from_rgb(108, 69, 183),
            [79, 98, 149, _] | [57, 75, 120, _] => Color::from_rgb(174, 201, 250),
            [56, 62, 76, _] | [50, 56, 70, _] => Color::from_rgb(200, 215, 238),
            [61, 65, 75, _] | [54, 58, 66, _] => Color::from_rgb(218, 225, 230),
            _ => color,
        },
    }
}

pub fn accent(p: Provider) -> Color {
    match p {
        Provider::Codex => Color::from_rgb(100, 222, 194),
        Provider::Claude => Color::from_rgb(247, 158, 118),
        Provider::Agy => GREEN,
    }
}

pub fn level_color(alert: Alert, normal: Color) -> Color {
    match alert {
        Alert::Empty | Alert::Critical => RED,
        Alert::Low => AMBER,
        Alert::Normal => normal,
    }
}

pub fn clock(t: i64) -> String {
    Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn countdown(seconds: i64) -> String {
    let m = seconds.max(0) / 60;
    if m >= 1440 {
        format!("{}d {}h {}m", m / 1440, m % 1440 / 60, m % 60)
    } else if m >= 60 {
        format!("{}h {}m", m / 60, m % 60)
    } else {
        format!("{m}m {}s", seconds.max(0) % 60)
    }
}

// Keep geometry, text, controls and hit testing in the same logical coordinates.
#[derive(Clone)]
pub struct Canvas {
    pub appearance: Appearance,
    pub quota_view: Option<QuotaView>,
    pub p: Painter,
    pub origin: Pos2,
    pub s: f32,
    pub w: f32,
    pub h: f32,
}

impl Canvas {
    pub fn color(&self, color: Color) -> Color {
        themed(color, self.p.ctx().theme() == egui::Theme::Dark)
    }

    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.s
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w, h) * self.s)
    }
    pub fn panel(&self, rect: Rect, radius: f32, color: Color) {
        let bg = self
            .appearance
            .surface(color, self.p.ctx().theme() == egui::Theme::Dark, true);
        self.p.rect_filled(rect, radius * self.s, bg);
    }
    pub fn fill(&self, rect: Rect, r: f32, c: Color) {
        self.p.rect_filled(rect, r * self.s, self.color(c));
    }
    pub fn text(&self, x: f32, y: f32, text: impl ToString, sz: f32, c: Color) {
        self.p.text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(sz * self.s),
            self.color(c),
        );
    }
    pub fn mono(&self, x: f32, y: f32, text: impl ToString, sz: f32, c: Color) {
        self.p.text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            text,
            FontId::monospace(sz * self.s),
            self.color(c),
        );
    }
    pub fn right(&self, x: f32, y: f32, text: impl ToString, sz: f32, c: Color) {
        self.p.text(
            self.at(x, y),
            Align2::RIGHT_CENTER,
            text,
            FontId::monospace(sz * self.s),
            self.color(c),
        );
    }
    pub fn button(&self, ui: &mut Ui, id: &str, rect: Rect, text: &str, active: bool) -> bool {
        self.button_response(ui, id, rect, text, active).clicked()
    }
    pub fn button_response(
        &self,
        ui: &mut Ui,
        id: &str,
        rect: Rect,
        text: &str,
        active: bool,
    ) -> egui::Response {
        let response = ui
            .interact(rect, ui.scope_id().with(id), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = response.hovered() || response.has_focus();
        self.fill(
            rect,
            6.,
            match (active, hover) {
                (true, true) => Color::from_rgb(79, 98, 149),
                (true, false) => Color::from_rgb(57, 75, 120),
                (_, true) => Color::from_rgb(56, 62, 76),
                _ => PANEL,
            },
        );
        let ink = self.color(TEXT);
        let label = self
            .p
            .layout_no_wrap(text.into(), FontId::proportional(14. * self.s), ink);
        let available = (rect.width() - 8. * self.s).max(1.);
        let label = if label.size().x > available {
            let size = 14. * self.s * available / label.size().x;
            self.p
                .layout_no_wrap(text.into(), FontId::proportional(size), ink)
        } else {
            label
        };
        self.p
            .galley(rect.center() - label.size() * 0.5, label, ink);
        response
    }
    pub fn crew_button(&self, ui: &mut Ui, rect: Rect, active: bool) -> bool {
        self.button_response(ui, "providers", rect, "Crew", active)
            .on_hover_text(tr(
                "Wer ist mit an Bord? Programme auswählen und sortieren.",
                "Who's on board? Choose and reorder your clients.",
            ))
            .clicked()
    }

    pub fn wrapped(&self, x: f32, y: f32, text: &str, size: f32, color: Color) -> f32 {
        let color = self.color(color);
        let g = self.p.layout(
            text.to_string(),
            FontId::monospace(size * self.s),
            color,
            (self.w - x - 16.) * self.s,
        );
        let h = g.size().y / self.s;
        self.p.galley(self.at(x, y), g, color);
        h
    }

    fn meter(&self, [x, y, w, h]: [f32; 4], ratio: f32, color: Color, segments: usize) {
        let gap = if segments == 1 { 0. } else { 2. };
        let cell = (w + gap) / segments as f32;
        for i in 0..segments {
            let left = x + i as f32 * cell;
            self.fill(
                self.rect(left, y, cell - gap, h),
                0.,
                Color::from_rgb(61, 65, 75),
            );
            let amount = (ratio * segments as f32 - i as f32).clamp(0., 1.);
            if amount > 0. {
                self.fill(self.rect(left, y, (cell - gap) * amount, h), 0., color);
            }
        }
    }
}

pub fn scrolled(
    ui: &mut Ui,
    area: Rect,
    parent: &Canvas,
    key: &str,
    keyboard: bool,
    paint: impl FnOnce(&Canvas) -> f32,
) {
    let s = parent.s;
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(key).max_rect(area));
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(key)
        .auto_shrink([false, false]);
    if keyboard {
        use egui::Key;
        let jump = ui.input(|i| {
            [
                (Key::Home, -1e6),
                (Key::End, 1e6),
                (Key::PageUp, -area.height() * 0.85),
                (Key::PageDown, area.height() * 0.85),
                (Key::ArrowUp, -36. * s),
                (Key::ArrowDown, 36. * s),
            ]
            .into_iter()
            .find(|(k, _)| i.key_pressed(*k))
            .map(|(_, d)| d)
        });
        if let Some(d) = jump {
            let id = ui.scope_id().with(("page", key));
            let offset = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_default();
            scroll = scroll.vertical_scroll_offset((offset + d).max(0.));
        }
    }
    let result = scroll.show(&mut child, |inside| {
        let canvas = Canvas {
            appearance: parent.appearance,
            quota_view: parent.quota_view,
            p: inside.painter().clone(),
            origin: inside.max_rect().min,
            s,
            w: area.width() / s,
            h: area.height() / s,
        };
        let height = paint(&canvas);
        inside.set_min_size(vec2(area.width() - 2., height * s));
    });
    if keyboard {
        let id = ui.scope_id().with(("page", key));
        ui.data_mut(|d| d.insert_temp(id, result.state.clamped_offset().y));
    }
}

fn relative(row: &Limit, now: i64) -> String {
    match row.reset {
        Some(reset) if reset > now => format!(
            "{} {}",
            tr("Reset in", "Refreshes in"),
            countdown(reset - now)
        ),
        Some(_) => tr("Reset ausstehend", "Reset pending").to_string(),
        None if row.reset_text.is_some() => reset_label(row, now),
        None if row.remaining >= 100. => tr("Kontingent verfügbar", "Quota available").into(),
        _ => String::new(),
    }
}

fn status(col: &Column) -> String {
    if col.busy() {
        return tr("Abruf …", "Checking …").into();
    }
    let time = col.updated.map(clock).unwrap_or_default();
    if col.error.is_some() {
        format!("{}  {time}", tr("Fehler", "Error"))
    } else {
        time
    }
}

pub fn columns(ui: &mut Ui, canvas: &Canvas, cols: &[Column], now: i64) -> Option<usize> {
    let mut clicked = None;
    let width = (canvas.w - 12.) / cols.len() as f32;
    for (index, col) in cols.iter().enumerate() {
        let x = 12. + index as f32 * width;
        let p = col.provider;
        let w = width - 12.;
        let bg = match p {
            Provider::Codex => Color::from_rgb(18, 30, 34),
            Provider::Claude => Color::from_rgb(32, 27, 32),
            Provider::Agy => BLACK,
        };
        let rect = canvas.rect(x, 57., w, canvas.h - 103.);
        canvas.panel(rect, 10., bg);
        let c = Canvas {
            origin: rect.min,
            w,
            h: rect.height() / canvas.s,
            ..canvas.clone()
        };
        let accent = c.appearance.accent(p, accent(p));
        c.fill(c.rect(16., 13., 30., 30.), 7., accent.gamma_multiply(0.16));
        match p {
            Provider::Codex => c.mono(21., 27., ">_", 16., accent),
            Provider::Claude => {
                for i in 0..12 {
                    let v = Vec2::angled(i as f32 * std::f32::consts::TAU / 12.) * c.s;
                    let pos = c.at(31., 28.);
                    c.p.line_segment([pos + v * 1.5, pos + v * 10.], (2.3 * c.s, c.color(accent)));
                }
            }
            Provider::Agy => {
                for (i, color) in [BLUE, Color::from_rgb(77, 205, 252), GREEN, AMBER, RED]
                    .into_iter()
                    .enumerate()
                {
                    let d = (i as i32 - 2).unsigned_abs() as f32;
                    c.fill(
                        c.rect(20. + i as f32 * 4.5, 19. + d * 5., 4.5, 8.),
                        0.,
                        color,
                    );
                }
            }
        }
        c.text(57., 27., p.title(), 19., c.appearance.accent(p, TEXT));
        c.right(
            w - 16.,
            28.,
            status(col),
            13.,
            if col.error.is_some() { RED } else { DIM },
        );
        c.fill(
            c.rect(16., 54., w - 32., 1.),
            0.,
            Color::from_rgb(54, 58, 66),
        );
        if ui
            .interact(
                c.rect(0., 0., w, 52.),
                ui.scope_id().with(("focus", index)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("In der Terminalansicht öffnen", "Open in terminal view"))
            .clicked()
        {
            clicked = Some(index);
        }
        scrolled(
            ui,
            c.rect(0., 58., w, c.h - 64.),
            &c,
            p.cli(),
            false,
            |body| column_body(body, col, now),
        );
    }
    clicked
}

fn error_details(c: &Canvas, col: &Column, mut y: f32, font: f32) -> f32 {
    if let Some(error) = col.error {
        y += c.wrapped(16., y, error.message(), font, RED) + 10.;
        let retry = tr("Im Monitor F5 drücken.", "Press F5 in the monitor.");
        y += c.wrapped(
            16.,
            y,
            &error.checklist(col.provider, retry),
            font - 1.,
            TEXT,
        ) + 14.;
        if col.updated.is_some() {
            y += c.wrapped(
                16.,
                y,
                tr("Letzter Stand · veraltet", "Last reading · stale"),
                font - 1.,
                AMBER,
            ) + 8.;
        }
    }
    y
}

fn column_body(c: &Canvas, col: &Column, now: i64) -> f32 {
    let mut y = error_details(c, col, 14., 14.);
    if col.rows.is_empty() && col.error.is_none() {
        c.text(
            16.,
            y + 12.,
            tr("Kontingente werden geladen …", "Loading quotas …"),
            15.,
            DIM,
        );
    }
    let p = col.provider;
    let view = p.quota_view(c.quota_view);
    let mut group = "";
    for row in &col.rows {
        let expired = row.reset.is_some_and(|t| t <= now);
        let normal = c.appearance.accent(
            p,
            match p {
                Provider::Claude => Color::from_rgb(174, 157, 254),
                _ => accent(p),
            },
        );
        let color = if col.error.is_some() || expired {
            DIM
        } else {
            level_color(row.alert(), normal)
        };
        if row.group != group {
            group = &row.group;
            if y > 20. {
                y += 7.;
            }
            y += c.wrapped(
                16.,
                y,
                &crate::language::window(group).to_uppercase(),
                13.,
                c.appearance.accent(p, accent(p)),
            ) + 7.;
        }
        let ratio = view.ratio(row);
        if p == Provider::Agy {
            c.mono(16., y + 9., crate::language::window(&row.window), 14., TEXT);
            c.right(c.w - 16., y + 9., view.percent(row, true), 14., color);
            c.mono(16., y + 32., "[", 15., TEXT);
            c.meter([26., y + 25., c.w - 52., 14.], ratio, color, 1);
            c.right(c.w - 16., y + 32., "]", 15., TEXT);
            c.mono(16., y + 54., relative(row, now), 13., color);
            y += 78.;
        } else {
            c.text(
                16.,
                y + 11.,
                crate::language::window(&row.window),
                16.,
                TEXT,
            );
            c.right(c.w - 16., y + 11., view.percent(row, false), 16., color);
            c.meter(
                [16., y + 33., c.w - 32., 16.],
                ratio,
                color,
                if p == Provider::Claude { 36 } else { 24 },
            );
            y += 60.;
            let label = reset_label(row, now);
            if !label.is_empty() {
                y += c.wrapped(16., y, &label, 14., DIM) + 6.;
            }
            if row.reset.is_some() && !expired {
                c.mono(16., y + 10., relative(row, now), 13., normal);
                y += 26.;
            }
            if row.alert() == Alert::Empty && col.error.is_none() && !expired {
                c.text(16., y + 12., view.alarm(row), 15., color);
                y += 26.;
            }
            y += 18.;
        }
    }
    y
}

pub fn terminal(c: &Canvas, cols: &[Column], focus: Option<usize>, now: i64) -> f32 {
    let mut y = 10.;
    for (_, col) in cols
        .iter()
        .enumerate()
        .filter(|(i, _)| focus.is_none_or(|f| f == *i))
    {
        let p = col.provider;
        let view = p.quota_view(c.quota_view);
        c.mono(
            12.,
            y + 10.,
            format!(
                "> {}    {}",
                p.title(),
                tr("Modelle & Kontingente", "Models & Quota")
            ),
            18.,
            c.appearance.accent(p, TEXT),
        );
        c.right(
            c.w - 20.,
            y + 10.,
            status(col),
            15.,
            if col.error.is_some() { RED } else { BLUE },
        );
        y += 36.;
        y = error_details(c, col, y, 16.);
        let mut group = "";
        for row in &col.rows {
            if row.group != group {
                group = &row.group;
                y += c.wrapped(
                    12.,
                    y,
                    &crate::language::window(group).to_uppercase(),
                    17.,
                    TEXT,
                ) + 3.;
                if !row.description.is_empty() {
                    y += c.wrapped(30., y, &row.description, 15., DIM) + 3.;
                }
                y += 10.;
            }
            let suffix = if row.window == "Five hours" {
                "Five Hour"
            } else {
                &row.window
            };
            c.mono(
                30.,
                y + 10.,
                format!(
                    "{} {}",
                    crate::language::window(suffix),
                    match view {
                        QuotaView::Remaining => tr("· Restkontingent", "Limit Remaining"),
                        QuotaView::Used => tr("· Verbraucht", "· Used"),
                    }
                ),
                17.,
                TEXT,
            );
            let color = if col.error.is_some() || row.reset.is_some_and(|t| t <= now) {
                DIM
            } else {
                level_color(row.alert(), c.appearance.accent(p, GREEN))
            };
            c.mono(46., y + 31., "[", 18., TEXT);
            c.meter([58., y + 22., c.w - 187., 18.], view.ratio(row), color, 1);
            c.mono(
                c.w - 128.,
                y + 31.,
                format!("] {}", view.number(row, true)),
                17.,
                if row.alert() == Alert::Normal {
                    TEXT
                } else {
                    color
                },
            );
            c.mono(48., y + 53., relative(row, now), 16., color);
            y += 83.;
        }
        c.fill(c.rect(12., y, c.w - 30., 1.), 0., PANEL);
        y += 20.;
    }
    y
}

pub fn compact_label(provider: Provider, row: &Limit) -> String {
    let source = match (provider, row.group.as_str()) {
        (Provider::Agy, g) if g.to_lowercase().starts_with("gemini") => "Agy Gemini",
        (Provider::Agy, g) if g.to_lowercase().contains("claude") => "Agy C+G",
        (Provider::Claude, "all models" | "") => "Claude",
        (_, "") => provider.title(),
        (_, group) => group,
    };
    let duration = match row.window.as_str() {
        "Weekly" | "Current week" => tr("7T", "7d").to_string(),
        "Current session" => tr("Sitzung", "Session").to_string(),
        "Five hours" => "5h".to_string(),
        w => w.replace(" hours", "h").replace(" days", tr("T", "d")),
    };
    format!("{source} · {duration}")
}

fn compact_value(row: &Limit, stale: bool, view: QuotaView) -> String {
    if stale {
        "—".into()
    } else {
        view.number(row, false)
    }
}

fn compact_cell(width: f32, count: usize) -> f32 {
    // At 573 points eight readings still fit alongside zoom and restore.
    ((width - 105.) / count.max(1) as f32).max(43.)
}

fn compact_title(title: &str, width: f32) -> String {
    if width >= 85. {
        return title.to_owned();
    }
    title
        .replace("Agy Gemini", "Gem")
        .replace("Agy C+G", "C+G")
        .replace(" · ", " ")
        .replace("Claude Sitzung", "Claude S.")
        .replace("Claude Session", "Claude S.")
}

// One slot per reported window. Empty or stale readings must never look like zero.
pub fn compact_view(
    ui: &mut Ui,
    columns: &[Column],
    now: i64,
    settings: &Settings,
) -> (bool, egui::Response) {
    let appearance = settings.appearance;
    let s = settings.compact_percent as f32 / 100.;
    let area = ui.max_rect();
    let c = Canvas {
        appearance,
        quota_view: settings.quota_view,
        p: ui.painter().clone(),
        origin: area.min,
        w: area.width() / s,
        h: area.height() / s,
        s,
    };
    let count = columns
        .iter()
        .map(|col| col.rows.len().max(1))
        .sum::<usize>()
        .max(1);
    let cell = compact_cell(c.w, count);
    let rect = c.rect(0., 0., c.w - 105., c.h);
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.set_clip_rect(rect);
    egui::ScrollArea::horizontal()
        .auto_shrink([false, false])
        .show(&mut body, |row_ui| {
            let origin = row_ui.max_rect().min;
            let mut x = 0.;
            for col in columns {
                for i in 0..col.rows.len().max(1) {
                    let d = Canvas {
                        origin: origin + vec2(x * s, 0.),
                        p: row_ui.painter().clone(),
                        ..c.clone()
                    };
                    let p = col.provider;
                    let view = p.quota_view(c.quota_view);
                    let (title, number, color, tip) = if let Some(row) = col.rows.get(i) {
                        let stale = col.error.is_some() || row.reset.is_some_and(|t| t <= now);
                        (
                            compact_label(p, row),
                            compact_value(row, stale, view),
                            if stale {
                                DIM
                            } else {
                                level_color(row.alert(), appearance.accent(p, accent(p)))
                            },
                            format!(
                                "{} · {}\n{}",
                                p.title(),
                                row.label(),
                                if stale {
                                    tr("Kein aktueller Stand", "No current reading")
                                } else {
                                    match view {
                                        QuotaView::Remaining => {
                                            tr("Restkontingent", "Remaining quota")
                                        }
                                        QuotaView::Used => {
                                            tr("Verbrauchtes Kontingent", "Used quota")
                                        }
                                    }
                                }
                            ),
                        )
                    } else {
                        (
                            p.title().into(),
                            if col.busy() { "…" } else { "—" }.into(),
                            DIM,
                            status(col),
                        )
                    };
                    let r = d.rect(3., 4., cell - 5., 52.);
                    d.panel(r, 5., PANEL);
                    let painter = d.p.with_clip_rect(r.intersect(rect));
                    let title = compact_title(&title, cell);
                    let space = (r.width() - 3. * s).max(1.);
                    for (text, y, mut font, ink) in [
                        (title, 17., FontId::proportional(13. * s), TEXT),
                        (number, 39., FontId::monospace(18. * s), color),
                    ] {
                        // Measure actual platform glyphs, including fractional percentages.
                        let color = d.color(ink);
                        let mut galley = painter.layout_no_wrap(text.clone(), font.clone(), color);
                        for _ in 0..3 {
                            if galley.size().x <= space {
                                break;
                            }
                            font.size *= (space / galley.size().x) * 0.96;
                            galley = painter.layout_no_wrap(text.clone(), font.clone(), color);
                        }
                        let pos = egui::pos2(r.center().x, d.at(0., y).y) - galley.size() * 0.5;
                        painter.galley(pos, galley, color);
                    }
                    // A compact window may be only 31 points tall.
                    let tip = match col.error {
                        Some(error) if error.check_login() => {
                            tr("Login prüfen · M für Hilfe", "Check login · M for help")
                        }
                        Some(_) => tr(
                            "Abruf fehlgeschlagen · M für Hilfe",
                            "Check failed · M for help",
                        ),
                        None => &tip,
                    };
                    row_ui
                        .interact(r, row_ui.scope_id().with((p.cli(), i)), Sense::hover())
                        .on_hover_text(tip);
                    x += cell;
                }
            }
            row_ui.set_min_size(vec2(x * s, 55. * s));
        });
    let zoom = c.rect(c.w - 102., 5., 56., 50.);
    let handle = ui
        .interact(
            zoom,
            ui.scope_id().with("compact-zoom"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .on_hover_text(tr(
            "Ziehen zum Skalieren · Klick für 100 %",
            "Drag to scale · Click for 100%",
        ));
    c.fill(zoom, 5., PANEL);
    let ink = c.color(if handle.hovered() || handle.dragged() {
        TEXT
    } else {
        BLUE
    });
    let mid = c.at(c.w - 74., 17.);
    c.p.line_segment(
        [mid - vec2(11., 0.) * s, mid + vec2(11., 0.) * s],
        (1.7 * s, ink),
    );
    for dx in [-1., 1.] {
        for dy in [-1., 1.] {
            c.p.line_segment(
                [
                    mid + vec2(dx * 11., 0.) * s,
                    mid + vec2(dx * 6., dy * 5.) * s,
                ],
                (1.7 * s, ink),
            );
        }
    }
    c.p.text(
        c.at(c.w - 74., 39.),
        Align2::CENTER_CENTER,
        format!("{:.0}%", s * 100.),
        FontId::proportional(14. * s),
        ink,
    );
    let r = c.rect(c.w - 42., 5., 38., 50.);
    let response = ui
        .interact(r, ui.scope_id().with("expand"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr(
            "Vollansicht · + / − für die Größe",
            "Restore window · + / − to resize",
        ));
    c.fill(r, 5., PANEL);
    let center = r.center();
    let stroke = (
        1.8 * s,
        c.color(if response.hovered() { BLUE } else { TEXT }),
    );
    for (a, b) in [
        ((-7., 6.), (7., -6.)),
        ((-3., -6.), (7., -6.)),
        ((7., -6.), (7., 4.)),
    ] {
        c.p.line_segment(
            [center + vec2(a.0, a.1) * s, center + vec2(b.0, b.1) * s],
            stroke,
        );
    }
    (response.clicked(), handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_strip_fits_eight_readings_and_both_controls() {
        assert_eq!(compact_cell(573., 8) * 8. + 105., 573.);
        assert_eq!(compact_title("Agy Gemini · 5h", 58.5), "Gem 5h");
        assert_eq!(compact_title("Agy C+G · 5h", 58.5), "C+G 5h");
        assert_eq!(compact_title("Agy Gemini · 5h", 110.), "Agy Gemini · 5h");
    }

    #[test]
    fn palette_preserves_warning_colors_and_background_alpha() {
        let mut a = Appearance::default();
        for dark in [false, true] {
            assert_eq!(a.surface(BG, dark, false), themed(BG, dark));
        }
        a.colors[Provider::Agy as usize] = 2;
        a.transparency = 35;
        a.background = 3;
        let tint = a.accent(Provider::Agy, GREEN);
        assert_ne!(themed(tint, true), themed(tint, false));
        assert_eq!(level_color(Alert::Low, tint), AMBER);
        assert_eq!(level_color(Alert::Empty, tint), RED);
        let alpha = |panel| a.surface(BG, true, panel).a() as f32 / 255.;
        assert!(((1. - alpha(false)) * (1. - alpha(true)) - 0.35).abs() < 0.01);
    }

    #[test]
    fn compact_and_meters_follow_quota_view_and_hide_stale_readings() {
        let mut row = Limit {
            window: "Current session".into(),
            group: String::new(),
            short: true,
            remaining: 16.,
            reset: None,
            reset_text: None,
            description: String::new(),
        };
        assert!(compact_label(Provider::Claude, &row).contains("Claude"));
        assert_eq!(compact_value(&row, false, QuotaView::Remaining), "16%");
        assert_eq!(compact_value(&row, false, QuotaView::Used), "84%");
        assert_eq!(QuotaView::Remaining.ratio(&row), 0.16);
        assert_eq!(QuotaView::Used.ratio(&row), 0.84);
        assert_eq!(compact_value(&row, true, QuotaView::Remaining), "—");
        assert_eq!(compact_value(&row, true, QuotaView::Used), "—");
        row.remaining = 0.001;
        assert_eq!(compact_value(&row, false, QuotaView::Remaining), "<0.01%");
        assert_eq!(compact_value(&row, false, QuotaView::Used), ">99.99%");
        row.remaining = 0.;
        assert_eq!(compact_value(&row, false, QuotaView::Remaining), "0%");
        assert_eq!(compact_value(&row, false, QuotaView::Used), "100%");
    }
}
