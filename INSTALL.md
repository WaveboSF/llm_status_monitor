# Installing LLM Status Monitor 0.40

You need at least one signed-in terminal client. Install and sign in to
`codex`, `claude` or `agy` before selecting it. The installer does not
download clients, request a password or collect API keys. Use the same
desktop account that runs the clients. Quit the monitor from the tray before
updating or removing it.

## Verify the download

Download the matching `.sha256` file from the same release. Compare the hash
before opening the installer. In the download directory, run the command for
your system.

- Linux — `sha256sum -c LLM-Status-Monitor-0.40-Setup-amd64.run.sha256`
- macOS — `shasum -a 256 -c LLM-Status-Monitor-0.40-macOS-universal-Setup.zip.sha256`
- Windows PowerShell — `Get-FileHash .\LLM-Status-Monitor-0.40-Setup-x64.exe -Algorithm SHA256` and compare the result with the checksum file.

A checksum detects differences from the supplied file. The Windows build
has no publisher signature. The macOS bundles have ad hoc signatures and
are not notarized. The operating system may ask for confirmation or block
launch. Keep system protections enabled.

## Linux

Use an x86-64 desktop with OpenGL and glibc 2.31 or newer. In the file
manager, permit execution in the file properties, then open the **.run**
file. Alternatively run these commands from the download directory.

```sh
chmod +x LLM-Status-Monitor-0.40-Setup-amd64.run
./LLM-Status-Monitor-0.40-Setup-amd64.run
```

Choose the folder, login startup, desktop shortcut and whether to open
the app. The default folder is `~/.local/opt/llm-status-monitor`. A menu
entry is added for your account. KDialog or Zenity provides the optional
folder chooser. You can also type a path.

Run the installer again to repair, update, move or remove the app. The app
menu entry also offers **Install or remove**. For scripted use, the program
accepts `--install-to /absolute/folder`, optionally with `--no-desktop` and
`--no-autostart`, or `--remove`. Settings stay in
`$XDG_CONFIG_HOME/llm-status-monitor` or `~/.config/llm-status-monitor`.

If the desktop lacks a StatusNotifierItem host, the monitor opens visibly
and closing the window exits. X11 or XWayland supports position restoration.
On native Wayland, window placement is controlled by the compositor.

## Windows 10 and 11

Run the x64 setup, choose the shortcuts and sign-in option, then check the
destination folder. By default the application goes into **Programs** under
your local app data. It installs for your account. Reopen setup to change
the options. Remove it through **Settings → Apps**. Preferences remain in
`%APPDATA%\llm-status-monitor`.

The portable ZIP contains the executable and third-party notices. Extract it
before launching. The portable app does not create an automatic sign-in entry.

## macOS

On an Intel or Apple silicon Mac with macOS 12 or later, extract the universal
setup ZIP. Open **LLM Status Monitor Setup**. Choose a writable folder such
as **Applications** in your home directory. Optionally select the desktop
shortcut and menu bar startup. Repeat setup for the same folder to update
or remove the application. Removal moves the app to the Trash. Preferences
remain in `~/Library/Application Support/llm-status-monitor`.

The app-only ZIP works without the installer. Sign-in startup uses a per-user
LaunchAgent when selected in setup.

## First use

Select one or more providers. Only those clients will run. Choose **Remaining**
or **Used** under **Crew → Show for all** to set the direction for all clients.
The default is **Remaining**. Click the selected button again to use each
client’s own convention. To change the
15-minute default, open **Crew**, click the number, enter a value from
5 to 99 and choose **Apply**. Use **Refresh** to retry after login or a network
error. If the desktop cannot find an installed command, check its PATH.
On Linux and macOS the monitor also looks in `~/.local/bin`.
