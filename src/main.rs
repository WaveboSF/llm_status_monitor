mod language;
mod platform;
mod setup;
mod unix;
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR")
);

mod cli;
mod display;
mod fonts;
mod monitor;
mod quota;
mod ui;

use monitor::{Settings, selection};
use quota::Provider;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(result) = setup::handle() {
        return result;
    }
    let mut hidden = false;
    let mut args = std::env::args().skip(1);
    let saved = Settings::load();
    let mut choose = saved.as_ref().is_none_or(|s| s.sources.is_empty());
    let mut settings = saved.unwrap_or_default();
    let mut once = false;
    let mut persist = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tray" => hidden = true,
            "--font-info" => {
                return if fonts::info() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
            "-V" | "--version" => {
                println!("LLM Status Monitor {VERSION}");
                return ExitCode::SUCCESS;
            }
            "--once" => once = true,
            "--providers" => {
                let Some(sources) = args.next().and_then(|s| selection(&s)) else {
                    eprintln!(
                        "Specify codex,claude,agy or a subset (at most {} entries)",
                        monitor::MAX_PROVIDERS
                    );
                    return ExitCode::from(2);
                };
                settings.sources = sources;
                choose = false;
                persist = false;
            }
            "--terminal" => {
                settings.terminal = true;
                persist = false;
            }
            "--no-notify" => {
                settings.notify = false;
                persist = false;
            }
            "--choose" => choose = true,
            "-h" | "--help" => {
                println!(
                    "llm-status-monitor [--providers codex,claude,agy] [--terminal] [--no-notify] [--choose] [--tray] [--once] [--font-info]"
                );
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("Unknown option: {arg}");
                return ExitCode::from(2);
            }
        }
    }
    if once {
        if settings.sources.is_empty() {
            eprintln!("Invalid saved provider list. Open the picker or specify --providers.");
            return ExitCode::from(2);
        }
        let workers = settings
            .sources
            .into_iter()
            .map(|p| (p, std::thread::spawn(move || cli::fetch(p))))
            .collect::<Vec<_>>();
        let mut status = ExitCode::SUCCESS;
        for (p, worker) in workers {
            match worker
                .join()
                .unwrap_or(Err(quota::FetchError::WorkerStopped))
            {
                Ok(rows) => {
                    for row in rows {
                        let reset = ui::reset_label(&row, chrono::Local::now().timestamp());
                        let mut parts = vec![
                            p.title().to_string(),
                            row.label(),
                            p.quota_view(settings.quota_view)
                                .percent(&row, p == Provider::Agy),
                        ];
                        if !reset.is_empty() {
                            parts.push(reset);
                        }
                        println!("{}", parts.join(" | "));
                    }
                }
                Err(e) => {
                    let retry = language::tr("Befehl erneut ausführen.", "Run the command again.");
                    eprintln!("{}: {}\n{}", p.title(), e.message(), e.checklist(p, retry));
                    status = ExitCode::FAILURE;
                }
            }
        }
        status
    } else if let Err(e) = ui::run(settings, choose, persist, hidden) {
        eprintln!("Cannot start the monitor: {e}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
