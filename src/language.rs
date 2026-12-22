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

pub fn error(msg: &str) -> &str {
    tr(
        match msg {
            "CLI unavailable" => "Terminalprogramm nicht gefunden",
            "No temporary directory" => "Kein temporärer Ordner",
            "Incomplete CLI response" => "Unvollständige Antwort",
            "Codex request failed" => "Codex-Abfrage fehlgeschlagen",
            "CLI timed out" => "Zeitüberschreitung",
            "CLI failed · check login" => "Abruf fehlgeschlagen · Anmeldung prüfen",
            "CLI did not exit" => "Terminalprogramm reagiert nicht",
            "No quota data returned" => "Keine Kontingente gemeldet",
            "Unrecognized quota format" => "Unbekanntes Kontingentformat",
            "Usage request failed" => "Abfrage fehlgeschlagen",
            "CLI worker stopped" => "Abruf unterbrochen",
            _ => msg,
        },
        msg,
    )
}
