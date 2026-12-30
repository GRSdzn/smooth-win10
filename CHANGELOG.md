# Smooth Win10 changes

## 0.3.0-beta.14

30 December 2026 · Windows 10 x64

- Keep dock icons, active highlights and running indicators aligned as apps close. Fade the departing icon in place and avoid restarting movement on an unrelated repaint.
- Match clicks to the moving app icons during a resize. The space left by a closing app stays inactive until its neighbours reach it.
- Use smaller, single-surface window previews with a lighter hover treatment and a compact close control.
- Anchor minimize and restore transitions to the app icon, including title-bar minimize on supported Windows 10 windows.

## 0.3.0-beta.13

29 December 2026 · Windows 10 x64

- Preserve a saved widget order that matches the legacy preset. Limit migration to profiles without explicit floating or magnification settings.
- Verify that the primary taskbar belongs to the active Windows shell before replacement.
- Ignore invalid display bounds during monitor changes. Fit menus on small screens at high DPI without changing the user's zoom.
- Keep an existing recovery copy when a second, different profile is damaged. Read both UTF-16 byte orders and preserve malformed data before recovery.
- Follow the Windows UI language in new profiles. Preserve explicit English, Polish and Russian selections.
- Check empty jump lists in CI, exercise portrait layouts and test the portable archive in a Unicode path.

## 0.3.0-beta.12

29 December 2026 · Windows 10 x64

- Anchor recognized Qt and Win32 tray menus to the clicked Smooth icon, including on scaled displays. Keep the app's original commands, focus and size.
- Recheck a changed unread count against a unique tray button before sending a click. Refresh unavailable icons without directing users to another taskbar.
- Keep Start and taskbar shortcut menus at their normal size when Windows returns no jump list. Skip the redundant redraw on an empty reply.

## 0.3.0-beta.11

29 December 2026 · Windows 10 x64

- Right-clicks on visible and hidden tray icons now reach the verified button in Explorer with the correct pointer position. Each app supplies its own menu.
- Let the native popup appear above the bar. Ctrl + right-click still opens the Smooth controls for that icon.

## 0.3.0-beta.10

29 December 2026 · Windows 10 x64

- Drag catalogue apps into Start pins and groups. Drag pins to rearrange them, including across rows. The compositor moves neighbouring tiles, and Esc cancels the drop.
- Move tray icons directly between the clock and the compact grid. The arrow also accepts drops. Removed the separate editing mode and its toolbar.
- Route Win+Shift+S to the Windows snipping overlay while Smooth handles Start. Key repeat sends just one request. The quick action uses the same launcher.
- Begin desktop blur with the panel, keep existing modules stable and stop scheduling updates when the transition finishes.

## 0.3.0-beta.9

29 December 2026 · Windows 10 x64 · local beta

- Compact hidden icons with names and pin controls in edit mode. Right-click commands now depend on the app, module or status indicator.
- Removed the local window switcher from menus, F6 and quick actions. Older layouts retain their other buttons.
- The quick action editor offers 26 actions and 16 slots. Add, remove, replace or drag tiles. Actions that lead to Windows settings have a gear.
- Menus can match the shared bar material, use independent density and blur or stay solid. Stronger blur reduces visible detail at the upper end of the slider. The desktop between surfaces stays clear.
- Settings show volume steps alongside mouse controls and hide options for disabled indicators and previews.

## 0.3.0-beta.8

29 December 2026 · Windows 10 x64 · local beta

- **Hidden icons** – The grid shows icons missing from the bar. The pencil opens all icons for editing. Explorer’s network, speaker and charging status labels no longer appear as apps.
- **Networks** – Left-click the network icon for Windows VPN profiles and Wi-Fi, or right-click for quick settings. Smooth checks the profile and connection again before acting. Windows handles sign-in.
- **Split screen** – When replacing the taskbar with auto-hide enabled, Smooth checks two side-by-side windows snapped by Windows and fits the lower edge to the released work area. The divider stays in place. The bar animation does not resize the workspace.

## 0.3.0-beta.7

29 December 2026 · Windows 10 x64 · local beta

