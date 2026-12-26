# Smooth Win10 changes

## 0.1.0-alpha

26 December 2026 · Windows 10 x64

This fork adapts [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0) by fursonek and contributors. The Windows 10 version has its own numbering and is distributed under [GPL-3.0-only](LICENSE).

- Launch alongside Explorer by default. Temporary replacement is limited to the primary bottom taskbar. A separate process can restore it if Smooth exits unexpectedly.
- Centre the Start menu and app group, keep status controls on the right and show the desktop between groups. Fit the bar to the space reserved by Windows when an open window reaches it.
- Resolve pinned shortcuts and application icons, including File Explorer. Preview hover and selection effects without moving the entire bar.
- Configure the Start grid, web search, input language, media controls, motion and refresh intervals. The interface supports English, Polish and Russian.
- Store the profile next to the executable, check for write access and prevent two copies from replacing the taskbar in the same Windows session.
- Keep startup registration and automatic updates disabled. Windows continues to handle the system tray and keyboard shortcuts.

Tested on Windows 10 Pro 21H2 x64 at 150% scaling. Sleep, mixed-DPI displays, exclusive full-screen games and long sessions still need further testing.

[Original project history](https://github.com/fursonek/smooth/blob/v0.5.0/CHANGELOG.md)
