# Smooth Win10 · 0.3.0-beta.14

Windows 10 x64 · [Project](https://github.com/GRSdzn/smooth-win10) · [Original Smooth](https://github.com/fursonek/smooth/tree/v0.5.0) · [GPL-3.0-only](LICENSE)

## English

To try it alongside Windows, extract the ZIP to a writable folder and run **SmoothWin10.exe**. This unsigned beta replaces the primary taskbar only if you enable replacement. **Ctrl+Alt+F9** brings Windows back. Choose **Settings → General → Language** to change it.

### New in beta.14

- When you close the last window of an unpinned app, its icon fades in place. The other icons move with the dock, and clicks follow the moving buttons.
- Window previews are smaller and have a single frame. A short line marks the active window.
- On supported windows, minimize and restore animations use the app icon as their endpoint, even when you minimize from the title bar.

### New in beta.13

- Smooth checks the owner of the Windows taskbar before hiding it. On small screens and at high scaling, the layout adjusts to the available space without changing the saved zoom.
- If a damaged profile has a different recovery copy already, Smooth leaves both files untouched. Back them up before repairing the profile.
- A new profile follows the Windows display language. Russian and Polish are available alongside the English fallback. Your previous selection takes priority.

### New in beta.12

- Smooth places recognized tray menus next to the clicked icon. Each app still provides its commands. Changes to unread counts no longer invalidate an unambiguous click.
- In Start and on the bar, shortcuts without a jump list open at their final menu size.

### New in beta.11

- Right-click an icon next to the clock or in the hidden grid to open the app’s own menu. Its commands depend on the app. **Ctrl + right-click** opens the Smooth icon options. **Shift + right-click** on the arrow shows the original Windows tray.

### New in beta.10

- **Start.** Drag an item from **All apps** to a pinned slot or the group header. Neighbours slide aside. Drag again to reorder, or press **Esc** to cancel. Dropping on a group moves the shortcut there and keeps it in All pinned.
- **Tray.** Drag an icon between the hidden grid and the clock. Drop it on a neighbour to change the order. The arrow accepts drops in both directions.
- **Screenshots.** With Smooth Start handling the Windows key, **Win+Shift+S** calls the Windows screen snipping tool. Select the area in Windows.
- **Glass.** Blur starts with the first frame and reaches the chosen level within 96 ms of animation time. A submenu leaves the other panels at their current blur level.

### New in beta.9

- Right-click a module or status icon for its own commands. App menus group Jump Lists, windows and pinning. Windows keeps **Alt+Tab**.
- Right-click the clock and choose **Edit quick actions**. Pick up to 16 of 26 actions. Drag to reorder, use − to remove and + to add, or select a tile to replace it. A gear opens Windows settings.
- Under **Appearance → Menus and settings** choose **Match bar**, **Custom** or **Solid**. Custom density and blur apply to all menus together. At high blur levels Smooth mixes in more tint to hide fine detail on Windows 10.

### New in beta.8

- Click the network icon for Windows VPN profiles and Wi-Fi. Windows handles sign-in. Right-click and choose **Quick settings**.
- With auto-hide enabled in replacement mode, a pair of windows snapped left and right can use the space down to the bottom of the display.

### New in beta.7

Click an app icon to minimize or restore its window. When Windows requests the taskbar button position, Smooth sends the icon’s current coordinates. Windows draws one transition, even if the dock is still sliding into view. New apps use their usual opening animation. Turn this off in **Settings → Animations → Apps → Open from the dock**.

### New in beta.5

Fast double-clicks in the tray now survive a slow response from Explorer. The grid holds its positions while you press or drag an icon. Taskbar links for different profiles keep their original arguments. While the bar is hidden, the countdown can sleep until the alarm.

### Startup and recovery

In **Settings → General → Windows**, choose how Smooth starts. Both switches are off in a new profile.

- **Replace the taskbar on launch** applies on double-click and at sign-in. Use `--try` to preview or `--replace` for one session.
- **Start with Windows** registers this copy for your account. Turn it off before moving or deleting the folder. Windows controls launch timing and may disable the entry in Task Manager.

Smooth waits for its first frame and a recovery process before hiding the main Windows taskbar. If Explorer restarts, Smooth checks the new taskbar for up to 15 seconds. If the check fails, use **Replace** after Explorer is ready. Right-click a remaining block to reach Start or tray controls when their usual block is hidden.

### New in beta.3

When you scroll through windows or pinned apps, Smooth redraws only the visible rows. If a new window joins a group while its close menu is open, Smooth cancels the old command. A notification that changes its text keeps its place in the queue.

#### More controls from beta.2

| What you want to do | How |
| --- | --- |
| Group your work apps | With the Start search field empty, press **Ctrl+Shift+G**. Right-click an app to add it. **Ctrl+G** opens the group menu, **Ctrl+Tab** cycles groups and **F2** renames the current group. Create up to 12 groups |
| Choose the buttons below notifications | In **Quick actions**, choose up to 16 of the 26 actions and drag to reorder them |
| Arrange a second display | Open Bar settings on that display and enable **Separate widgets on this display**. The left widgets get their own selection, order and width. Replacement still applies to the primary taskbar only |
| Test a transition | On **Animations**, select a module, change the reveal and hide curves and press **Ctrl+Enter** |
| Check resource use | **About → Measure for 15 seconds** reports the bar process, memory, handles and UI preparation time. **F1** opens the shortcut guide |

In **Notifications** you can keep banners on the primary display. Turn on **Window requests attention** to show the name of a flashing app once. Message text and history still require Windows notifications.

For new Wi-Fi networks, **Remember this network** starts off. Built-in displays use the brightness steps for the current power source. For a compatible external monitor, enable **DDC/CI** on that display in **General**. If the control is unavailable, the button opens Windows display settings.

New profiles hide the bar automatically. Pause at the bottom edge to reveal it. If the Windows taskbar is still visible, pause just above it.

Press **Ctrl+F** in Settings and type a word such as `blur`, `volume` or `touchpad`. Press Enter to open the matching control. Adjust **General → Scroll speed** from 50% to 200% without affecting the speaker.

**Style profiles** stores three combinations of colours, glass, layout and motion. In the appearance, profiles, animations, bar and app pages, use **Ctrl+Z** and **Ctrl+Y** to undo and redo up to 20 changes. One drag counts as one change. Your pins and Windows settings stay in place.

**Export** creates `.data/SmoothStyle.json` next to the executable. Move that file first if you want to keep a second copy. To import, place it in the same folder of the destination build, select **Import**, compare the two previews and choose **Apply**. Esc cancels the preview. Files over 32 KB and unsupported settings are rejected.

Right-click a widget to hide it. Restore the widget in **Settings → Bar**.

Click the track on the left for playback controls. Players can offer seeking, previous and next tracks, or multiple sources. Right-click the track and select **Hide player on the bar** to keep timers and banners visible. Turn it back on under **Settings → Bar → Media player**.

Drag a hidden icon onto the clock area to pin it. Dragging a pinned icon opens the grid automatically. Drop it on the grid or arrow to hide it. Middle-click also toggles a pin. Smooth saves the order in its profile. For Explorer’s list by default, turn off **Settings → Bar → Custom tray**.

Click a tray icon to open its app or device list. Right-click for the app’s menu. Use **Ctrl + click** for a one-off double-click or **Ctrl + right-click → Always double-click** to remember it for one icon. **Shift + right-click the arrow** opens the Windows overflow.

In replacement mode press **Win** to open or close Smooth Start. To return to Windows Start, turn off **Settings → Start and search → Open Smooth Start with Win**. Windows keeps Win+E, Win+Space and Alt+Tab. **All apps** includes registered shortcuts to websites and manuals. The row setting controls how many rows are visible at once.

Drag pinned apps in Start to reorder them independently of the dock. **Esc** cancels a drag.

Choose **Edit layout → Bar style → Automatic**. With at least two active widgets, drag the dotted handles to reorder them. Press Esc to cancel. Change the theme or save your own in **Settings → Appearance**. Change the battery percentage in **Bar → Status indicators**.

Hover over a running app and move along the bar to switch previews. When windows no longer fit in two rows, use the scrollable list. Windows supplies the thumbnails in memory. Smooth never saves these previews to disk.

Right-click an app on the bar or in Start to see its [Windows Jump List](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions). Apps publish their own destinations and commands. Reopen a folder in File Explorer, a project in VS Code or a page in Vivaldi. A browser's list can differ from its open tabs. If no compatible entries are available, the usual app actions remain. Smooth requests the list when you open the menu. It keeps no history of its own. Scroll or use the arrow keys to reach more items. Turn the feature off under **Settings → Apps → Jump Lists**.

Choose **Appearance → Air Focus** for monochrome glass with 10 DIP corners. Hold the pointer at the bottom edge over a full-screen window to reveal the bar. The thin line returns once the last module has left. The app keeps its original size. The game setting in General can suspend the panel entirely.

In **Air Focus**, modules slide down, compress vertically and fade over 320 ms. On reveal the centre leads by 70 ms. Moving away starts a 450 ms countdown. Return to the edge to reverse the motion.

Open **Settings → Animations** and choose a module or **All**. Set its visibility, entry and exit, duration and delay. **Glide** slides, **Glass** comes into focus, **Wave** reveals modules in sequence and **Dock** moves them as a group. Use **Preview motion** on the live bar. Turning off interface animations also skips delays.

The gaps are always transparent. **Appearance → Module tint → Match window** adds a hint of colour only to the glass of individual modules. With replacement active and automatic or compact sizing, Smooth samples five points along a full-width window’s bottom edge. If the colours disagree it keeps the theme tint. No screenshot is saved.

**Bar → Position → Gap above and below**. During replacement in Automatic mode, Smooth temporarily asks Windows for room for equal margins above and below the groups. At 150% scaling the groups are 63 pixels high with 12 pixels above and below by default. Choose **Windows** to keep the original taskbar height.

The bell in Start and Quick settings opens notifications. Click the clock for notifications, brightness, volume and shortcuts. The calendar button opens the agenda, timer and media controls.

**Power** lets you switch Battery Saver on or off while unplugged. Smooth checks the result with Windows. This temporary switch uses an undocumented interface on Windows 10 x64 builds 19041–19045. The battery settings button remains available if Windows declines the request.

Control messages and banners in **Settings → Notifications**. With Windows permission, Smooth mirrors up to 48 notifications in memory. To dismiss one notification from Windows Action Center, click × on its card, drag it sideways or swipe horizontally with two fingers on a touchpad that supports horizontal scrolling. The trash can in the header clears **all Windows notifications**, including those outside the 48 shown here. Closing a temporary banner only hides that banner. If access is unavailable, the bell opens the Windows Action Center (Win+A). A separate copy of the same executable reads standard Windows toast notifications through private pipes. It exits when the panel closes or the feature is disabled.

If a notification is also missing from Win+A, check the sender’s settings. In apps with their own popups, such as Telegram Desktop, choose Windows notifications to include them in Smooth.

Click the speaker for the slider or right-click it and choose **Volume mixer**. Scroll with Shift for 1% steps.

In replacement mode, auto-hide gives maximized windows the primary taskbar space until Smooth restores Explorer’s bar. Hovering leaves the work area unchanged.

For temporary replacement, keep both bars on the bottom edge of the main display with Windows auto-hide off. Select **Settings → General → Windows → Replace**. During replacement, **Ctrl+Alt+F9** switches between the two modes and **Ctrl+Alt+F10** exits Smooth. If the Windows taskbar stays hidden, run `.\SmoothWin10.exe --restore` in the same folder.

Close Smooth before moving or updating it. Keep the adjacent `.data` folder for your settings. Never include your personal profile when sharing a copy.

## Русский

Распакуйте ZIP в папку с правом записи и запустите **SmoothWin10.exe**. У бета-версии нет цифровой подписи. Замена основной панели Windows включается отдельно. Чтобы вернуть её, нажмите **Ctrl+Alt+F9**. Изменить язык можно в разделе **Настройки → Общие → Язык**.

### Новое в beta.14

- Когда вы закрываете последнее окно незакреплённого приложения, его значок плавно исчезает на месте. Соседние значки сдвигаются вместе с краями панели. Области нажатия следуют за значками.
- Миниатюры окон стали компактнее. Убрали вложенные рамки, а активное окно отметили короткой линией.
- В поддерживаемых приложениях окно сворачивается к своему значку и разворачивается из него. Это работает и при сворачивании кнопкой в заголовке окна.

### Новое в beta.13

- Перед скрытием панели Windows Smooth проверяет, что она принадлежит системному Проводнику. На небольших экранах с высоким масштабом элементы подстраиваются под доступное место, сохраняя настройку масштаба.
- Если для повреждённого профиля уже есть другая резервная копия, оба файла останутся на месте. Сохраните их перед восстановлением настроек.
- В новом профиле язык определяется по языку интерфейса Windows. Доступны русский и польский, для остальных языков используется английский. Выбор в сохранённом профиле имеет приоритет.

### Новое в beta.12

- Smooth размещает распознанные меню трея рядом с нажатым значком. Состав команд по-прежнему определяет приложение. Если значок однозначно определён, смена счётчика непрочитанных больше не мешает клику.
- Меню ярлыков без списка переходов сразу открывается в нужном размере и в «Пуске», и на панели.

### Новое в beta.11

- Нажмите правой кнопкой на значок у часов или в сетке скрытых значков. Откроется меню самого приложения. Список команд определяет приложение. **Ctrl + правая кнопка** открывает настройки значка в Smooth. **Shift + правая кнопка по стрелке** открывает системный трей Windows.

### Новое в beta.10

- **Пуск.** Перетащите значок из раздела «Все приложения» в нужную ячейку или на заголовок избранного. Соседние значки раздвинутся. Меняйте порядок тем же жестом. **Esc** отменяет перенос. Если выбрана группа, значок перейдёт в неё и останется в общем списке закреплённых.
- **Трей.** Перетащите значок из сетки на блок с часами или обратно. Чтобы поменять порядок, отпустите значок над соседним. Стрелка принимает значки в обе стороны.
- **Снимки экрана.** Если клавиша Win открывает «Пуск» Smooth, сочетание **Win+Shift+S** вызывает системные «Ножницы». Область снимка выбираете вы.
- **Стекло.** Размытие начинается с первого кадра. Переход занимает до 96 мс по таймеру анимации. При открытии подменю эффект у соседних блоков сохраняется.

### Новое в beta.9

- Правая кнопка мыши открывает команды выбранного блока или индикатора. В меню приложения собраны списки переходов, окна и закрепление. **Alt+Tab** остаётся у Windows.
- Нажмите правой кнопкой на часы и выберите **Изменить быстрые действия**. Доступно до 16 плиток из 26. Перетаскивайте плитки, удаляйте кнопкой «−», добавляйте кнопкой «+». Для замены нажмите на плитку. Шестерёнка в углу означает переход в параметры Windows.
- В разделе **Оформление → Меню и настройки** выберите **Как у панели**, **Свой** или **Сплошной**. Плотность и размытие можно задать для всех меню вместе. На верхних значениях размытия Smooth усиливает тонировку, чтобы детали за стеклом меньше просвечивали.

### Новое в beta.8

- Нажмите значок сети, чтобы увидеть профили VPN Windows и сети Wi-Fi. Входом управляет Windows. В контекстном меню есть пункт **Быстрые настройки**.
- Когда Smooth заменяет панель задач и включено автоскрытие, два прикреплённых слева и справа окна занимают экран до нижней границы.

### Новое в beta.7

При сворачивании и восстановлении окна по нажатию на значок Smooth передаёт Windows его координаты по запросу. Система рисует один переход, даже если панель ещё выезжает. При первом запуске приложение открывается как обычно. Привязку можно отключить в разделе **Настройки → Анимации → Приложения → Вылет приложений из панели**.

### Новое в beta.5

Трей распознаёт быстрый двойной клик, даже если Проводник отвечает медленно. Значки сохраняют свои места, пока вы удерживаете или перетаскиваете один из них. Ярлыки разных профилей открываются с исходными параметрами. Скрытый таймер может ждать окончания отсчёта без ежесекундных обновлений.

### Запуск и восстановление

В **Настройки → Общие → Windows** появились два независимых переключателя. В новом профиле оба выключены.

- **Заменять панель задач при запуске** действует при запуске вручную и при входе в систему. Для предпросмотра используйте `--try`, для замены на один сеанс — `--replace`.
- **Запускать вместе с Windows** добавляет эту копию в автозагрузку текущего пользователя. Перед переносом или удалением папки выключите эту опцию. Windows сама определяет время старта и может отключить запуск через диспетчер задач.

Smooth скрывает основную панель Windows после первого кадра и проверки процесса восстановления. Если Проводник перезапустится, Smooth до 15 секунд проверяет готовность новой панели. Если замена не сработала, нажмите **Заменить**, когда Проводник будет готов. Если вы скрыли блок с приложениями или часами, щёлкните правой кнопкой по другому блоку для доступа к «Пуску» или функциям трея.

### Новое в beta.3

При прокрутке списка окон и сетки закреплённых приложений Smooth перерисовывает только видимые строки. Если перед закрытием группы в ней появилось новое окно, панель отменяет команду. Когда приложение обновляет текст уведомления, баннер сохраняет своё место в очереди.

#### Что ещё доступно с beta.2

| Что сделать | Как |
| --- | --- |
| Собрать рабочие приложения в группу | В «Пуске» с пустым поиском нажмите **Ctrl+Shift+G**. Добавляйте приложения правой кнопкой. **Ctrl+G** открывает список групп, **Ctrl+Tab** переключает их, **F2** переименовывает выбранную. Доступно до 12 групп |
| Выбрать кнопки под уведомлениями | **Быстрые действия**. Выберите до 16 кнопок из 26 и расставьте их перетаскиванием |
| Настроить второй экран | В настройках панели на этом экране включите **Отдельные виджеты на этом экране**. У левых блоков будет свой состав, порядок и ширина. Режим замены по-прежнему действует только на основном мониторе |
| Проверить переход | На странице **Анимации** задайте кривые появления и скрытия блока и нажмите **Ctrl+Enter** |
| Посмотреть нагрузку | **О программе → Замер за 15 секунд**. Внутренний замер показывает процесс панели, память, дескрипторы и время подготовки интерфейса. **F1** открывает справку по клавишам |

В **Уведомлениях** можно оставить баннеры только на основном экране. Если программа мигает на панели задач, включите **Окно просит внимания**. Smooth один раз покажет имя приложения. Для текста сообщения и истории по-прежнему нужны уведомления Windows.

У новых сетей Wi-Fi параметр **Запомнить эту сеть** выключен. Для встроенной матрицы используются уровни яркости текущего источника питания. Управление совместимым внешним монитором по **DDC/CI** включается отдельно для этого экрана в разделе **Общие**. При недоступной регулировке откройте параметры экрана Windows.

В новом профиле панель скрывается автоматически. Задержите курсор у нижней границы экрана, чтобы её открыть. Если панель Windows всё ещё на месте, подведите курсор к её верхней границе.

Нажмите **Ctrl+F** в настройках и введите, например, «размытие», «громкость» или «тачпад». Enter откроет нужный параметр. В разделе **Общие → Скорость прокрутки** можно выбрать от 50 до 200%. Шаг громкости останется прежним.

В **Профилях оформления** можно сохранить три варианта цветов, стекла, расположения блоков и движения. На страницах оформления, профилей, анимаций, панели и приложений работают **Ctrl+Z** и **Ctrl+Y**. Доступны последние 20 изменений до выхода из Smooth. Перетаскивание ползунка считается одним изменением. Закрепления и настройки Windows сохраняются.

Кнопка **Экспорт** создаёт файл `.data/SmoothStyle.json` рядом с программой. Перед следующим экспортом переместите файл. Для переноса в другую сборку положите его в её папку `.data`, нажмите **Импорт**, сравните два варианта и выберите **Применить**. Esc отменяет просмотр. Размер файла ограничен 32 КБ. Неподдерживаемые параметры отклоняются.

Нажмите правой кнопкой на виджет и выберите **Скрыть блок**. Вернуть его можно в разделе **Настройки → Панель**.

Нажмите на название трека слева, чтобы открыть плеер. Кнопки переключения, перемотка и выбор источника зависят от возможностей приложения. Чтобы оставить только таймер и баннеры, нажмите правой кнопкой на трек и выберите **Скрыть плеер на панели**. Вернуть плеер можно в разделе **Настройки → Панель → Плеер**.

Чтобы закрепить значок, перетащите его из сетки на блок с часами. Если потянуть значок обратно, сетка откроется сама. Отпустите значок над сеткой или стрелкой. Можно также нажать на значок средней кнопкой мыши. Порядок хранится в профиле Smooth. Чтобы по умолчанию открывать системный список, выключите **Настройки → Панель → Собственный трей**.

Нажатие на значок открывает приложение или список устройств Bluetooth. Правая кнопка вызывает меню приложения. Для разового двойного щелчка используйте **Ctrl + щелчок**. Чтобы сохранить такой способ для одного значка, нажмите **Ctrl + правая кнопка по значку → Всегда открывать двойным щелчком**. **Shift + правая кнопка по стрелке** открывает скрытые значки Windows.

В режиме замены нажмите **Win**, чтобы открыть или закрыть «Пуск» Smooth. Для возврата к системному меню выключите **Настройки → Пуск и поиск → Открывать «Пуск» Smooth клавишей Win**. Сочетания Win+E, Win+Пробел и Alt+Tab остаются у Windows. В раздел **Все приложения** входят и ярлыки сайтов и справки из меню Windows. Число строк в настройках определяет, сколько рядов видно без прокрутки.

Перетаскивайте закреплённые приложения в «Пуске». Порядок на панели сохранится. **Esc** отменяет перенос.

Выберите **Настроить панель → Вид панели → Авто**. Включите хотя бы два блока и перетащите один за точки у номера. Esc отменяет перенос. В разделе **Настройки → Оформление** можно выбрать и сохранить тему. Отображение заряда меняется в **Панель → Индикаторы**.

Наведите курсор на значок запущенного приложения. Чтобы переключиться между предпросмотрами, проведите курсором вдоль панели. Когда окна уже не помещаются в два ряда, появляется прокручиваемый список. Windows формирует миниатюры в памяти, Smooth не записывает снимки окон на диск.

По правому клику на панели или в «Пуске» доступны [списки переходов Windows](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions). Приложения сами публикуют папки, документы, страницы и команды. Например, в Проводнике можно вернуться к папке, в VS Code открыть проект, а в Vivaldi выбрать страницу. Открытые вкладки могут отличаться от списка. При отсутствии подходящих пунктов остаются обычные команды приложения. Smooth запрашивает список при открытии меню и не сохраняет свою копию истории. Для прокрутки используйте колесо, тачпад или стрелки. Отключить списки можно в разделе **Настройки → Приложения → Списки переходов**.

Включите **Оформление → Air Focus** для монохромного стекла со скруглением 10 логических пикселей. В полноэкранном режиме задержите курсор у нижнего края. При появлении панели тонкая линия исчезнет, после скрытия последнего блока вернётся. Размер окна останется прежним. В разделе «Общие» можно отдельно отключить панель для игр.

В режиме **Air Focus** блоки за 320 мс опускаются, сжимаются по вертикали и становятся прозрачными. При появлении центр опережает боковые блоки на 70 мс. Через 450 мс после ухода курсора начинается скрытие. Верните курсор к краю, чтобы развернуть движение.

Откройте **Настройки → Анимации** и выберите блок или **Все**. Можно настроить видимость и отдельно задать эффект, длительность и задержку появления и скрытия. **Glide** выдвигает блоки, **Glass** проявляет их из размытия, **Wave** показывает по очереди, **Dock** движет их вместе. Кнопка **Проверить** запускает переход на самой панели. При отключении анимации задержки тоже отключаются.

Промежутки между блоками всегда прозрачны. В разделе **Оформление → Оттенок блоков → В цвет окна** можно добавить стеклу оттенок приложения. В режиме замены выберите вид «Авто» или «Компактная» и отключите автоскрытие. Для окна во всю ширину Smooth проверяет пять точек вдоль его нижнего края. Если цвета сильно различаются, сохраняется оттенок темы. Снимки экрана не сохраняются.

**Панель → Позиция → Отступ сверху и снизу**. При замене в режиме «Авто» Smooth временно запрашивает у Windows место для одинаковых полей над блоками и под ними. При масштабе 150% стандартная высота блоков составляет 63 пикселя, поля по 12 пикселей. Выбор **Windows** сохраняет исходную высоту системной полосы.

Колокольчик в «Пуске» и быстрых настройках открывает уведомления. Нажмите на часы, чтобы увидеть уведомления, яркость, громкость и быстрые действия. Кнопка календаря открывает расписание, таймер и плеер.

В меню **Питание** можно включать и выключать экономию заряда при работе от батареи. Smooth проверяет результат в Windows. Временное переключение использует недокументированный интерфейс Windows 10 x64 в сборках 19041–19045. Если Windows отклонит запрос, можно открыть системные параметры батареи.

В разделе **Настройки → Уведомления** можно включить список сообщений и баннеры. С разрешения Windows Smooth хранит в памяти до 48 уведомлений. Чтобы удалить одно уведомление из центра уведомлений Windows, нажмите × на карточке, перетащите её в сторону мышью или смахните двумя пальцами на тачпаде с горизонтальной прокруткой. Корзина в заголовке очищает **все уведомления Windows**, включая те, которые не попали в список из 48 карточек. Крестик на временном баннере только скрывает баннер. Если доступа нет, колокольчик открывает системный центр уведомлений (Win+A). Стандартные уведомления Windows читает отдельный процесс Smooth. Он передаёт их панели через закрытые каналы в памяти и завершается при выходе или отключении функции.

Если уведомление отсутствует и в Win+A, проверьте настройки отправителя. В приложениях с собственными всплывающими окнами, например в Telegram Desktop, выберите уведомления Windows, чтобы они попадали в список Smooth.

Нажмите на динамик, чтобы открыть ползунок. В контекстном меню выберите **Микшер громкости**. Shift с колесом меняет уровень на 1%.

При замене с автоскрытием развёрнутые окна получают место штатной панели на основном экране до её восстановления. Наведение и скрытие не меняют рабочую область.

Для временной замены расположите обе панели внизу основного экрана и выключите автоскрытие в Windows. Выберите **Настройки → Общие → Windows → Заменить**. Сочетание **Ctrl+Alt+F9** переключает режимы, а **Ctrl+Alt+F10** закрывает Smooth. Если панель Windows осталась скрыта, выполните `.\SmoothWin10.exe --restore` в той же папке.

Перед переносом или обновлением закройте Smooth. Для сохранения настроек оставьте рядом с программой папку `.data`. В ней могут быть личные сведения.

## Polski

Rozpakuj ZIP do folderu z prawem zapisu i uruchom **SmoothWin10.exe**. Ta wersja beta nie ma podpisu cyfrowego. Zastępowanie głównego paska Windows włącza się osobno. **Ctrl+Alt+F9** przywraca pasek Windows. Język zmienisz w sekcji **Ustawienia → Ogólne → Język**.

### Nowości w beta.14

- Po zamknięciu ostatniego okna nieprzypiętej aplikacji jej ikona zanika w miejscu. Sąsiednie ikony i ich obszary kliknięcia przesuwają się razem z krawędziami paska.
- Podglądy okien są mniejsze i mają pojedynczą ramkę. Krótka linia wskazuje aktywne okno.
- W obsługiwanych aplikacjach okno minimalizuje się do swojej ikony i rozwija się z niej. Działa to również po kliknięciu przycisku minimalizacji na pasku tytułu.

### Nowości w beta.13

- Przed ukryciem paska Windows Smooth sprawdza, czy należy on do systemowego Eksploratora. Na małych ekranach przy dużym skalowaniu układ dopasowuje się do dostępnego miejsca bez zmiany zapisanego powiększenia.
- Jeśli istnieje już inna kopia uszkodzonego profilu, oba pliki pozostaną bez zmian. Zachowaj je przed naprawą profilu.
- Nowy profil korzysta z języka interfejsu Windows. Dla języka polskiego i rosyjskiego dostępne są tłumaczenia, a dla pozostałych języków domyślny jest angielski. Zapisany wybór ma pierwszeństwo.

### Nowości w beta.12

- Smooth umieszcza rozpoznane menu zasobnika obok klikniętej ikony. Polecenia nadal pochodzą z aplikacji. Jeśli ikona jest jednoznaczna, zmiana licznika nieprzeczytanych wiadomości nie zakłóca kliknięcia.
- W menu Start i na pasku skróty bez listy szybkiego dostępu od razu otwierają menu w docelowym rozmiarze.

### Nowości w beta.11

- Kliknij prawym przyciskiem ikonę obok zegara lub w siatce ukrytych ikon, aby otworzyć menu danej aplikacji. Polecenia zależą od aplikacji. **Ctrl + prawy przycisk** otwiera opcje ikony w Smooth. **Shift + prawy przycisk na strzałce** pokazuje zasobnik systemu Windows.

### Nowości w beta.10

- **Start.** Przeciągnij ikonę z listy wszystkich aplikacji na wybrane miejsce lub nagłówek grupy. Pozostałe ikony się rozsuną. Przeciągaj przypięte ikony, aby zmienić ich kolejność. **Esc** anuluje przenoszenie. Ikona przeniesiona do grupy pozostaje też na liście wszystkich przypiętych aplikacji.
- **Zasobnik.** Przeciągaj ikony między siatką a zegarem. Upuść ikonę na sąsiedniej, aby zmienić kolejność. Strzałka przyjmuje ikony w obu kierunkach.
- **Zrzuty ekranu.** Jeśli klawisz Win otwiera menu Start w Smooth, skrót **Win+Shift+S** uruchamia systemowe narzędzie Wycinanie. Wybierz obszar w systemie Windows.
- **Szkło.** Rozmycie zaczyna się od pierwszej klatki. Przejście trwa do 96 ms czasu animacji. Otwarcie podmenu zachowuje rozmycie pozostałych paneli.

### Nowości w beta.9

- Kliknij prawym przyciskiem myszy moduł lub wskaźnik, by zobaczyć jego polecenia. Menu aplikacji zawiera listy szybkiego dostępu i opcje okien oraz przypinania. **Alt+Tab** obsługuje Windows.
- Kliknij zegar prawym przyciskiem myszy i wybierz **Edytuj szybkie akcje**. Wybierz do 16 z 26 akcji. Przeciągaj kafelki, usuwaj je przyciskiem − i dodawaj przyciskiem +. Kliknij kafelek, aby go zastąpić. Koło zębate oznacza przejście do ustawień systemu Windows.
- W sekcji **Wygląd → Menu i ustawienia** dopasuj tło do paska, wybierz własne parametry lub użyj jednolitego tła. Przy mocnym rozmyciu Smooth zwiększa krycie, aby szczegóły w tle były mniej widoczne.

### Nowości w beta.8

- Kliknij ikonę sieci, aby wyświetlić profile VPN systemu Windows i sieci Wi-Fi. Logowanie obsługuje system Windows. Kliknij prawym przyciskiem i wybierz **Szybkie ustawienia**.
- Gdy Smooth zastępuje pasek zadań i automatycznie się ukrywa, dwa okna przyciągnięte do lewej i prawej krawędzi sięgają do dołu ekranu.

### Nowości w beta.7

Gdy klikniesz ikonę, aby zminimalizować lub przywrócić okno, Smooth przekazuje systemowi Windows bieżące współrzędne ikony na żądanie. System wyświetla jedną animację, nawet jeśli pasek wciąż się wysuwa. Nowe aplikacje otwierają się w zwykły sposób. Funkcję można wyłączyć w sekcji **Ustawienia → Animacje → Aplikacje → Otwieranie z paska**.

### Nowości w beta.5

Zasobnik rozpoznaje szybkie podwójne kliknięcie nawet przy wolnej odpowiedzi Eksploratora. Ikony pozostają na swoich miejscach podczas przytrzymywania i przeciągania. Skróty do różnych profili zachowują oryginalne parametry. Gdy pasek jest ukryty, minutnik może czekać na alarm bez odświeżania co sekundę.

### Uruchamianie i przywracanie

W **Ustawienia → Ogólne → Windows** są dwa niezależne przełączniki. W nowym profilu oba są wyłączone.

- **Zastępuj pasek zadań po uruchomieniu** działa przy ręcznym uruchomieniu i logowaniu. Użyj `--try`, aby uruchomić podgląd, lub `--replace`, aby zastąpić pasek na czas jednej sesji.
- **Uruchamiaj razem z Windows** dodaje tę kopię do autostartu bieżącego użytkownika. Wyłącz opcję przed przeniesieniem lub usunięciem folderu. Windows ustala moment uruchomienia i może wyłączyć wpis w Menedżerze zadań.

Smooth ukrywa główny pasek Windows po wyświetleniu pierwszej klatki i sprawdzeniu procesu odzyskiwania. Po restarcie Eksploratora czeka do 15 sekund na nowy pasek. Jeśli się nie uda, wybierz **Zastąp**, gdy Eksplorator będzie gotowy. Po ukryciu zegara lub aplikacji kliknij inny moduł prawym przyciskiem, aby otworzyć Start lub zasobnik.

### Nowości w beta.3

Podczas przewijania listy okien i siatki przypiętych aplikacji Smooth odświeża tylko widoczne wiersze. Jeśli przed zamknięciem grupy pojawi się w niej nowe okno, panel anuluje polecenie. Gdy aplikacja zmieni treść powiadomienia, baner zachowa swoje miejsce w kolejce.

#### Funkcje dostępne od beta.2

| Cel | Jak to zrobić |
| --- | --- |
| Utworzyć grupę aplikacji | W menu Start z pustym polem wyszukiwania naciśnij **Ctrl+Shift+G**. Dodawaj aplikacje prawym przyciskiem myszy. **Ctrl+G** otwiera listę grup, **Ctrl+Tab** przełącza grupy, a **F2** zmienia nazwę wybranej grupy. Możesz utworzyć do 12 grup |
| Wybrać przyciski pod powiadomieniami | W sekcji **Szybkie akcje** wybierz maksymalnie 16 z 26 akcji. Przeciągaj przyciski, aby zmienić ich kolejność |
| Ustawić drugi ekran | W ustawieniach paska na tym ekranie włącz **Osobne widżety na tym ekranie**. Lewa część paska ma własny zestaw, kolejność i szerokość widżetów. Zastąpienie paska systemowego dotyczy tylko ekranu głównego |
| Sprawdzić przejście | W sekcji **Animacje** wybierz moduł, ustaw krzywe pojawiania się i ukrywania, po czym naciśnij **Ctrl+Enter** |
| Sprawdzić obciążenie | **O programie → Pomiar przez 15 sekund** pokazuje obciążenie procesu paska, pamięć, uchwyty i czas przygotowania interfejsu. **F1** otwiera instrukcję skrótów |

W sekcji **Powiadomienia** możesz ograniczyć banery do ekranu głównego. Włącz opcję **Okno wymaga uwagi**, aby raz pokazać nazwę aplikacji z migającą ikoną. Treść i historia wiadomości wymagają powiadomień systemu Windows.

W nowych sieciach Wi-Fi opcja **Zapamiętaj tę sieć** jest domyślnie wyłączona. Jasność wbudowanego ekranu uwzględnia poziomy dostępne dla bieżącego źródła zasilania. Na zgodnym monitorze zewnętrznym włącz **DDC/CI** dla tego ekranu w sekcji **Ogólne**. Jeśli regulacja jest niedostępna, przycisk otwiera ustawienia ekranu systemu Windows.

Nowy profil automatycznie chowa pasek. Zatrzymaj wskaźnik przy dolnej krawędzi, aby go wysunąć. Jeśli pasek Windows jest widoczny, zatrzymaj wskaźnik tuż nad nim.

W ustawieniach naciśnij **Ctrl+F** i wpisz na przykład „rozmycie”, „głośność” lub „gładzik”. Enter otworzy wybraną opcję. W sekcji **Ogólne → Szybkość przewijania** wybierz wartość od 50 do 200%. Krok regulacji głośności pozostanie bez zmian.

W sekcji **Profile wyglądu** zapisz trzy zestawy kolorów, szkła, układu i animacji. Na stronach wyglądu, profili, animacji, paska i aplikacji użyj **Ctrl+Z** i **Ctrl+Y**, aby cofnąć i ponowić do 20 zmian. Jedno przeciągnięcie suwaka to jedna zmiana. Przypięte aplikacje i ustawienia Windows pozostają na miejscu.

Przycisk **Eksportuj** tworzy plik `.data/SmoothStyle.json` obok programu. Przenieś go przed kolejnym eksportem. Aby użyć go w innej wersji, umieść go w jej folderze `.data`, kliknij **Importuj**, porównaj podglądy i wybierz **Zastosuj**. Esc anuluje podgląd. Program odrzuca pliki większe niż 32 KB i nieobsługiwane ustawienia.

Kliknij widżet prawym przyciskiem myszy, aby go ukryć. Przywrócisz go w sekcji **Ustawienia → Pasek**.

Kliknij tytuł utworu po lewej stronie, aby otworzyć odtwarzacz. Przewijanie, zmiana utworów i wybór źródła zależą od aplikacji. Kliknij utwór prawym przyciskiem i wybierz **Ukryj odtwarzacz na pasku**. Minutnik i banery pozostaną dostępne. Włącz go ponownie w sekcji **Ustawienia → Pasek → Odtwarzacz**.

Przeciągnij ikonę z siatki na obszar obok zegara, aby ją przypiąć. Gdy przeciągasz przypiętą ikonę, siatka otwiera się automatycznie. Upuść ikonę na siatce lub strzałce, aby ją ukryć. Można też kliknąć ikonę środkowym przyciskiem myszy. Smooth zapisuje wybór we własnym profilu. Aby domyślnie używać systemowej listy, wyłącz **Ustawienia → Pasek → Własny zasobnik**.

Kliknij ikonę w zasobniku, aby otworzyć aplikację lub listę urządzeń Bluetooth. Prawy przycisk otwiera menu programu. **Ctrl + kliknięcie** wykonuje dwuklik, a **Ctrl + prawy przycisk na ikonie → Zawsze klikaj dwukrotnie** zapamiętuje ten wybór dla danej ikony. **Shift + prawy przycisk na strzałce** otwiera ukryte ikony systemu Windows.

Po zastąpieniu paska systemu naciśnij **Win**, aby otworzyć lub zamknąć menu Start w Smooth. Aby wrócić do menu Windows, wyłącz opcję **Ustawienia → Start i szukanie → Otwieraj menu Start Smooth klawiszem Win**. Skróty Win+E, Win+Spacja i Alt+Tab nadal obsługuje Windows. Lista zawiera również skróty do witryn i dokumentacji. Liczba wierszy określa, ile z nich widać bez przewijania.

Przeciągaj przypięte aplikacje w menu Start, aby zmienić ich kolejność niezależnie od paska. Klawisz **Esc** anuluje przenoszenie.

Wybierz **Dostosuj pasek → Wygląd paska → Automatycznie**. Włącz co najmniej dwa widżety i przeciągnij uchwyt obok numeru. Esc anuluje przenoszenie. Wybierz i zapisz motyw w **Ustawienia → Wygląd**. Procent baterii ustaw w **Pasek → Wskaźniki**.

Najedź na ikonę uruchomionej aplikacji i przesuń wskaźnik wzdłuż paska, aby zmienić podgląd. Gdy okna nie mieszczą się w dwóch rzędach, pojawia się przewijana lista. Windows tworzy miniatury w pamięci. Smooth nie zapisuje ich na dysku.

Kliknij prawym przyciskiem myszy aplikację na pasku lub w menu Start, aby wyświetlić [listę szybkiego dostępu systemu Windows](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions). Aplikacje udostępniają własne elementy i polecenia. Możesz otworzyć folder w Eksploratorze plików, projekt w VS Code lub stronę w Vivaldi. Lista przeglądarki może się różnić od zestawu otwartych kart. Jeśli brakuje obsługiwanych wpisów, pozostają zwykłe polecenia aplikacji. Smooth pobiera listę przy otwieraniu menu i nie zapisuje własnej historii. Przewijaj kółkiem myszy, gładzikiem lub klawiszami strzałek. Funkcję możesz wyłączyć w sekcji **Ustawienia → Aplikacje → Listy szybkiego dostępu**.

Wybierz **Wygląd → Air Focus**, aby włączyć monochromatyczne szkło z narożnikami 10 DIP. Na pełnym ekranie zatrzymaj wskaźnik przy dolnej krawędzi. Linia znika przy wysuwaniu paska i powraca po ukryciu ostatniego modułu. Rozmiar okna pozostaje bez zmian. W sekcji Ogólne można osobno wyłączyć pasek w grach.

W trybie **Air Focus** moduły przez 320 ms przesuwają się w dół, zmniejszają wysokość i znikają. Środek pojawia się 70 ms przed bokami. Ukrywanie zaczyna się 450 ms po odsunięciu wskaźnika. Wróć do krawędzi, aby odwrócić ruch.

W sekcji **Ustawienia → Animacje** wybierz moduł lub wszystkie. Ustaw widoczność, efekty pojawiania się i ukrywania, czas trwania oraz opóźnienie. **Glide** wysuwa moduły, **Glass** wyostrza obraz, **Wave** odsłania moduły kolejno, a **Dock** porusza nimi razem. Przycisk **Wypróbuj** pokazuje efekt na pasku. Wyłączenie animacji usuwa też opóźnienia.

Odstępy między modułami pozostają przezroczyste. **Wygląd → Odcień modułów → Kolor okna** zmienia wyłącznie odcień szkła. Po zastąpieniu paska zadań wybierz tryb automatyczny lub kompaktowy i wyłącz autoukrywanie. Smooth sprawdza pięć punktów wzdłuż dolnej krawędzi okna zajmującego całą szerokość. Przy rozbieżnych kolorach zachowuje barwę motywu. Nie zapisuje zrzutów ekranu.

**Pasek → Położenie → Odstęp u góry i u dołu**. Przy zastąpieniu paska zadań w trybie automatycznym Smooth tymczasowo rezerwuje miejsce na równe odstępy. Przy skali 150% domyślna wysokość grup to 63 piksele, a odstęp na górze i na dole wynosi po 12 pikseli. Opcja **Windows** zachowuje systemową wysokość paska.

Dzwonek w menu Start i szybkich ustawieniach otwiera powiadomienia. Kliknij zegar, aby zobaczyć powiadomienia, jasność, głośność i skróty. Przycisk kalendarza otwiera plan dnia, minutnik i odtwarzacz.

W menu **Zasilanie** można włączać i wyłączać oszczędzanie baterii po odłączeniu zasilacza. Smooth sprawdza wynik w systemie Windows. Tymczasowe przełączanie korzysta z nieudokumentowanego interfejsu Windows 10 x64 w kompilacjach 19041–19045. Jeśli system odrzuci żądanie, można otworzyć ustawienia baterii.

Listę i banery można włączyć w sekcji **Ustawienia → Powiadomienia**. Za zgodą systemu Windows Smooth przechowuje w pamięci do 48 powiadomień. Aby usunąć jedno powiadomienie z centrum akcji systemu Windows, kliknij × na karcie, przeciągnij ją w bok myszą lub przesuń dwoma palcami w lewo albo w prawo na płytce dotykowej obsługującej przewijanie poziome. Kosz w nagłówku usuwa **wszystkie powiadomienia systemu Windows**, również te spoza listy 48 kart. Zamknięcie tymczasowego baneru ukrywa tylko ten baner. Bez dostępu dzwonek otwiera centrum akcji systemu Windows (Win+A). Standardowe powiadomienia Windows odczytuje osobny proces Smooth. Korzysta z prywatnych potoków i kończy pracę po zamknięciu paska lub wyłączeniu funkcji.

Jeśli powiadomienia brakuje również w centrum akcji (Win+A), sprawdź ustawienia nadawcy. W aplikacjach z własnymi oknami powiadomień, takich jak Telegram Desktop, wybierz powiadomienia systemu Windows, aby widzieć je na liście w Smooth.

Kliknij głośnik, aby otworzyć suwak. Z menu kontekstowego wybierz **Mikser głośności**. Shift z kółkiem zmienia głośność o 1%.

Po zastąpieniu paska zadań automatyczne ukrywanie udostępnia jego miejsce zmaksymalizowanym oknom na głównym ekranie do chwili przywrócenia paska. Animacja nie zmienia obszaru roboczego.

Aby tymczasowo zastąpić pasek Windows, umieść oba paski u dołu głównego ekranu i wyłącz automatyczne ukrywanie w Windows. Wybierz **Ustawienia → Ogólne → Windows → Zastąp**. Skrót **Ctrl+Alt+F9** przełącza tryby, a **Ctrl+Alt+F10** zamyka Smooth. Jeśli pasek Windows pozostaje ukryty, wykonaj `.\SmoothWin10.exe --restore` w tym samym folderze.

Przed przeniesieniem lub aktualizacją zamknij Smooth. Ustawienia są w folderze `.data` obok programu. Zachowaj go dla siebie.

---

Windows 10 modifications dated 27 December 2026, based on Smooth by fursonek and contributors. Distributed without warranty. The `compose`, `motion` and `shapes` crates retain their MIT or Apache-2.0 licences. Weather data by [Open-Meteo](https://open-meteo.com/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Windows is a Microsoft trademark.