- **One window transition** – When Windows 10 asks for the taskbar button position during a dock click, Smooth supplies the icon's current screen coordinates. Windows handles both minimizing and restoring. This removes the second moving image, the extra icon lift and the animation timer from beta.6.
- **First launch** – Applications open normally, with the existing icon feedback and no synthetic window. If Windows does not ask for coordinates, its default transition stays in effect.

## 0.3.0-beta.6

29 December 2026 · Windows 10 x64 · local beta

- **Open from the dock** – Restore a minimized window with a short live preview that grows from its current icon to its saved bounds. The animation tracks the dock during reveal. On first launch, Smooth uses a small card with the app icon.
- **Motion and privacy** – Turn off the effect in Settings → Animations → Apps. Live previews follow your existing preview preferences. Smooth releases the thumbnail at the end of each transition and leaves the Windows animation settings unchanged.

## 0.3.0-beta.5

29 December 2026 · Windows 10 x64 · local beta

- **Notification area** – Keep a single worker for Explorer clicks and recognize a fast second press before the first lookup finishes. Hold incoming changes during a press, drag or icon menu. Resolve an updated icon list against the installed apps in one pass.
- **Pinned shortcuts** – Preserve the original shell link for a shortcut with arguments and no application ID. Two browser profiles can share an executable without losing their launch options.
- **Background work** – Defer hidden clock, calendar and notification refreshes until needed. A hidden countdown can wake directly at its deadline.

## 0.3.0-beta.4

29 December 2026 · Windows 10 x64 · local beta

- **Sign-in.** Choose the launch mode and Windows startup independently. Both are opt-in. The per-user Run entry points directly at the quoted portable executable with `--startup`. A duplicate sign-in launch exits quietly.
- **Recovery.** The watchdog starts alongside graphics initialization. A live handshake, global recovery shortcuts and a rendered primary bar are required before hiding Explorer. After Explorer restarts, Smooth checks the new taskbar independently. Failed work-area changes and recovery attempts have bounded retries.
- **Tray and Start.** The context menu keeps common actions available when their blocks are hidden. Tray reads use a dedicated worker and refresh while the grid is open. A game on a second monitor leaves mouse access to the primary replacement.
- **Settings.** Search for startup, sign-in or taskbar replacement in English, Russian or Polish.

## 0.3.0-beta.3

28 December 2026 · Windows 10 x64 · local beta

- **Closing windows.** Smooth checks the group again before closing it. If a window opened, disappeared or changed owners since the command was drawn, reopen the menu to confirm the new group. A change in the order of the same windows is fine.
- **Scrolling.** The window list and pinned app grid reuse their input targets while scrolling. Additional passes draw only the visible rows. An offscreen test compares the result to a full redraw in both directions.
- **Notifications.** A text update to the same Windows notification keeps its place in the banner queue. Visible banners update in place with their original timeout. A new alert goes through the usual notification filters.

## 0.3.0-beta.2

28 December 2026 · Windows 10 x64 · local beta

### Start, windows and tray

- Create up to 12 named groups of pinned apps. Use Ctrl+G for the group menu, Ctrl+Tab to switch groups and F2 to rename one. Ctrl+Arrow reorders the current group. The optional Ctrl+1 through Ctrl+9 shortcuts work in Start with an empty search.
- Open the window switcher from the bar or with F6 in Start, Home, Settings, the player or the main controls. Filter by title, page through up to 12 previews at a time and switch with the keyboard. Windows keeps Alt+Tab.
- Choose live thumbnails, icons or a compact list. Live cards use the public DWM thumbnail interface and release registrations as windows leave the page. A changed window owner invalidates the old action.
- Use the Smooth tray in preview as well as during taskbar replacement. The dots on an icon open Smooth actions, including a one-off or remembered double-click. Drag to pin, unpin or reorder icons in Smooth. Right-click still opens the app menu. Shift+right-click the arrow for the Windows tray.
- Customize up to eight Home shortcuts from 16 actions. Change the middle button action and volume wheel step. F1 in Settings opens the keyboard and mouse controls.

### Motion, layout and accessibility

