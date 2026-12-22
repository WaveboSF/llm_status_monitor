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
    for names in ["agy", "codex,claude", "codex,claude,agy"] {
        let output = Command::new(env!("CARGO_BIN_EXE_llm-status-monitor"))
            .env("LC_ALL", "C")
            .env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", dir.path())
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
        assert_eq!(
            text.contains("12.50% left") || text.contains("12.50% übrig"),
            names.contains("agy")
        );
        assert_eq!(
            text.contains("64% used") || text.contains("64% verbraucht"),
            names.contains("claude")
        );
        assert_eq!(
            text.contains("80% left") || text.contains("80% übrig"),
            names.contains("codex")
        );
        fs::remove_file(dir.path().join("calls")).unwrap();
    }
}
