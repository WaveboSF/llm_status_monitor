#![cfg(target_os = "linux")]
use std::{fs, process::Command};

#[test]
fn setup_handles_spaces_repairs_moves_and_only_removes_owned_files() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path();
    let desktop = path.join("Desktop");
    fs::create_dir(&desktop).unwrap();
    let folder = path.join("Apps/First choice");
    let other = path.join("Moved");
    let login = path.join(".config/autostart/llm-status-monitor.desktop");
    let menu = path.join(".local/share/applications/llm-status-monitor.desktop");
    let icon = desktop.join("LLM Status Monitor.desktop");
    let file = path.join(".config/llm-status-monitor/settings.json");
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_llm-status-monitor"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", path)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    fs::create_dir_all(folder.clone()).unwrap();
    let app = folder.join("llm-status-monitor");
    fs::write(&app, "foreign").unwrap();
    let install = ["--install-to", folder.to_str().unwrap()];
    assert!(!invoke(&install));
    assert_eq!(fs::read_to_string(&app).unwrap(), "foreign");
    fs::remove_file(&app).unwrap();
    assert!(invoke(&install));
    assert!(login.is_file() && icon.is_file() && menu.is_file());
    assert!(
        fs::read_to_string(&login)
            .unwrap()
            .contains("monitor\" --tray")
    );
    fs::write(&file, "settings").unwrap();
    fs::write(folder.join("keep"), "foreign").unwrap();
    fs::remove_file(&app).unwrap();
    assert!(invoke(&install));
    assert!(app.is_file());
    assert!(invoke(&[
        "--install-to",
        other.to_str().unwrap(),
        "--no-desktop",
        "--no-autostart"
    ]));
    assert!(!app.exists() && !login.exists() && !icon.exists());
    assert!(folder.join("keep").exists());
    assert!(invoke(&["--remove"]));
    assert!(!other.exists() && !menu.exists());
    assert_eq!(fs::read_to_string(file).unwrap(), "settings");
}
