use crate::quota::{FetchError, Provider};
use std::sync::LazyLock;
static GERMAN: LazyLock<bool> = LazyLock::new(crate::platform::german);

pub fn tr<'a>(de: &'a str, en: &'a str) -> &'a str {
    if *GERMAN { de } else { en }
}

pub fn window(name: &str) -> String {
    match name {
        "Weekly" => tr("Woche", name),
        "Current week" => tr("Diese Woche", name),
        "Five hours" | "Five Hour" | "5-hour limit" => tr("5 Stunden", name),
        "Current session" => tr("Aktuelle Sitzung", name),
        "all models" => tr("Alle Modelle", name),
        _ if *GERMAN => return name.replace(" hours", " Stunden").replace(" days", " Tage"),
        _ => name,
    }
    .into()
}

impl FetchError {
    pub fn check_login(self) -> bool {
        matches!(self, Self::NoQuota | Self::RequestFailed)
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Unavailable => tr("Terminalprogramm nicht gefunden", "CLI unavailable"),
            Self::NoTempDir => tr("Kein temporärer Ordner", "No temporary directory"),
            Self::Incomplete => tr("Unvollständige Antwort", "Incomplete CLI response"),
            Self::Timeout => tr("Zeitüberschreitung", "CLI timed out"),
            Self::DidNotExit => tr("Terminalprogramm reagiert nicht", "CLI did not exit"),
            Self::NoQuota => tr(
                "Keine Kontingente gemeldet. Bitte Anmeldung prüfen.",
                "No quota data. Please check your login.",
            ),
            Self::RequestFailed => tr(
                "Abruf fehlgeschlagen. Bitte Anmeldung prüfen.",
                "Request failed. Please check your login.",
            ),
            Self::Format => tr("Unbekanntes Kontingentformat", "Unrecognized quota format"),
            Self::WorkerStopped => tr("Abruf unterbrochen", "CLI worker stopped"),
        }
    }

    pub fn checklist(self, provider: Provider, retry: &str) -> String {
        let cli = provider.cli();
        let start = || {
            if *GERMAN {
                format!("{cli} im Terminal starten.")
            } else {
                format!("Run {cli} in a terminal.")
            }
        };
        let (first, second) = match self {
            Self::Unavailable => (
                format!("{cli} {}", tr("installiert?", "installed?")),
                tr("Suchpfad (PATH) prüfen.", "Check the desktop PATH."),
            ),
            Self::NoTempDir => (
                tr("Freien Speicher prüfen.", "Check free disk space.").to_owned(),
                tr(
                    "Zugriff auf Temp-Ordner prüfen.",
                    "Check temp folder access.",
                ),
            ),
            Self::Timeout | Self::DidNotExit | Self::WorkerStopped => (
                start(),
                tr("Internetverbindung prüfen.", "Check your connection."),
            ),
            Self::Incomplete | Self::Format => (
                start(),
                tr("Ausgabe und Version prüfen.", "Check output and version."),
            ),
            Self::NoQuota | Self::RequestFailed => (
                start(),
                tr("Bei Bedarf neu anmelden.", "Sign in again if needed."),
            ),
        };
        format!("1. {first}\n2. {second}\n3. {retry}")
    }
}