- Choose a separate timing curve for each direction of each module and test changes with Ctrl+Enter on the motion page. The visible bounds, hit targets, accessibility geometry and preview follow the same animation frame.
- Use a one-shot timer while animating glass and previews, up to 120 Hz on AC power and 60 Hz on battery. Optional high refresh does not change Windows display settings.
- Give each identifiable display its own left-side widgets, order and compactness. Switch back to the shared layout or undo the change. Choose a drive from the disk overview and open another drive without changing the selection.
- Keep the dock and status icons in place when a notification or volume overlay arrives. If the row is full the transient message floats above it.
- Follow Windows high contrast or turn on extra contrast inside Smooth. Style files now include curves and accept version 1 presets. Local display identifiers, shortcuts and permissions stay outside exports.

### Notifications, media and devices

- Queue Windows banners while the panel is busy, optionally show them only on the main display and pause the reader on lock. An optional app attention signal shows just the name of a flashing window when a recent Windows banner is absent.
- Show a count for long notification lists. Check the current Windows snapshot before clearing all. A stale list or failed dismissal triggers feedback instead of a misleading success.
- Keep timeline updates and display controls tied to the open view. Separate media controls in window previews from the calendar setting.
- Use temporary Wi-Fi connections for supported new networks. Remembering a network requires an explicit choice and a verified connection. Timeouts no longer remove saved profiles. Unsupported networks open Windows settings. Radio changes await the actual result.
- Read brightness for the selected screen on demand. On laptops, use supported steps for the current power source. External DDC/CI requires explicit opt-in on each eligible display. Ambiguous targets and unavailable controls lead to Windows settings.
- Narrow foreground handoffs to the selected window, verify its owner and confirm destructive process actions. Avoid synchronous waits when enabling or releasing the Windows key handler.

### Performance and checks

- Prioritize visible Start tiles and one nearby row. Limit queued icon work, cache text measurement by size and look up scroll targets by row. Discard old responses after rapid scrolling.
- Refresh only the visible hardware metrics. Bound app name lookups, reset network history on interface changes and reuse window matches when only a title changes.
- Run a 15-second local sample from Settings → About for CPU, memory, handles and UI preparation times. Measurement stops automatically. No diagnostic report is sent.
- Added deterministic checks for motion reversals, display changes, device replies, notification conflicts, tray gestures, group editing, accessibility, rendering and caches. Live display changes, power switching and replacement under load still need separate hardware validation.

## 0.3.0-beta.1

28 December 2026 · Windows 10 x64 · local beta

### Appearance and motion

- Save up to three style profiles. Undo or redo the last 20 visual edits. A slider drag counts as one edit. Keyboard shortcuts work in the visual settings pages when no text field is active.
- Export a visual profile to `.data/SmoothStyle.json` and review changes before importing. A style carries no pins, account names, app paths or integration permissions. The exporter keeps existing files intact.
- Adjust glass density and blur per module, corner radius and icon magnification. Gaps between modules stay transparent. The adaptive colour choice remains a local preference.
- Set separate entry and exit effects, durations and delays. The timeline shows the actual order and timing of visible groups. Arrow keys move a timing slider by 10 ms or by 1 ms with Shift.
- Adjust edge depth, dwell and the delay before hiding. Interrupting a transition keeps the current pose and skips a second delay. Hidden modules have no click target. Align blur and input clipping with the moving group and stop scheduling frames during delays.
- Optionally suspend effects while Battery Saver is active on battery power. Keep Windows reduced-motion settings in force.

### Start, keyboard and accessibility

- Use Ctrl+L to jump to a letter, Ctrl+F to find a setting or focus Start search, and Ctrl+arrows to move a focused pin. Retain the selected result when the catalogue refreshes. Confirm session and power commands from search before executing.
- Scroll through every app match. Use the other keyboard layout for local Russian or English app searches without changing the query. File indexing and recent-file search stay disabled in the Windows 10 build.
- Choose scroll sensitivity from 50% to 200% without changing volume steps. Keep fractional touchpad input, coalesce redundant offsets and draw only the Start strips that enter view.
- Improve UI Automation navigation, keyboard focus after a scroll, small layouts, and access to enabled widgets that did not fit. Provide English, Polish and Russian strings.

