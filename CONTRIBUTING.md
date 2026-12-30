# Developing Smooth Win10

Base Windows 10 changes on the [`win10` branch](https://github.com/GRSdzn/smooth-win10/tree/win10). The upstream baseline is [fursonek/smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0). Keep the original copyright notices and the individual licences under `crates`.

## Build and check

Use Windows x64 with the MSVC Rust toolchain, Visual Studio Build Tools for C++ and the Windows SDK. Run from a writable checkout.

```powershell
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace -- --test-threads=1
cargo build --locked --release -p smooth-shell
.\target\release\smooth.exe --try
```

A normal launch keeps the Windows taskbar visible. The executable stores settings in the adjacent `.data` folder. Close Smooth before changing builds. Keep your personal profile outside the build directory if you intend to run `cargo clean`.

## Desktop checks

- Check Start with and without a search query. Try a short screen and long application names. Confirm that the clock, tray control and Start remain reachable.
- Right-click an app with an empty jump list in Start. Confirm that the menu bounds and button positions stay fixed when the shell replies. Repeat with a populated list and verify the app's commands.
- Compare a tray icon next to the clock with one in the hidden grid. For a recognized popup, check the alignment above the icon, display edges and the active area of each row. Dismiss without executing a command. Repeat with a changing unread count.
- Test Russian, English and Polish. The label dictionaries are in `crates/core/src`.
- Check hover and selection with motion disabled. The whole bar should stay still.
- Run `--check-graphics` for the CPU-rendered control checks. This uses WARP. Desktop composition and driver behaviour require separate tests on an isolated Windows session. Run `--check-replacement` to check the taskbar position without changing its visibility. Exit code 3 means the current desktop layout is unsuitable.
- Keep replacement optional. Confirm that switching with Ctrl+Alt+F9 and exiting with Ctrl+Alt+F10 restores Explorer. Use the same executable with `--restore` if needed.

For public screenshots use the built-in sample data. This command produces a local example without taking a screenshot of your desktop.

```powershell
.\target\release\smooth.exe --render start target\start.png en scale=1.5 local-only hide-name
```

### Repeatable interface tests

Run each language matrix in a separate process. The tests use demo data and Windows software rendering. They leave the shell, audio devices and power settings alone.

```powershell
cargo test --locked -p smooth-shell --bin smooth -- --exact render::settings_matrix --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::popover_matrix --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::empty_jump_menu --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::raster_controls --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::strip_parity --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::start_workload --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact uia::tests::catalogue_navigation --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::view_load::menu_cycles --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::view_load::window_strips --ignored --nocapture --test-threads=1
cargo test --locked -p smooth-shell --bin smooth -- --exact render::view_load::preview_cycles --ignored --nocapture --test-threads=1
```

The parity check compares every BGRA byte in scrolled strips against the same viewport drawn in full. Keep it separate from timing work. To measure animation timer wakeups, run `cargo test --locked -p smooth-shell --bin smooth -- --exact frame_wake::tests::frame_deadlines --ignored --nocapture --test-threads=1`. This measures wake latency in an isolated message loop. It does not show the frame rate of a display.

The `window_strips` test scrolls in both directions through 40 and 240 synthetic windows and pinned apps. It compares all BGRA bytes at 100%, 125% and 150% scaling. The first draw creates the input targets for every row. Additional draws reuse them. Timings cover UI preparation and exclude GPU readback.

The workload records query and strip preparation times on 600 synthetic apps. The menu test opens Start, checks all 600 search results and rebuilds the settings index in each of 200 cycles. The preview test alternates between groups of one, two, three and forty synthetic windows. The test verifies targets for activating and closing windows without touching the desktop. It measures both UI preparation and a full offscreen pass with pixel readback.

For a longer test, set `$env:SMOOTH_TEST_PREVIEW_BATCHES = '3'` in the test shell. Each batch adds 1,200 transitions, up to five batches. Compare memory at equivalent points after a batch and after the idle cleanup. The last sample also releases the test renderer. These numbers include test infrastructure and exclude DWM thumbnails. End-to-end input latency also includes event delivery, composition and scanout. See [performance tests](docs/OPTIMIZATION.ru.md) for the measurement protocol.

### Tray button inventory

On a Windows 10 desktop, this read-only check resolves the current Explorer buttons and converts their accessible bounds to client coordinates. It does not open menus or save icon labels.

```powershell
cargo test --locked -p smooth-shell --bin smooth -- --exact win10::native_background_inventory --ignored --nocapture --test-threads=1
```

## Device and notification checks

Leave external brightness off unless the monitor is known to implement [Microsoft’s DDC/CI controls](https://learn.microsoft.com/en-us/windows/win32/api/highlevelmonitorconfigurationapi/nf-highlevelmonitorconfigurationapi-setmonitorbrightness). For laptop panels, verify the [supported brightness levels](https://learn.microsoft.com/en-us/windows/win32/power/ioctl-video-set-display-brightness) before changing a value and check that switching power sources retains the other setting. The unit tests substitute replies and leave the physical display alone.

Use `--check-notifications` to check access without reading the message list, and `--check-notification-reader` for the isolated reader path. Use a uniquely tagged local notification for end-to-end testing and remove only that tag. Windows can [update the contents of a notification](https://learn.microsoft.com/en-us/windows/apps/design/shell/tiles-and-notifications/toast-progress-bar). Test that a matching update keeps the existing banner deadline and that a change of sender discards the old target. [Windows notification history](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener) and [window attention](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-flashwindowex) are independent signals. Keep tests that clear all entries, change radio states or interrupt the shell on a disposable account or test machine.

### Checking a Windows banner

For a running portable copy, Windows PowerShell x64 can count Smooth's UI surfaces without sending anything. The optional switch posts one silent local notification through Windows PowerShell. It removes only the tag it created. Close menus, leave full screen and enable Windows messages and visible banner text in Smooth before testing.

```powershell
.\test-notifications.ps1 -Executable .\out\0.3.0-beta.14\SmoothWin10.exe
.\test-notifications.ps1 -Executable .\out\0.3.0-beta.14\SmoothWin10.exe -SendLocalTest
```

The test checks the Windows history tag and the visible banner control on the matching process. It searches all Smooth surfaces because the first window can be the transparent display layer. `FirstObservedMs` is the time to the first positive UI Automation sample. It includes the sampling delay and is independent of when the physical display presents the frame. A missing match can also mean the panel is busy, the banner text is hidden, the sender is muted or banners are paused. Check those conditions separately. The test does not send anything to a contact.

## Measuring a running build

From Windows PowerShell, select the exact portable build already running on your desktop.

```powershell
.\measure-win10.ps1 -Executable .\out\0.3.0-beta.14\SmoothWin10.exe -Seconds 300 -Interval 5 -Gpu
```

The script reads counters for processes of that executable in the current session. It writes no files and starts no panel. Keep replacement mode and notification access unchanged during a sample. If a reader or watchdog starts or exits, take another sample with the new process set.

Compare runs with the same interval. The median and p95 use nearest rank over complete sample intervals. A shorter last interval contributes to the total and the peak. With fewer than 20 full intervals p95 is the maximum. These figures measure CPU time over each interval. Measure frame latency separately. Record the change in private memory and handles from the first to the last sample. Repeat after idle cleanup to distinguish temporary allocations from sustained growth.

Report both the share of all logical processors and the equivalent share of one core. Private bytes and summed working sets answer different questions. Working sets can count shared pages more than once. With `-Gpu`, the script sums integer 3D engine readings owned by Smooth. A separate set of fields reports the session’s Desktop Window Manager, which includes all visible applications. A blank reading indicates missing counters. If the compositor process changes the script flags it and leaves its aggregate readings blank. These counters cannot resolve very small loads or assign a share of desktop composition to a particular window.

### Checking the gap below a window

Start with a maximized window on the primary display. Repeat with two windows [snapped by Windows](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-iswindowarranged) to opposite sides before sampling. The probe picks the pair once and checks both process owners on every observation. Run this check in the existing mode. Move the pointer to the edge, let the bar appear, move away, then reverse direction during a transition. Repeat with a second app. Run preview and replacement as separate samples on a test desktop.

```powershell
.\measure-win10.ps1 -Executable .\out\0.3.0-beta.14\SmoothWin10.exe -Seconds 30 -WorkArea
```

The check restores the [thread’s DPI context](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddpiawarenesscontext) after each sample. It reads the [primary work area](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-monitorinfo) and [visible window bounds](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute) in physical pixels. It never changes the work area or switches apps. If the foreground window is not maximized on the primary display at the first sample, the probe looks once for a visible maximized window behind it. `BackgroundSamples` counts observations of that fallback. A maximized foreground window always takes priority. The report excludes window titles, identifiers and content.

| Output | How to read it |
| --- | --- |
| `ReservedBottomMinPx` and `ReservedBottomMaxPx` | Distance between the bottom of the work area and the display edge. In preview this can include Explorer’s taskbar |
| `WorkAreaChanges` | Changes to any edge of the work area. Expect zero during reveal and conceal in a fixed mode |
| `MaximizedGapMinPx` and `MaximizedGapMaxPx` | Range of observed distances from maximized windows to the display edge. Different apps can have different borders |
| `SnapPairSamples` | Samples where both original panes are still snapped side by side. With zero samples the four distances below are blank |
| `SnapLeftMinPx`, `SnapLeftMaxPx`, `SnapRightMinPx`, `SnapRightMaxPx` | Range of bottom gaps per side. Expect zero with auto-hide and no other reserved strip, including after moving the divider |
| `WindowBottomChanges` | Bottom edge shifts between consecutive samples of the same window and process on an unchanged screen. Blank means no comparable pairs |
| `ScreenChanges` and `LongestSampleGapMs` | If display bounds changed, repeat on a stable screen. A movement shorter than the sampling gap may go undetected |

Use `-WorkArea` separately from `-Gpu` and `-Interval`. PowerShell compiles a small helper in the portable folder for this mode, restores its temporary paths and waits about 50 ms between samples. Smooth has no additional background timer. No report is written to disk.

## Portable archives

Close all instances of Smooth. From a clean Git checkout, build the release profile and run the packager against the executable you just built.

```powershell
.\package-win10.ps1 -Executable target\release\smooth.exe
```

The packager creates the portable ZIP, a source ZIP from the current revision and SHA-256 checksums in `out/release`. It checks that the program can run from a path containing a space and Cyrillic letters. It also checks version metadata, profile isolation, single-instance protection and recovery using a synthetic session. The checks run locally. The script does not publish a release.

For a public binary, remap paths before compiling all crates. The release workflow sets `CARGO_ENCODED_RUSTFLAGS` with `--remap-path-prefix` for the workspace and the runner's home directory. If you have a separate Cargo home, remap that directory too.

Use `-Versioned` with `package-win10.ps1` to keep each release in a separate folder. Its `-SoftwareOnly` option forwards the same flag to the portable test. For a local archive with a running instance, `test-portable.ps1 -SoftwareOnly -Archive <zip> -Executable <exe>` verifies the four entries, executable hash, version, Unicode path, profile isolation and CPU rendering. The complete package check also tests single-instance and recovery behaviour. Run it on a separate interactive desktop before publication.

## Reporting an issue

Include your Windows build, monitor count, display scaling, launch mode, steps and expected behaviour. If the taskbar disappeared, describe what happened after exit. Keep private window titles, account information and the contents of `.data` out of screenshots and reports.
