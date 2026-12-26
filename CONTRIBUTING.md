# Developing Smooth Win10

Use the `win10` branch for Windows 10 work. The upstream baseline is [fursonek/smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0). Keep the original copyright notices and the individual licences under `crates`.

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
- Test Russian, English and Polish. The label dictionaries are in `crates/core/src`.
- Check hover and selection with motion disabled. The whole bar should stay still.
- Run `--check-graphics` on an interactive Windows desktop to exercise hidden composition surfaces. Run `--check-replacement` to check the taskbar position without changing its visibility. Exit code 3 means the current desktop layout is unsuitable.
- Keep replacement optional. Confirm that switching with Ctrl+Alt+F9 and exiting with Ctrl+Alt+F10 restores Explorer. Use the same executable with `--restore` if needed.

For public screenshots use the built-in sample data. This command produces a local example without taking a screenshot of your desktop.

```powershell
.\target\release\smooth.exe --render start target\start.png en scale=1.5 local-only hide-name
```

## Portable archives

Close all instances of Smooth. From a clean Git checkout, build the release profile and run the packager against the executable you just built.

```powershell
.\package-win10.ps1 -Executable target\release\smooth.exe
```

The packager creates the portable ZIP, a source ZIP from the current revision and SHA-256 checksums in `out/release`. It checks that the program can run from a path containing a space and Cyrillic letters. It also checks version metadata, profile isolation, single-instance protection and recovery using a synthetic session. The checks run locally. The script does not publish a release.

## Reporting an issue

Include your Windows build, monitor count, display scaling, launch mode, steps and expected behaviour. If the taskbar disappeared, describe what happened after exit. Keep private window titles, account information and the contents of `.data` out of screenshots and reports.