### Windows integration and data

- Recheck notification access, handle reader timeouts, retain a short queue of banner references and hide preview text on request. Check the version of a notification before a dismissal. Distinguish access failures from an empty list.
- Check tray icon ownership before dispatch and restrict fallback activation to unambiguous windows. Recheck the selected power source before sending a power request.
- Separate a lost session record from a lost owner in taskbar recovery. Process system broadcasts once and release transient input and banner state on lock.
- Coalesce changes on a single worker, retry failed documents independently, protect unreadable data, and flush the last edits at exit. Disable external drops when the legacy stash is off.
- Add software rendering, geometry, performance and local archive checks. This build remains unsigned. Replacement is opt-in and limited to the primary screen.

## 0.3.0-alpha.5

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.
- Keep a revealed bar under the pointer when switching maximised applications. Batch Start icon updates, reuse unaffected scroll tiles and add drag-and-drop ordering for Start pins.
- Add a tray grid with local pinning and a direct link to Windows overflow. Show notifications, brightness and volume together on Home. Keep widgets behind the calendar button.
- Read the selected power mode separately from Battery Saver, check responses from Windows and expose Battery Saver settings.

- Keep thumbnail position and opacity in sync with the preview card when switching apps. Show a scrollable window list on crowded displays and release DWM registrations as previews leave.
- Read Windows Jump Lists for the bar and Start on demand. Match the app identity and destination format, including packaged file activation. Cancel stale readers and suppress duplicate destinations.

- Hide new panels by default. Keep the bar visible while using the native Windows tray and restore shortcuts for recognised applications from the main notification area.

- Add Air Focus with individual glass modules, 10 DIP corners and transparent gaps. Window matching tints the modules only.
- Reveal the bar at the screen edge over full-screen windows without resizing them. Hide the indicator until the last module leaves.
- Let maximized windows fill the primary display during auto-hide replacement. Restore Explorer's work area at the end of the session.
- Use a 320 ms vertical collapse and fade by default. Reveal the centre first, bring in side modules 70 ms later and wait 450 ms after pointer exit. Reverse in place on re-entry.
- Choose Air Focus, Glide, Glass, Wave, Dock or Off separately for each direction and module. Preview timings, delays and visibility on the live bar.
- Read standard toasts in an isolated process to protect the taskbar from Windows 10 notification provider failures.
- Apply precision wheel input directly to Start and Home. Keep keyboard navigation and a draggable scrollbar.
- Open the Windows overflow at the tray arrow without pausing replacement. Use the native Win+Space shortcut for the language button.
- Show Windows notifications with permission and keep the initial history silent. Click × or swipe a card sideways to dismiss it from Action Center. The header button clears all Windows notifications, including those outside the visible history. Closing a temporary banner leaves its notification in Action Center.
- Limit soft blur to individual bar groups, keep menus opaque and give the dock more space at both ends.
- Compact the volume panel, CPU and memory views. The thin slider keeps a larger pointer target.

## 0.3.0-alpha.4

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.

- Give the groups equal vertical margins under maximised windows. In Automatic mode, reserve the missing space with a temporary Windows appbar. Select Windows in Bar → Position to keep the original work area.
- Align covers, gauges, text and dock icons to consistent insets. Keep zoomed icons inside the rounded ends and leave room for active indicators.
- Centre the visible charge label inside the battery body and use one size for values from 0% to 100%.
- Align bar hints to their symbols and use a common gap. Move the hint when its target changes position.
- Check the rendered text bounds at five display scales.

## 0.3.0-alpha.3

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.

- Replace Aurora with blur confined to the rounded groups. Keep gaps transparent by default and use a neutral default palette. Offer five presets and one saved custom theme.
- Optionally match the reserved taskbar strip to a full-width window. Check up to five pixels on changes and keep the result in memory only.
- Increase fitted height and allow independent side margins. Give the first and last dock icons room to magnify. Keep all resting widgets the same height.
- Reorder enabled widgets by dragging their handles. Preview the order before dropping. Escape, losing mouse capture and dropping outside the list cancel the change.
- Show the battery percentage inside the icon, next to it or only in the tooltip.
- Refresh the input language on Windows notifications and read the focused thread again after the switch. Pause periodic checks when the display is off or a game owns the screen.

