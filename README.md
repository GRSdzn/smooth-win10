<p align="center"><img src="docs/images/smooth-win10.png" width="100%" alt="Smooth Win10"></p>

<p align="center"><strong>English</strong> &nbsp;·&nbsp; <a href="README.ru.md">Русский</a> &nbsp;·&nbsp; <a href="README.pl.md">Polski</a></p>

<p align="center"><strong>A floating taskbar that leaves your wallpaper in view.</strong><br>
Windows 10 x64 &nbsp; · &nbsp; Rust &nbsp; · &nbsp; 0.3.0-beta.14 &nbsp; · &nbsp; <a href="LICENSE">GPL-3.0-only</a></p>

![CPU graph on the left, Start and running apps in the centre, status and clock on the right](docs/images/bar-en.png)

Smooth Win10 brings [fursonek’s Smooth](https://github.com/fursonek/smooth) to Windows 10. Start and your apps sit in the centre, with sound and the clock on the right. New profiles hide the bar automatically. Pause at the bottom edge to reveal it. If the Windows taskbar is still visible, pause just above it.

**[Download for Windows 10 x64](https://github.com/GRSdzn/smooth-win10/releases/tag/win10-v0.3.0-beta.14)**

To try it alongside Windows, extract **SmoothWin10-0.3.0-beta.14-x64.zip** to a writable folder and run **SmoothWin10.exe**. This unsigned beta replaces the primary taskbar only if you enable replacement. **Ctrl+Alt+F9** brings Windows back.

## New in beta.14

- When you close the last window of an unpinned app, its icon fades in place. The other icons move with the dock, and clicks follow the moving buttons.
- Window previews are smaller and have a single frame. A short line marks the active window.
- On supported windows, minimize and restore animations use the app icon as their endpoint, even when you minimize from the title bar.

<details>
<summary>Earlier changes</summary>

## New in beta.13

- Smooth checks the owner of the Windows taskbar before hiding it. On small screens and at high scaling, the layout adjusts to the available space without changing the saved zoom.
- If a damaged profile has a different recovery copy already, Smooth leaves both files untouched. Back them up before repairing the profile.
- A new profile follows the Windows display language. Russian and Polish are available alongside the English fallback. Your previous selection takes priority.

## New in beta.12

- Smooth places recognized tray menus next to the clicked icon. Each app still provides its commands. Changes to unread counts no longer invalidate an unambiguous click.
- In Start and on the bar, shortcuts without a jump list open at their final menu size.

## New in beta.11

- Right-click an icon next to the clock or in the hidden grid to open the app’s own menu. Its commands depend on the app. **Ctrl + right-click** opens the Smooth icon options. **Shift + right-click** on the arrow shows the original Windows tray.

## New in beta.10

- **Start.** Drag an item from **All apps** to a pinned slot or the group header. Neighbours slide aside. Drag again to reorder, or press **Esc** to cancel. Dropping on a group moves the shortcut there and keeps it in All pinned.
- **Tray.** Drag an icon between the hidden grid and the clock. Drop it on a neighbour to change the order. The arrow accepts drops in both directions.
- **Screenshots.** With Smooth Start handling the Windows key, **Win+Shift+S** calls the Windows screen snipping tool. Select the area in Windows.
- **Glass.** Blur starts with the first frame and reaches the chosen level within 96 ms of animation time. A submenu leaves the other panels at their current blur level.

## New in beta.9

- Right-click a module or status icon for its own commands. App menus group Jump Lists, windows and pinning. Windows keeps **Alt+Tab**.
- Right-click the clock and choose **Edit quick actions**. Pick up to 16 of 26 actions. Drag to reorder, use − to remove and + to add, or select a tile to replace it. A gear opens Windows settings.
- Under **Appearance → Menus and settings** choose **Match bar**, **Custom** or **Solid**. Custom density and blur apply to all menus together. At high blur levels Smooth mixes in more tint to hide fine detail on Windows 10.

## New in beta.8

- Click the network icon for Windows VPN profiles and Wi-Fi. Windows handles sign-in. Right-click and choose **Quick settings**.
- With auto-hide enabled in replacement mode, a pair of windows snapped left and right can use the space down to the bottom of the display.

## New in beta.7

Click an app icon to minimize or restore its window. When Windows requests the taskbar button position, Smooth sends the icon’s current coordinates. Windows draws one transition, even if the dock is still sliding into view. New apps use their usual opening animation. Turn this off in **Settings → Animations → Apps → Open from the dock**.

## New in beta.5

Fast double-clicks in the tray now survive a slow response from Explorer. The grid holds its positions while you press or drag an icon. Taskbar links for different profiles keep their original arguments. While the bar is hidden, the countdown can sleep until the alarm.

</details>

## Startup and recovery

In **Settings → General → Windows**, choose how Smooth starts. Both switches are off in a new profile.

- **Replace the taskbar on launch** applies on double-click and at sign-in. Use `--try` to preview or `--replace` for one session.
- **Start with Windows** registers this copy for your account. Turn it off before moving or deleting the folder. Windows controls launch timing and may disable the entry in Task Manager.

Smooth waits for its first frame and a recovery process before hiding the main Windows taskbar. If Explorer restarts, Smooth checks the new taskbar for up to 15 seconds. If the check fails, use **Replace** after Explorer is ready. Right-click a remaining block to reach Start or tray controls when their usual block is hidden.

### New in beta.3

When you scroll through windows or pinned apps, Smooth redraws only the visible rows. If a new window joins a group while its close menu is open, Smooth cancels the old command. A notification that changes its text keeps its place in the queue.

### More controls from beta.2

| What you want to do | How |
| --- | --- |
| Group your work apps | With the Start search field empty, press **Ctrl+Shift+G**. Right-click an app to add it. **Ctrl+G** opens the group menu, **Ctrl+Tab** cycles groups and **F2** renames the current group. Create up to 12 groups |
| Choose the buttons below notifications | In [**Quick actions**](docs/images/actions-en.png), choose up to 16 of the 26 actions and drag to reorder them |
| Arrange a second display | Open Bar settings on that display and enable **Separate widgets on this display**. The left widgets get their own selection, order and width. Replacement still applies to the primary taskbar only |
| Test a transition | On **Animations**, select a module, change the reveal and hide curves and press **Ctrl+Enter** |
| Check resource use | **About → Measure for 15 seconds** reports the bar process, memory, handles and UI preparation time. **F1** opens the shortcut guide |

In **Notifications** you can keep banners on the primary display. Turn on **Window requests attention** to show the name of a flashing app once. Message text and history still require Windows notifications.

For new Wi-Fi networks, **Remember this network** starts off. Built-in displays use the brightness steps for the current power source. For a compatible external monitor, enable **DDC/CI** on that display in **General**. If the control is unavailable, the button opens Windows display settings.

## Start with your own layout

Press **Ctrl+F** in Settings and type a word such as `blur`, `volume` or `touchpad`. Press Enter to open the matching control. Adjust **General → Scroll speed** from 50% to 200% without affecting the speaker.

**Style profiles** stores three combinations of colours, glass, layout and motion. In the appearance, profiles, animations, bar and app pages, use **Ctrl+Z** and **Ctrl+Y** to undo and redo up to 20 changes. One drag counts as one change. Your pins and Windows settings stay in place.

![Style profiles with separate previews for Air Focus and Dock](docs/images/beta-profiles-en.png)

**Export** creates `.data/SmoothStyle.json` next to the executable. Move that file first if you want to keep a second copy. To import, place it in the same folder of the destination build, select **Import**, compare the two previews and choose **Apply**. Esc cancels the preview. Files over 32 KB and unsupported settings are rejected.

**Three styles to try**

- [Air Focus](crates/core/styles/air-focus/SmoothStyle.json) uses dark glass with CPU on the left. Side modules follow the app group by 70 ms.
- [Pearl Dock](crates/core/styles/pearl-dock/SmoothStyle.json) is a light dock with larger icons. The modules move together and the CPU widget is hidden.
- [Graphite](crates/core/styles/graphite/SmoothStyle.json) keeps a compact layout with no blur, motion or scrolling titles.

Save your current look to a free profile first. Copy one `SmoothStyle.json` to the adjacent `.data` folder, then select **Style profiles → Import**. All three examples hide the player and keep the notification module. Press **Ctrl+Z** to undo or reapply the saved profile.

| In Start | Action |
| --- | --- |
| **Ctrl+L** with an empty query | Jump to the first app under a letter |
| **Ctrl+F** | Focus the search field |
| **Page Up / Page Down** | Move through the catalogue or results |
| **Ctrl+arrow** on a focused pin | Reorder your favourites |

In **Animations**, select a module and adjust entry and exit separately. Duration ranges from 80 to 650 ms, with 0 to 500 ms of extra delay. Use the arrow keys for 10 ms steps or hold Shift for 1 ms. The timeline includes staggered starts. You can also change the distance and dwell time at the screen edge.

## Keep the bottom of windows visible and arrange widgets

1. To keep the bar visible, right-click and choose **Edit layout → Hide by itself → Never**. **Automatic** keeps the bottom of maximised windows visible. Choose **Always** to restore auto-hide.
2. Switch widgets on, then drag the dots next to a number to reorder them. The preview updates as you move. Release to save or press **Esc** to cancel. The arrow buttons also work with the keyboard.
3. Choose **Put first** to give a hidden widget priority, or turn on **Compact widgets**. Click a widget for the full reading. If compact mode would help, the switch shows the predicted count. For example, “→ 5/6” means five of the six widgets will fit.

**Floating** keeps the gap even if the bar covers part of a window. **Compact bar** stays close to the edge. Scroll through settings with two fingers or drag the scrollbar on the right.

![Bar editor with a live preview and controls for spacing and widget order](docs/images/editor-en.png)

## Themes, blur and indicators

Choose a preset in **Settings → Appearance**, then adjust the background, accent, density, colour mix and outline. **My theme → Save theme** stores one personal preset. Use **Apply** to bring it back after trying other presets.

**Blur** is clipped to each group or menu. The gaps stay transparent. On Windows 10, background windows never take focus or clicks. If Windows declines the effect, the tint remains. Turning off Windows transparency makes the surfaces opaque.

The gaps are always transparent. **Appearance → Module tint → Match window** adds a hint of colour only to the glass of individual modules. With replacement active and automatic or compact sizing, Smooth samples five points along a full-width window’s bottom edge. If the colours disagree it keeps the theme tint. No screenshot is saved.

### Air Focus

Choose **Appearance → Air Focus** for monochrome glass with 10 DIP corners. Hold the pointer at the bottom edge over a full-screen window to reveal the bar. The thin line returns once the last module has left. The app keeps its original size. The game setting in General can suspend the panel entirely.

In **Air Focus**, modules slide down, compress vertically and fade over 320 ms. On reveal the centre leads by 70 ms. Moving away starts a 450 ms countdown. Return to the edge to reverse the motion.

Open **Settings → Animations** and choose a module or **All**. Set its visibility, entry and exit, duration and delay. **Glide** slides, **Glass** comes into focus, **Wave** reveals modules in sequence and **Dock** moves them as a group. Use **Preview motion** on the live bar. Turning off interface animations also skips delays.

![Motion settings for individual modules](docs/images/beta-motion-en.png)

- **Bar → Position → Gap above and below**. During replacement in Automatic mode, Smooth temporarily asks Windows for room for equal margins above and below the groups. At 150% scaling the groups are 63 pixels high with 12 pixels above and below by default. Choose **Windows** to keep the original taskbar height.
- Scroll Start with a touchpad or drag the scrollbar. Click the input indicator to cycle through layouts using Win+Space.
- The bell in Start and Quick settings opens notifications. Click the clock for notifications, brightness, volume and shortcuts. The calendar button opens the agenda, timer and media controls.
- **Power** lets you switch Battery Saver on or off while unplugged. Smooth checks the result with Windows. This temporary switch uses an undocumented interface on Windows 10 x64 builds 19041–19045. The battery settings button remains available if Windows declines the request.
- Control messages and banners in **Settings → Notifications**. With Windows permission, Smooth mirrors up to 48 notifications in memory. To dismiss one notification from Windows Action Center, click × on its card, drag it sideways or swipe horizontally with two fingers on a touchpad that supports horizontal scrolling. The trash can in the header clears **all Windows notifications**, including those outside the 48 shown here. Closing a temporary banner only hides that banner. If access is unavailable, the bell opens the Windows Action Center (Win+A). A separate copy of the same executable reads standard Windows toast notifications through private pipes. It exits when the panel closes or the feature is disabled.
- If a notification is also missing from Win+A, check the sender’s settings. In apps with their own popups, such as Telegram Desktop, choose Windows notifications to include them in Smooth.
- **Bar → Status indicators → Battery percentage** puts the number inside the icon, beside it or out of sight.
- **Animations** controls magnification and hover lift separately.

![Theme selection and glass controls in dark mode](docs/images/glass-en.png)

## Window previews and Jump Lists

Hover over a running app and move along the bar to switch previews. When windows no longer fit in two rows, use the scrollable list. Windows supplies the thumbnails in memory. Smooth never saves these previews to disk.

<p align="center"><img width="74%" src="docs/images/window-previews.png" alt="Two live test windows in a previous preview build"></p>
<p align="center"><em>Live thumbnails in an earlier build. In beta.2 each window image has a small inset inside its card.</em></p>

Right-click an app on the bar or in Start to see its [Windows Jump List](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions). Apps publish their own destinations and commands. Reopen a folder in File Explorer, a project in VS Code or a page in Vivaldi. A browser's list can differ from its open tabs. If no compatible entries are available, the usual app actions remain.

Smooth requests the list when you open the menu. It keeps no history of its own. Scroll or use the arrow keys to reach more items. Turn the feature off under **Settings → Apps → Jump Lists**.

## Start in the middle, controls on the right

<p align="center"><img width="59%" src="docs/images/start-en.png" alt="Dark Start menu with local search, pinned apps and an app grid"> <img width="40%" src="docs/images/quick-en.png" alt="Light quick settings with volume, brightness and wireless controls"></p>

- **Start.** Pin apps, choose four to six columns and switch off web results. Search stays centred as the menu changes size.
- In replacement mode press **Win** to open or close Smooth Start. To return to Windows Start, turn off **Settings → Start and search → Open Smooth Start with Win**. Windows keeps Win+E, Win+Space and Alt+Tab. **All apps** includes registered shortcuts to websites and manuals. The row setting controls how many rows are visible at once.
- **Volume.** Click the speaker to open the slider. Scroll to adjust the level, hold Shift for 1% steps, middle-click to mute or unmute, or right-click and choose **Volume mixer**.
- Drag pinned apps in Start to reorder them independently of the dock. **Esc** cancels a drag.
- Right-click a widget to hide it. Restore the widget in **Settings → Bar**.
- Click the track on the left for playback controls. Players can offer seeking, previous and next tracks, or multiple sources. Right-click the track and select **Hide player on the bar** to keep timers and banners visible. Turn it back on under **Settings → Bar → Media player**.
- Drag a hidden icon onto the clock area to pin it. Dragging a pinned icon opens the grid automatically. Drop it on the grid or arrow to hide it. Middle-click also toggles a pin. Smooth saves the order in its profile. For Explorer’s list by default, turn off **Settings → Bar → Custom tray**.
- Click a tray icon to open its app or device list. Right-click for the app’s menu. Use **Ctrl + click** for a one-off double-click or **Ctrl + right-click → Always double-click** to remember it for one icon. **Shift + right-click the arrow** opens the Windows overflow.

- **Auto-hide.** Pick “When in the way” or “Always” under Bar. Pause at the work area edge to reveal the bar. In replacement mode, auto-hide gives maximized windows the primary taskbar space until Smooth restores Explorer’s bar. Hovering leaves the work area unchanged.
- **Motion.** Choose how icons respond to hover and clicks. The bar itself stays put.

<p align="center"><img width="340" src="docs/images/volume-en.png" alt="Volume controls in one click"></p>


_Screenshots use the app’s own renderer with sample data._

## Try it alongside Windows

For a source build, use 64-bit Windows, [Rust](https://rustup.rs/) with the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. Run these commands from the repository root.

```powershell
cargo build --release --locked -p smooth-shell
.\target\release\smooth.exe --try
```

If you already have the portable ZIP, extract it to a writable folder and run **SmoothWin10.exe**. A new profile starts in preview. Your settings live in `.data` beside the executable. Close Smooth before moving the folder.

A new profile follows the Windows display language. Russian and Polish are available alongside the English fallback. Your previous selection takes priority. Choose **Settings → General → Language** to change it.

## Replacing the main taskbar

Keep both bars at the bottom of the main display with Windows auto-hide off. Smooth has its own auto-hide setting. Choose **Settings → General → Windows → Replace**. The shortcuts below work for the rest of that session.

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F9</kbd> | Show the Windows taskbar or switch back to Smooth |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F10</kbd> | Quit Smooth and restore the Windows taskbar |

If the taskbar stays hidden after exit, run `.\SmoothWin10.exe --restore` from the folder you launched it from. For a source build use `.\target\release\smooth.exe --restore` from the repository root.

## Tested configurations and limits

Tested on Windows 10 Pro 21H2 x64, build 19044, at 2560 × 1600 and 150% scaling. Replacement affects the primary display only. Windows still handles Win+E, Win+Space and Alt+Tab. Multi-monitor setups with different scaling, sleep and exclusive full-screen games still need testing.

[Build and test notes](CONTRIBUTING.md) · [Changes](CHANGELOG.md) · [Recovery guide](PORTABLE.md)

## Origin and licence

This independent fork modifies [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0) by **fursonek and contributors**. Windows 10 changes dated 27–29 December 2026 are distributed under [GPL-3.0-only](LICENSE), without warranty. The `compose`, `motion` and `shapes` crates retain their MIT or Apache-2.0 licences.

Weather data by [Open-Meteo](https://open-meteo.com/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Windows is a Microsoft trademark. Microsoft is not affiliated with this project.
