// Per-user self-installer. Only the exact registered files are replaced or removed.
use crate::{VERSION, language::tr, platform};
use eframe::egui;
use std::{
    env, fs,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

const ID: &str = "llm-status-monitor";
const NAME: &str = "LLM Status Monitor";
const MARKER: &str = "X-LLM-Status-Monitor-Managed=true";
const ICON: &[u8] = include_bytes!("../assets/icon.png");
const NOTICE: &[u8] = include_bytes!("../assets/NOTICE.txt");

fn write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    tmp.persist(path)?;
    Ok(())
}
fn remove(path: &Path) -> io::Result<()> {
    if path.try_exists()? {
        fs::remove_file(path)?;
    }
    Ok(())
}
fn managed(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.lines().any(|l| l == MARKER))
}
fn valid(path: &Path) -> bool {
    path.is_absolute()
        && path
            .to_str()
            .is_some_and(|s| !s.chars().any(|c| c.is_control() || "\\\"$`%".contains(c)))
}
fn occupied(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "{} {}",
            tr("Datei bereits vorhanden", "File already exists"),
            path.display()
        ),
    )
}
struct Setup {
    folder: String,
    previous: Option<PathBuf>,
    manifest: PathBuf,
    menu: PathBuf,
    shortcut: PathBuf,
    login: PathBuf,
    desktop: bool,
    autostart: bool,
    start: bool,
    confirm: bool,
    message: String,
}
impl Setup {
    fn new() -> io::Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?);
        let config = platform::config_dir().ok_or(io::ErrorKind::NotFound)?;
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        let desktop = Command::new("/usr/bin/xdg-user-dir")
            .arg("DESKTOP")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join("Desktop"));
        let manifest = config.join(ID).join("installation");
        let previous = fs::read_to_string(&manifest)
            .ok()
            .map(PathBuf::from)
            .filter(|p| valid(p) && managed(&p.join("monitor.desktop")));
        let folder = previous
            .clone()
            .unwrap_or_else(|| home.join(".local/opt").join(ID))
            .display()
            .to_string();
        let shortcut = desktop.join(format!("{NAME}.desktop"));
        let login = config.join("autostart/llm-status-monitor.desktop");
        Ok(Self {
            folder,
            menu: data.join("applications/llm-status-monitor.desktop"),
            manifest,
            desktop: if previous.is_some() {
                managed(&shortcut)
            } else {
                desktop != home
            },
            autostart: previous.is_none() || managed(&login),
            previous,
            shortcut,
            login,
            start: true,
            confirm: false,
            message: String::new(),
        })
    }
    fn entry(dir: &Path, hidden: bool) -> String {
        let path = dir.display();
        let flags = if hidden { " --tray" } else { "" };
        let action = if hidden {
            String::new()
        } else {
            format!(
                "Actions=Setup;\n\n[Desktop Action Setup]\nName=Install or remove\nName[de]=Installieren oder entfernen\nExec=\"{path}/{ID}\" --setup\n"
            )
        };
        format!(
            "[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{path}/{ID}\"{flags}\nIcon={path}/monitor.png\nCategories=Utility;\nStartupWMClass={ID}\nTerminal=false\nStartupNotify=false\n{MARKER}\n{action}"
        )
    }
    fn install(&self) -> io::Result<PathBuf> {
        let dir = PathBuf::from(&self.folder);
        if !valid(&dir) || dir.parent().is_none() {
            return Err(io::Error::other(tr(
                "Bitte einen absoluten Ordner ohne Sonderzeichen wählen",
                "Choose an absolute folder without special characters",
            )));
        }
        for (path, enabled) in [
            (&self.menu, true),
            (&self.shortcut, self.desktop),
            (&self.login, self.autostart),
        ] {
            if enabled && path.try_exists()? && !managed(path) {
                return Err(occupied(path));
            }
        }
        let same = self.previous.as_ref() == Some(&dir);
        if !same
            && let Some(old) = &self.previous
            && old.canonicalize().ok() == dir.canonicalize().ok()
        {
            return Err(occupied(&dir));
        }
        for name in [ID, "monitor.png", "monitor.desktop", "monitor-notices.txt"] {
            let path = dir.join(name);
            if path.is_symlink() || (!same && path.try_exists()?) {
                return Err(occupied(&path));
            }
        }
        let entry = Self::entry(&dir, false);
        let app = dir.join(ID);
        write(&app, &fs::read(env::current_exe()?)?, 0o755)?;
        write(&dir.join("monitor.png"), ICON, 0o644)?;
        write(&dir.join("monitor-notices.txt"), NOTICE, 0o644)?;
        write(&dir.join("monitor.desktop"), entry.as_bytes(), 0o644)?;
        write(&self.menu, entry.as_bytes(), 0o644)?;
        for (path, enabled, hidden) in [
            (&self.shortcut, self.desktop, false),
            (&self.login, self.autostart, true),
        ] {
            if enabled {
                write(path, Self::entry(&dir, hidden).as_bytes(), 0o755)?;
            } else if managed(path) {
                remove(path)?;
            }
        }
        write(&self.manifest, self.folder.as_bytes(), 0o600)?;
        if !same && let Some(old) = &self.previous {
            Self::remove_files(old)?;
        }
        Ok(app)
    }
    fn remove_files(dir: &Path) -> io::Result<()> {
        if managed(&dir.join("monitor.desktop")) {
            for name in [ID, "monitor.png", "monitor-notices.txt", "monitor.desktop"] {
                remove(&dir.join(name))?;
            }
            let _ = fs::remove_dir(dir); // Only if empty.
        }
        Ok(())
    }
    fn uninstall(&self) -> io::Result<()> {
        if let Some(dir) = &self.previous {
            for path in [&self.menu, &self.shortcut, &self.login] {
                if managed(path) {
                    remove(path)?;
                }
            }
            Self::remove_files(dir)?;
            remove(&self.manifest)?;
        }
        Ok(())
    }
}
impl eframe::App for Setup {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        platform::theme(ctx);
        ctx.request_repaint_after(std::time::Duration::from_secs(5));
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::Frame::new().inner_margin(22).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10., 10.);
            ui.heading(format!("{NAME}   {VERSION}"));
            ui.label(tr(
                "Installation für dein Benutzerkonto",
                "Install for your account",
            ));
            ui.separator();
            ui.label(tr("Installationsordner", "Installation folder"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(356.));
                if ui.button(tr("Auswählen …", "Browse …")).clicked() {
                    let folder = self.folder.clone();
                    for (tool, args) in [
                        ("/usr/bin/kdialog", vec!["--getexistingdirectory", &folder]),
                        ("/usr/bin/zenity", vec!["--file-selection", "--directory"]),
                    ] {
                        if let Ok(o) = Command::new(tool).args(args).output() {
                            if o.status.success() {
                                self.folder = String::from_utf8_lossy(&o.stdout).trim().into();
                            }
                            break;
                        }
                    }
                }
            });
            ui.checkbox(
                &mut self.autostart,
                tr(
                    "Bei Anmeldung im Systembereich starten",
                    "Start in the system tray at login",
                ),
            );
            ui.checkbox(
                &mut self.desktop,
                tr("Desktop-Verknüpfung erstellen", "Create a desktop shortcut"),
            );
            ui.checkbox(
                &mut self.start,
                tr(
                    "Monitor nach der Installation öffnen",
                    "Open the monitor after installation",
                ),
            );
            ui.separator();
            ui.horizontal(|ui| {
                let install = if self.previous.is_some() {
                    tr("Aktualisieren / Reparieren", "Update / Repair")
                } else {
                    tr("Installieren", "Install")
                };
                if ui.button(egui::RichText::new(install).strong()).clicked() {
                    match self.install().and_then(|path| {
                        if self.start {
                            Command::new(path).spawn()?;
                        }
                        Ok(())
                    }) {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.message = e.to_string(),
                    }
                }
                if self.previous.is_some()
                    && ui
                        .button(if self.confirm {
                            tr("Entfernen bestätigen", "Confirm removal")
                        } else {
                            tr("Entfernen …", "Remove …")
                        })
                        .clicked()
                {
                    if self.confirm {
                        match self.uninstall() {
                            Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                            Err(e) => self.message = e.to_string(),
                        }
                    } else {
                        self.confirm = true;
                        self.message = tr(
                            "Einstellungen bleiben erhalten.",
                            "Your settings will be kept.",
                        )
                        .into();
                    }
                }
                if ui.button(tr("Abbrechen", "Cancel")).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.label(&self.message);
        });
    }
}
fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut setup = Setup::new()?;
    match args.first().map(String::as_str) {
        Some("--remove") => setup.uninstall()?,
        Some("--install-to") => {
            setup.folder = args.get(1).ok_or("Missing path")?.clone();
            setup.desktop = !args.iter().any(|a| a == "--no-desktop");
            setup.autostart = !args.iter().any(|a| a == "--no-autostart");
            setup.install()?;
        }
        _ => {
            let opts = eframe::NativeOptions {
                event_loop_builder: Some(Box::new(platform::window)),
                viewport: egui::ViewportBuilder::default()
                    .with_inner_size([548., 363.])
                    .with_min_inner_size([530., 350.])
                    .with_icon(crate::ui::icon()),
                ..Default::default()
            };
            eframe::run_native(
                "LLM Status Monitor Setup",
                opts,
                Box::new(move |cc| {
                    crate::fonts::install(&cc.egui_ctx);
                    platform::theme(&cc.egui_ctx);
                    Ok(Box::new(setup))
                }),
            )?;
        }
    }
    Ok(())
}
pub fn handle() -> Option<ExitCode> {
    let args: Vec<_> = env::args().skip(1).collect();
    if !matches!(
        args.first().map(String::as_str),
        Some("--install-to" | "--setup" | "--remove")
    ) && !(args.is_empty() && env::current_exe().ok()?.extension()? == "run")
    {
        return None;
    }
    Some(match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Setup: {e}");
            ExitCode::FAILURE
        }
    })
}
