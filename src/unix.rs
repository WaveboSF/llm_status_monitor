use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
use std::{
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command},
};

pub fn command(name: &str) -> Command {
    let path = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|p| p.join(".local/bin").join(name));
    let found = path.filter(|p| p.is_file()).unwrap_or_else(|| name.into());
    let mut cmd = Command::new(found);
    cmd.process_group(0);
    cmd
}

pub fn stop(child: &mut Child) {
    let _ = killpg(Pid::from_raw(child.id() as i32), Signal::SIGKILL);
    let _ = child.wait();
}
