use std::{fs, os::unix::fs::PermissionsExt, process::Command};

// Keep real subscriptions out of automated tests, even on a logged-in machine.
#[test]
fn only_selected_cli_programs_are_called() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, script) in [
        (
            "agy",
            r#"
test "$*" = "usage --json"
echo '{"status":"SUCCESS","command":{"data":{"groups":[{"name":"Sample","buckets":[{"window":"5h","remaining_fraction":0.125}]}]}}}'
"#,
        ),
        (
            "claude",
            r#"
test "$1" = "--safe-mode"
test "$8" = "/usage"
echo '{"is_error":false,"result":"Current week (all models): 64% used"}'
"#,
        ),
        (
            "codex",
            r#"
test "$*" = "app-server --stdio"
read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r req
case "$req" in *account/rateLimits/read*) ;; *) exit 5;; esac
echo '{"method":"event"}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":10080,"usedPercent":20}}}}'
"#,
        ),
    ] {
        let path = bin.join(name);
        fs::write(
            &path,
            format!("#!/bin/sh\nset -eu\necho {name} >> \"$HOME/calls\"\n{script}"),
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let config = dir.path().join("Library/Application Support");
    let prefs = config.join("llm-status-monitor");
    fs::create_dir_all(&prefs).unwrap();
    for (names, view) in [
        ("agy", None),
        ("codex,claude", None),
        ("codex,claude,agy", Some("remaining")),
        ("agy,codex,claude", Some("unknown")),
        ("codex,claude,agy", Some("used")),
        ("codex,claude,agy", Some("provider")),
    ] {
        let mut settings = serde_json::json!({"providers":names});
        if let Some(view) = view {
            settings["quota_view"] = view.into();
        }
        fs::write(prefs.join("settings.json"), settings.to_string()).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_llm-status-monitor"))
            .env("LC_ALL", "C")
            .env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", &config)
            .env("PATH", &bin)
            .args(["--once", "--providers", names])
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        let calls = fs::read_to_string(dir.path().join("calls")).unwrap();
        let mut got = calls.lines().collect::<Vec<_>>();
        let mut expected = names.split(',').collect::<Vec<_>>();
        got.sort();
        expected.sort();
        assert_eq!(got, expected);
        let text = String::from_utf8(output.stdout).unwrap();
        let titles = names.split(',').map(|name| match name {
            "codex" => "Codex",
            "claude" => "Claude Code",
            "agy" => "Antigravity",
            _ => unreachable!(),
        });
        assert!(
            text.lines()
                .map(|line| line.split(" | ").next().unwrap())
                .eq(titles)
        );
        for (name, left, used) in [
            ("agy", "12.50", "87.50"),
            ("claude", "36", "64"),
            ("codex", "80", "20"),
        ] {
            let present = if view == Some("used") || (view == Some("provider") && name == "claude")
            {
                text.contains(&format!("| {used}% used"))
                    || text.contains(&format!("| {used}% verbraucht"))
            } else {
                text.contains(&format!("| {left}% left"))
                    || text.contains(&format!("| {left}% übrig"))
            };
            assert_eq!(present, names.contains(name), "{text}");
        }
        fs::remove_file(dir.path().join("calls")).unwrap();
    }
}

#[test]
fn missing_quotas_show_login_help_for_each_client_without_printing_raw_output() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, reply) in [
        (
            "codex",
            r#"read -r init
echo '{"id":1,"result":{}}'
read -r ready
read -r req
echo '{"id":2,"result":{"rateLimits":{}}}'"#,
        ),
        (
            "claude",
            r#"echo '{"is_error":false,"result":"Estimated cost: private-data"}'"#,
        ),
        (
            "agy",
            r#"echo '{"status":"SUCCESS","command":{"data":{"groups":[]}}}'"#,
        ),
    ] {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{reply}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    for locale in ["C", "de_DE.UTF-8"] {
        let output = Command::new(env!("CARGO_BIN_EXE_llm-status-monitor"))
            .env("LC_ALL", locale)
            .env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", dir.path())
            .env("PATH", &bin)
            .args(["--once", "--providers", "codex,claude,agy"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let errors = String::from_utf8(output.stderr).unwrap();
        let german = errors.contains("Bitte Anmeldung prüfen.");
        #[cfg(target_os = "linux")]
        assert_eq!(german, locale.starts_with("de"));
        let hint = if german {
            "Bitte Anmeldung prüfen."
        } else {
            "Please check your login."
        };
        assert_eq!(errors.matches(hint).count(), 3, "{errors}");
        for name in ["codex", "claude", "agy"] {
            assert!(errors.contains(&format!(" {name} ")), "{errors}");
        }
        assert_eq!(errors.matches("\n3. ").count(), 3);
        assert!(!errors.contains("private-data"));
    }
}

#[test]
fn rejects_ninth_entry_before_any_client_runs() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    for cli in ["codex", "claude", "agy"] {
        let path = bin.join(cli);
        fs::write(
            &path,
            "#!/bin/sh\necho unexpected >> \"$HOME/calls\"\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let names = ["agy"; 9].join(",");
    let config = dir.path().join("Library/Application Support");
    let mut command = Command::new(env!("CARGO_BIN_EXE_llm-status-monitor"));
    command
        .env("HOME", dir.path())
        .env("PATH", &bin)
        .env("XDG_CONFIG_HOME", &config)
        .arg("--once");
    let prefs = config.join("llm-status-monitor");
    fs::create_dir_all(&prefs).unwrap();
    fs::write(
        prefs.join("settings.json"),
        serde_json::json!({"providers":names}).to_string(),
    )
    .unwrap();
    assert_eq!(command.output().unwrap().status.code(), Some(2));
    assert_eq!(
        command
            .args(["--providers", &names])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert!(!dir.path().join("calls").exists());
}