## 0.3.0-alpha.2

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.

- Start new profiles in Automatic mode with a desktop gap of 12 logical pixels. During replacement with auto-hide off, the groups fit inside the Windows taskbar area when a window reaches the bar. Keep explicit choices in existing profiles.
- Add Aurora and Glass to Appearance with previews for all four backgrounds. Aurora adds colour only inside the reserved strip. Glass leaves the gaps transparent.
- Apply small touchpad deltas directly to the settings list and keep the scroll position across refreshes. Drag the scrollbar to reach distant settings.
- Verify scroll gestures, focus changes, dragging and the reserved strip in isolated Windows tests.

## 0.3.0-alpha.1

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.

- Open **Edit layout** from the bar's context menu. Choose Floating, Automatic or Compact bar, set the gap and adjust auto-hide together.
- Start new profiles with 16 logical pixels of space below the bar. Keep explicit placement preferences from earlier profiles. Floating gaps let clicks reach windows underneath.
- Preview the current monitor using the same measurements as the actual bar. Check whether each widget will fit, change its order, give it priority or switch to narrower widgets.
- Let smaller widgets use space left by a wider one. Keep the centre available for Start and apps. Use a compact navigation rail on narrow displays.
- Keep the bar visible while editing, except over full-screen apps. The Windows work area is unchanged.

## 0.2.0-alpha.1

28 December 2026 · Windows 10 x64 · development build

- Keep both transparent overlay windows one physical pixel short of the monitor width. Windows 10 can now show notifications while Smooth is running without marking the desktop as busy.
- Check for Windows banners every second while enabled. Keep textless notifications in the list and allow different apps to send identical text without dropping the second banner.
- Clear the tray arrow’s focus ring when a popup opens, the bar hides or the keyboard leaves Smooth. Keep keyboard actions tied to the same app when icons change.
- Wait for Windows Search to release the keyboard before showing Smooth Start on a Win tap. Cancel a pending switch on new input.
- Toggle Smooth Start with a single press of Win during replacement. Keep Windows shortcuts and provide an opt-out under Start and search.
- Include Start shortcuts to websites and manuals. Show the total count, recycle scroll surfaces and update grid icons without rebuilding the accessibility tree.
- Use Explorer’s tray buttons for native actions, including right-click and a guarded double-click for hidden app windows. Open Bluetooth devices directly.

- Open playback controls from the track on the bar. Keep the clock shortcut for notifications and quick settings. Ignore a seek if the source or track changed during the drag.
- Hide individual widgets or just the media player from their context menus. Restore them in Bar settings.
- Keep File Explorer in its pinned slot while the application catalog loads. Centre the press animation for Lift and Pulse.
- Give notification settings their own page, remove duplicate controls and show the actual visible Start grid. Discard outdated replies after calendar, weather or account changes.
- Render diagnostic images and run graphics checks with a software device and no desktop compositor targets.
- Open the tray grid automatically when dragging a pinned icon. Drop on the arrow or grid to hide, or middle-click to move either way. These choices stay in the local Smooth profile.
- Toggle Battery Saver while unplugged on Windows 10 x64 builds 19041–19045, verify the result and keep Windows battery settings available. The switch uses an undocumented, version-limited Windows interface.
- Bound pending icon loads and evict less recently used images in batches. Limit input bursts between frames and defer updates to fully hidden modules.

- Click the speaker for a compact slider with mute, percentage, output name and mixer. Use the wheel for 1%, 2% or 5% steps. Shift uses 1%. Middle-click toggles mute and right-click opens the mixer.
- Keep mute when changing levels. Bind writes to the selected output and reconcile the slider with Windows after release. Only poll sessions while a mixer is open.
- Open power controls directly from the battery. Keep the clock and network controls independent of the volume wheel.
- Allow Smooth auto-hide during temporary replacement. Slide all groups together, pass clicks through the hidden edge, and respect reduced motion. Windows can still reserve space for its taskbar.
- Add English, Russian and Polish labels and regression checks for controls, device switches, rapid reversals and input regions.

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
