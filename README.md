# <img src="assets/icon.png" width="48" height="48" alt=""> LLM Status Monitor

See at a glance which quota is running low, how much is left and when it
resets. LLM Status Monitor brings Codex, Claude Code and Antigravity into
one desktop window so you can plan your next task without typing `/usage`
in each terminal.

**Displaying the readings uses no model tokens.** The charts, countdowns
and view changes run locally. Every 15 minutes by default, the monitor asks
only your selected terminal clients for their latest quota readings. Set
the interval to 5–99 minutes or double-click a reading to refresh now.
The time beside each client shows when it last reported.

**[Version 0.40](https://github.com/WaveboSF/llm_status_monitor/releases/tag/v0.40)** · [Installation](INSTALL.md) · [Changes](CHANGELOG.md)

## Columns

Open **Crew**, drag a selected row up or down and click **Apply**.
The first provider appears on the left in columns and compact mode, and
at the top of **Terminal → All**. The monitor remembers your order after
a restart. On first launch, click **Start monitor** to save your choices.

Under **Crew → Show for all**, choose **Remaining** (the default) to count down
or **Used** to count up. The choice applies to every client, including
Claude Code. It changes the numbers, bars and warnings in all views and
the percentages printed by `--once`. The monitor remembers your choice.
Switching reuses the current readings without calling any client.

Click the active button again to clear both buttons. In **Client default**
mode, Codex and Antigravity show what remains and Claude Code shows what
you have used. The warning colors always reflect how close you are to the limit.

![Columns with three providers and a low session quota](docs/columns.png)

## Terminal

Click a column heading to focus on that provider. Select **All** to see every
client in a scrolling terminal view. Each bar follows your quota setting.

![Terminal view with separate weekly and five-hour limits for two Antigravity groups](docs/terminal.png)

## Two-line view

Click **Compact** next to **Terminal**, press **M** or minimize the window.
Hover over a value to see the quota window and the selected measure. The arrow
restores the full window. Each view remembers its position where the desktop supports it.

![Compact view showing only the reported windows and remaining percentages](docs/compact.png)

All screenshots use simulated CLI replies. The monitor leaves out unreported
windows. A dash in the two-line view means no current reading. An exhausted
allowance reads **0% remaining** or **100% used**.

## Appearance

Open **Appearance**. Choose an accent for each client and a
background tint. The first circle in each row restores its default.
Warning colors still take priority when a quota runs low.

- Set transparency from **0 to 90%**. Settings stay opaque for readability.
- Enable **Always on top** to keep readings in view. Window stacking and
  transparency depend on your desktop and compositor.
- In the two-line view, drag the **↔ percentage** left or right to zoom
  from **50 to 160%**. Click it for 100% or use **+** and **−**. Narrow
  strips automatically shorten labels and fit the text to each cell.
  Hover over a cell for its full label. The full window keeps its own zoom.

![Appearance settings with per-client colors and compact size](docs/appearance.png)

## Downloads

| Platform | Setup | Portable |
| --- | --- | --- |
| Linux x86-64 | [Graphical installer](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-Setup-amd64.run) | [TAR.GZ](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-linux-x86_64.tar.gz) |
| macOS 12+ · Apple silicon and Intel | [Universal setup](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-macOS-universal-Setup.zip) | [App ZIP](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-macOS-universal.zip) |
| Windows 10 and 11 x64 | [Setup EXE](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-Setup-x64.exe) | [ZIP](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-Windows-x64.zip) |

[SHA-256 checksums](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/SHA256SUMS)
· [Linux Rust source archive](https://github.com/WaveboSF/llm_status_monitor/releases/download/v0.40/LLM-Status-Monitor-0.40-linux-source.tar.gz)

## Using the monitor

- On first launch, select clients under **Crew**. The system language
  selects German or English, with English as the fallback. The app follows
  the system light or dark appearance where available. It uses the system
  UI font and a local fixed-width font for readings and terminal text.
  Run `--font-info` to check the resolved families. Built-in fallbacks cover
  missing fonts and symbols.
- Set an interval of **5–99 minutes**. The default is **15 minutes**.
  Double-click a reading, press **F5** or use **Refresh** for an immediate
  check. Each completed check starts the next interval for that client.
  The footer shows the countdown beside your local date and time.
- **T** switches between columns and terminal. Resize the window, use the plus
  and minus keys or drag the scale control. Click the scale to reset it.
- Optional desktop notifications warn at **20%, 5% and 0% remaining**
  or equivalently **80%, 95% and 100% used**.
  Warnings repeat on escalation or after recovery. Rapid use can exhaust a
  quota between checks. Old readings are marked stale when a check fails.
- With a system tray, closing the window keeps the monitor running. Use the
  tray or menu bar to open it, refresh, change providers or quit completely.
  On Linux, if the tray stops responding, the window stays usable and
  the monitor retries the tray connection in the background. If you start
  it at login and the tray remains unavailable, the window opens after
  about 30 seconds.
  Login startup runs in the background after the initial selection.
- **About** shows the version, copyright and license.

## How it works

Refreshes use the clients’ quota commands. They can contact the provider
over the network. The monitor never asks a model to generate an answer.
In a check with Claude Code 2.1.353, `/usage` reported zero model turns
and zero input and output tokens. Other client versions may behave differently.

The app starts separate, noninteractive CLI processes in temporary directories.
It never types into your running sessions. Quota readings stay in memory.
The clients handle their own credentials, network traffic and logs. A missing
client, expired login or changed response format can prevent a reading.
Choose any of the three supported clients. Each can report multiple quota
windows. The monitor rejects lists longer than eight entries before launching
any client.

| Client | Request |
| --- | --- |
| [Codex](https://developers.openai.com/codex/app-server/) | `codex app-server --stdio` and `account/rateLimits/read` |
| [Claude Code](https://code.claude.com/docs/en/commands) | `claude --safe-mode --no-session-persistence --tools "" --output-format json -p /usage` |
| [Antigravity](https://antigravity.google/docs/cli/commands/usage/) | `agy usage --json` |

Claude's parser expects English usage lines. Client-supplied names and
descriptions keep their original language. The monitor does not infer a
five-hour limit from a weekly one.

## If a reading is missing

The affected client shows a short checklist in Columns and Terminal.
In Compact, hover over the dash for a hint and press **M** for the checklist.
If a client returns no quotas or the request fails, the monitor suggests
checking your login. With desktop notifications enabled, it sends one
reminder while that problem persists.

1. Start the affected command (`codex`, `claude` or `agy`) in a terminal.
2. Check the account and sign in again if needed. If the command is missing,
   check its installation and the desktop PATH. For timeouts, check your connection.
3. Return to the monitor and press **F5**. The next successful reading clears the message.

## Build from source on Linux

This repository contains the Linux monitor and its graphical installer.
Windows and macOS are distributed as binaries only. Use a recent stable Rust
toolchain, a C compiler and an OpenGL desktop. Linux supports X11, XWayland
and native Wayland. A StatusNotifierItem host enables tray mode.

```sh
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
./tools/build-linux.sh
./start.sh
```

The build script writes the installer and portable archive to `release/`.
For the published Linux compatibility target, use `./tools/build-linux.sh --portable`
with cargo-zigbuild and Zig. The tests use isolated fixtures. Running
`./start.sh --once --providers codex,claude,agy` queries real clients.
Use `--choose` to open the picker and `--tray` to start in the background.

## Contributors

[**S.F. WaveboSF**](https://github.com/WaveboSF) designs and maintains LLM
Status Monitor, tests the workflow on real desktops and decides what ships.
[**OpenAI Codex**](https://github.com/codex) helps with Rust development,
debugging, tests and documentation.

Our toucan has been keeping an eye on the clock.

> “I used to type `/usage` every five minutes. Now I check the fifteen-minute
> countdown every thirty seconds. Think of all the typing I’ve saved.” ⏱️

## License

Copyright © 2026 S.F. WaveboSF. LLM Status Monitor is released under the
[MIT License](LICENSE). Dependencies and fonts retain their own licenses.
See the [Linux third-party notices](assets/NOTICE.txt) or the notices included
with your download.

![About with the toucan photo, version, copyright and MIT license](docs/about.png)
