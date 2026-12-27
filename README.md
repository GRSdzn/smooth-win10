<p align="center"><img src="docs/images/smooth-win10.png" width="100%" alt="Smooth Win10"></p>

<p align="center"><strong>English</strong> &nbsp;·&nbsp; <a href="README.ru.md">Русский</a> &nbsp;·&nbsp; <a href="README.pl.md">Polski</a></p>

<p align="center"><strong>A floating taskbar that leaves your wallpaper in view.</strong><br>
Windows 10 x64 &nbsp; · &nbsp; Rust &nbsp; · &nbsp; 0.2.0-alpha.1 &nbsp; · &nbsp; <a href="LICENSE">GPL-3.0-only</a></p>

![CPU graph on the left, Start and running apps in the centre, status and clock on the right](docs/images/bar-en.png)

Smooth Win10 brings [fursonek’s Smooth](https://github.com/fursonek/smooth) to Windows 10. Start and your apps share the centre of the screen. The gaps between groups are transparent. With a window maximised, the bar can shrink to the space Windows already reserves.

## Start in the middle, controls on the right

<p align="center"><img width="59%" src="docs/images/start-en.png" alt="Dark Start menu with local search, pinned apps and an app grid"> <img width="40%" src="docs/images/quick-en.png" alt="Light quick settings with volume, brightness and wireless controls"></p>

- **Start.** Pin apps, choose four to six columns and switch off web results. Search stays centred as the menu changes size.
- **Volume.** Click the speaker to open the slider. Scroll to adjust the level, hold Shift for 1% steps, middle-click to mute or unmute, or right-click for the mixer.
- **Auto-hide.** Pick “When in the way” or “Always” under Bar. Pause at the work area edge to reveal the bar. Windows can still reserve its own taskbar space.
- **Motion.** Choose how icons respond to hover and clicks. The bar itself stays put.

<p align="center"><img width="340" src="docs/images/volume-en.png" alt="Volume controls in one click"></p>

<details>
<summary><strong>See the animation settings</strong></summary>

Choose **Settings → Animations → Try effect** to preview a selection on the Start icon. You can change the speed, turn off the bounce or disable motion entirely.

![Animation settings showing the selection effects and preview button](docs/images/motion-en.png)

</details>

_Screenshots use the app’s own renderer with sample data. The background behind the live bar is your desktop._

## Try it alongside Windows

For a source build, use 64-bit Windows, [Rust](https://rustup.rs/) with the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. Run these commands from the repository root.

```powershell
cargo build --release --locked -p smooth-shell
.\target\release\smooth.exe --try
```

If you already have the portable ZIP, extract it to a writable folder and run **SmoothWin10.exe**. Both methods start in preview. Your settings live in `.data` beside the executable. Close Smooth before moving the folder.

The first launch uses Russian. Right-click the bar, open **Настройки → Общие → Язык** and choose **English**. The first option on the General page also offers Polish and automatic language selection.

## Temporary replacement

Keep both bars at the bottom of the main display with Windows auto-hide off. Smooth has its own auto-hide setting. Choose **Settings → General → Windows → Replace**. The shortcuts below work for the rest of that session.

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F9</kbd> | Show the Windows taskbar or switch back to Smooth |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F10</kbd> | Quit Smooth and restore the Windows taskbar |

If the taskbar stays hidden after exit, run `.\SmoothWin10.exe --restore` from the folder you launched it from. For a source build use `.\target\release\smooth.exe --restore` from the repository root.

## What the alpha covers

Tested on Windows 10 Pro 21H2 x64, build 19044, at 2560 × 1600 and 150% scaling. Replacement affects the primary display only. Windows handles the Win key and Alt+Tab. Multi-monitor setups with different scaling, sleep and exclusive full-screen games still need testing.

[Build and test notes](CONTRIBUTING.md) · [Changes](CHANGELOG.md) · [Recovery guide](PORTABLE.md)

## Origin and licence

This independent fork modifies [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0) by **fursonek and contributors**. Windows 10 changes dated 27 December 2026 are distributed under [GPL-3.0-only](LICENSE), without warranty. The `compose`, `motion` and `shapes` crates retain their MIT or Apache-2.0 licences.

Weather data by [Open-Meteo](https://open-meteo.com/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Windows is a Microsoft trademark. Microsoft is not affiliated with this project.
