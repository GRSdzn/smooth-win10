<p align="center"><img src="docs/images/smooth-win10.png" width="100%" alt="Smooth Win10"></p>

<p align="center"><a href="README.md">English</a> &nbsp;·&nbsp; <a href="README.ru.md">Русский</a> &nbsp;·&nbsp; <strong>Polski</strong></p>

<p align="center"><strong>Pływający pasek zadań z widokiem na tapetę pulpitu.</strong><br>
Windows 10 x64 &nbsp; · &nbsp; Rust &nbsp; · &nbsp; 0.3.0-beta.14 &nbsp; · &nbsp; <a href="LICENSE">GPL-3.0-only</a></p>

![Po lewej wykres obciążenia procesora, na środku Start i aplikacje, po prawej wskaźniki i zegar](docs/images/bar-pl.png)

Smooth Win10 to wersja [Smooth autorstwa fursonek](https://github.com/fursonek/smooth) dla Windows 10. Menu Start i aplikacje znajdują się na środku, a zegar i głośność po prawej. Nowy profil automatycznie chowa pasek. Zatrzymaj wskaźnik przy dolnej krawędzi, aby go wysunąć. Jeśli pasek Windows jest widoczny, zatrzymaj wskaźnik tuż nad nim.

**[Pobierz dla Windows 10 x64](https://github.com/GRSdzn/smooth-win10/releases/tag/win10-v0.3.0-beta.14)**

Rozpakuj **SmoothWin10-0.3.0-beta.14-x64.zip** do folderu z prawem zapisu i uruchom **SmoothWin10.exe**. Ta wersja beta nie ma podpisu cyfrowego. Zastępowanie głównego paska Windows włącza się osobno. **Ctrl+Alt+F9** przywraca pasek Windows.

## Nowości w beta.14

- Po zamknięciu ostatniego okna nieprzypiętej aplikacji jej ikona zanika w miejscu. Sąsiednie ikony i ich obszary kliknięcia przesuwają się razem z krawędziami paska.
- Podglądy okien są mniejsze i mają pojedynczą ramkę. Krótka linia wskazuje aktywne okno.
- W obsługiwanych aplikacjach okno minimalizuje się do swojej ikony i rozwija się z niej. Działa to również po kliknięciu przycisku minimalizacji na pasku tytułu.

<details>
<summary>Wcześniejsze zmiany</summary>

## Nowości w beta.13

- Przed ukryciem paska Windows Smooth sprawdza, czy należy on do systemowego Eksploratora. Na małych ekranach przy dużym skalowaniu układ dopasowuje się do dostępnego miejsca bez zmiany zapisanego powiększenia.
- Jeśli istnieje już inna kopia uszkodzonego profilu, oba pliki pozostaną bez zmian. Zachowaj je przed naprawą profilu.
- Nowy profil korzysta z języka interfejsu Windows. Dla języka polskiego i rosyjskiego dostępne są tłumaczenia, a dla pozostałych języków domyślny jest angielski. Zapisany wybór ma pierwszeństwo.

## Nowości w beta.12

- Smooth umieszcza rozpoznane menu zasobnika obok klikniętej ikony. Polecenia nadal pochodzą z aplikacji. Jeśli ikona jest jednoznaczna, zmiana licznika nieprzeczytanych wiadomości nie zakłóca kliknięcia.
- W menu Start i na pasku skróty bez listy szybkiego dostępu od razu otwierają menu w docelowym rozmiarze.

## Nowości w beta.11

- Kliknij prawym przyciskiem ikonę obok zegara lub w siatce ukrytych ikon, aby otworzyć menu danej aplikacji. Polecenia zależą od aplikacji. **Ctrl + prawy przycisk** otwiera opcje ikony w Smooth. **Shift + prawy przycisk na strzałce** pokazuje zasobnik systemu Windows.

## Nowości w beta.10

- **Start.** Przeciągnij ikonę z listy wszystkich aplikacji na wybrane miejsce lub nagłówek grupy. Pozostałe ikony się rozsuną. Przeciągaj przypięte ikony, aby zmienić ich kolejność. **Esc** anuluje przenoszenie. Ikona przeniesiona do grupy pozostaje też na liście wszystkich przypiętych aplikacji.
- **Zasobnik.** Przeciągaj ikony między siatką a zegarem. Upuść ikonę na sąsiedniej, aby zmienić kolejność. Strzałka przyjmuje ikony w obu kierunkach.
- **Zrzuty ekranu.** Jeśli klawisz Win otwiera menu Start w Smooth, skrót **Win+Shift+S** uruchamia systemowe narzędzie Wycinanie. Wybierz obszar w systemie Windows.
- **Szkło.** Rozmycie zaczyna się od pierwszej klatki. Przejście trwa do 96 ms czasu animacji. Otwarcie podmenu zachowuje rozmycie pozostałych paneli.

## Nowości w beta.9

- Kliknij prawym przyciskiem myszy moduł lub wskaźnik, by zobaczyć jego polecenia. Menu aplikacji zawiera listy szybkiego dostępu i opcje okien oraz przypinania. **Alt+Tab** obsługuje Windows.
- Kliknij zegar prawym przyciskiem myszy i wybierz **Edytuj szybkie akcje**. Wybierz do 16 z 26 akcji. Przeciągaj kafelki, usuwaj je przyciskiem − i dodawaj przyciskiem +. Kliknij kafelek, aby go zastąpić. Koło zębate oznacza przejście do ustawień systemu Windows.
- W sekcji **Wygląd → Menu i ustawienia** dopasuj tło do paska, wybierz własne parametry lub użyj jednolitego tła. Przy mocnym rozmyciu Smooth zwiększa krycie, aby szczegóły w tle były mniej widoczne.

## Nowości w beta.8

- Kliknij ikonę sieci, aby wyświetlić profile VPN systemu Windows i sieci Wi-Fi. Logowanie obsługuje system Windows. Kliknij prawym przyciskiem i wybierz **Szybkie ustawienia**.
- Gdy Smooth zastępuje pasek zadań i automatycznie się ukrywa, dwa okna przyciągnięte do lewej i prawej krawędzi sięgają do dołu ekranu.

## Nowości w beta.7

Gdy klikniesz ikonę, aby zminimalizować lub przywrócić okno, Smooth przekazuje systemowi Windows bieżące współrzędne ikony na żądanie. System wyświetla jedną animację, nawet jeśli pasek wciąż się wysuwa. Nowe aplikacje otwierają się w zwykły sposób. Funkcję można wyłączyć w sekcji **Ustawienia → Animacje → Aplikacje → Otwieranie z paska**.

## Nowości w beta.5

Zasobnik rozpoznaje szybkie podwójne kliknięcie nawet przy wolnej odpowiedzi Eksploratora. Ikony pozostają na swoich miejscach podczas przytrzymywania i przeciągania. Skróty do różnych profili zachowują oryginalne parametry. Gdy pasek jest ukryty, minutnik może czekać na alarm bez odświeżania co sekundę.

</details>

## Uruchamianie i przywracanie

W **Ustawienia → Ogólne → Windows** są dwa niezależne przełączniki. W nowym profilu oba są wyłączone.

- **Zastępuj pasek zadań po uruchomieniu** działa przy ręcznym uruchomieniu i logowaniu. Użyj `--try`, aby uruchomić podgląd, lub `--replace`, aby zastąpić pasek na czas jednej sesji.
- **Uruchamiaj razem z Windows** dodaje tę kopię do autostartu bieżącego użytkownika. Wyłącz opcję przed przeniesieniem lub usunięciem folderu. Windows ustala moment uruchomienia i może wyłączyć wpis w Menedżerze zadań.

Smooth ukrywa główny pasek Windows po wyświetleniu pierwszej klatki i sprawdzeniu procesu odzyskiwania. Po restarcie Eksploratora czeka do 15 sekund na nowy pasek. Jeśli się nie uda, wybierz **Zastąp**, gdy Eksplorator będzie gotowy. Po ukryciu zegara lub aplikacji kliknij inny moduł prawym przyciskiem, aby otworzyć Start lub zasobnik.

### Nowości w beta.3

Podczas przewijania listy okien i siatki przypiętych aplikacji Smooth odświeża tylko widoczne wiersze. Jeśli przed zamknięciem grupy pojawi się w niej nowe okno, panel anuluje polecenie. Gdy aplikacja zmieni treść powiadomienia, baner zachowa swoje miejsce w kolejce.

### Funkcje dostępne od beta.2

| Cel | Jak to zrobić |
| --- | --- |
| Utworzyć grupę aplikacji | W menu Start z pustym polem wyszukiwania naciśnij **Ctrl+Shift+G**. Dodawaj aplikacje prawym przyciskiem myszy. **Ctrl+G** otwiera listę grup, **Ctrl+Tab** przełącza grupy, a **F2** zmienia nazwę wybranej grupy. Możesz utworzyć do 12 grup |
| Wybrać przyciski pod powiadomieniami | W sekcji [**Szybkie akcje**](docs/images/actions-pl.png) wybierz maksymalnie 16 z 26 akcji. Przeciągaj przyciski, aby zmienić ich kolejność |
| Ustawić drugi ekran | W ustawieniach paska na tym ekranie włącz **Osobne widżety na tym ekranie**. Lewa część paska ma własny zestaw, kolejność i szerokość widżetów. Zastąpienie paska systemowego dotyczy tylko ekranu głównego |
| Sprawdzić przejście | W sekcji **Animacje** wybierz moduł, ustaw krzywe pojawiania się i ukrywania, po czym naciśnij **Ctrl+Enter** |
| Sprawdzić obciążenie | **O programie → Pomiar przez 15 sekund** pokazuje obciążenie procesu paska, pamięć, uchwyty i czas przygotowania interfejsu. **F1** otwiera instrukcję skrótów |

W sekcji **Powiadomienia** możesz ograniczyć banery do ekranu głównego. Włącz opcję **Okno wymaga uwagi**, aby raz pokazać nazwę aplikacji z migającą ikoną. Treść i historia wiadomości wymagają powiadomień systemu Windows.

W nowych sieciach Wi-Fi opcja **Zapamiętaj tę sieć** jest domyślnie wyłączona. Jasność wbudowanego ekranu uwzględnia poziomy dostępne dla bieżącego źródła zasilania. Na zgodnym monitorze zewnętrznym włącz **DDC/CI** dla tego ekranu w sekcji **Ogólne**. Jeśli regulacja jest niedostępna, przycisk otwiera ustawienia ekranu systemu Windows.

## Dopasuj pasek do swoich potrzeb

W ustawieniach naciśnij **Ctrl+F** i wpisz na przykład „rozmycie”, „głośność” lub „gładzik”. Enter otworzy wybraną opcję. W sekcji **Ogólne → Szybkość przewijania** wybierz wartość od 50 do 200%. Krok regulacji głośności pozostanie bez zmian.

W sekcji **Profile wyglądu** zapisz trzy zestawy kolorów, szkła, układu i animacji. Na stronach wyglądu, profili, animacji, paska i aplikacji użyj **Ctrl+Z** i **Ctrl+Y**, aby cofnąć i ponowić do 20 zmian. Jedno przeciągnięcie suwaka to jedna zmiana. Przypięte aplikacje i ustawienia Windows pozostają na miejscu.

![Profile wyglądu z podglądem Air Focus i Dock](docs/images/beta-profiles-pl.png)

Przycisk **Eksportuj** tworzy plik `.data/SmoothStyle.json` obok programu. Przenieś go przed kolejnym eksportem. Aby użyć go w innej wersji, umieść go w jej folderze `.data`, kliknij **Importuj**, porównaj podglądy i wybierz **Zastosuj**. Esc anuluje podgląd. Program odrzuca pliki większe niż 32 KB i nieobsługiwane ustawienia.

**Trzy gotowe warianty**

- [Air Focus](crates/core/styles/air-focus/SmoothStyle.json) ma ciemne szkło i wskaźnik procesora po lewej. Boczne moduły pojawiają się 70 ms po środkowym.
- [Pearl Dock](crates/core/styles/pearl-dock/SmoothStyle.json) to jasny dok z większymi ikonami bez wskaźnika procesora. Moduły poruszają się razem.
- [Graphite](crates/core/styles/graphite/SmoothStyle.json) to zwarty pasek bez rozmycia, animacji i przewijania tytułów.

Zapisz obecny wygląd w wolnym profilu. Skopiuj jeden plik `SmoothStyle.json` do folderu `.data` obok programu i wybierz **Profile wyglądu → Importuj**. Wszystkie przykłady ukrywają odtwarzacz i zachowują moduł powiadomień. Aby cofnąć zmianę, naciśnij **Ctrl+Z** lub przywróć zapisany profil.

| W menu Start | Działanie |
| --- | --- |
| **Ctrl+L** przy pustym polu wyszukiwania | Przejdź do wybranej litery |
| **Ctrl+F** | Ustaw fokus w polu wyszukiwania |
| **Page Up / Page Down** | Przewijaj listę aplikacji lub wyniki |
| **Ctrl+strzałka** po wybraniu przypiętej aplikacji | Zmień jej pozycję |

W sekcji **Animacje** wybierz moduł. Osobno ustaw czas pojawiania się i znikania od 80 do 650 ms oraz dodatkowe opóźnienie od 0 do 500 ms. Strzałki zmieniają czas o 10 ms, a z klawiszem Shift o 1 ms. Oś czasu pokazuje kolejność animacji. Można też ustawić szerokość strefy przy krawędzi i czas oczekiwania na reakcję.

## Widoczna dolna krawędź okna i układ widżetów

1. Aby pasek pozostał widoczny, kliknij go prawym przyciskiem i wybierz **Dostosuj pasek → Chowaj automatycznie → Nigdy**. Tryb **Automatycznie** odsłania dół zmaksymalizowanego okna. Wybierz **Zawsze**, aby ponownie włączyć ukrywanie.
2. Włącz widżety i przeciągnij kropki obok numeru, aby zmienić kolejność. Podgląd aktualizuje się w trakcie przesuwania. Puść przycisk, aby zapisać układ, lub naciśnij **Esc**, aby anulować. Strzałki działają również z klawiaturą.
3. Wybierz **Na górę**, aby nadać priorytet ukrytemu widżetowi, lub włącz **Wąskie widżety**. Kliknij widżet, aby zobaczyć szczegóły. Gdy tryb wąski zwolni miejsce, obok przełącznika zobaczysz prognozę. Zapis „→ 5/6” oznacza, że zmieści się pięć z sześciu widżetów.

Tryb **Pływający** zachowuje odstęp nawet wtedy, gdy pasek zasłania część okna. W trybie kompaktowym pasek pozostaje przy krawędzi. Ustawienia można przewijać dwoma palcami lub przeciągając suwak po prawej stronie.

![Podgląd paska z ustawieniami odstępu i kolejności widżetów](docs/images/editor-pl.png)

## Motywy, rozmycie i wskaźniki

W sekcji **Ustawienia → Wygląd** wybierz motyw, a następnie ustaw tło, akcent, krycie, domieszkę koloru i obrys. **Mój motyw → Zapisz motyw** zachowuje jeden własny wariant. Po wypróbowaniu innego motywu kliknij **Zastosuj**, aby wrócić do zapisanego.

**Rozmycie** obejmuje grupy i menu. Pomiędzy nimi widać rzeczywiste tło. W Windows 10 dodatkowe okno pod grupami nie przejmuje fokusu ani kliknięć. Jeśli system odrzuci efekt, pozostanie półprzezroczyste tło. Wyłączenie przezroczystości w systemie daje nieprzezroczyste powierzchnie.

Odstępy między modułami pozostają przezroczyste. **Wygląd → Odcień modułów → Kolor okna** zmienia wyłącznie odcień szkła. Po zastąpieniu paska zadań wybierz tryb automatyczny lub kompaktowy i wyłącz autoukrywanie. Smooth sprawdza pięć punktów wzdłuż dolnej krawędzi okna zajmującego całą szerokość. Przy rozbieżnych kolorach zachowuje barwę motywu. Nie zapisuje zrzutów ekranu.

### Air Focus

Wybierz **Wygląd → Air Focus**, aby włączyć monochromatyczne szkło z narożnikami 10 DIP. Na pełnym ekranie zatrzymaj wskaźnik przy dolnej krawędzi. Linia znika przy wysuwaniu paska i powraca po ukryciu ostatniego modułu. Rozmiar okna pozostaje bez zmian. W sekcji Ogólne można osobno wyłączyć pasek w grach.

W trybie **Air Focus** moduły przez 320 ms przesuwają się w dół, zmniejszają wysokość i znikają. Środek pojawia się 70 ms przed bokami. Ukrywanie zaczyna się 450 ms po odsunięciu wskaźnika. Wróć do krawędzi, aby odwrócić ruch.

W sekcji **Ustawienia → Animacje** wybierz moduł lub wszystkie. Ustaw widoczność, efekty pojawiania się i ukrywania, czas trwania oraz opóźnienie. **Glide** wysuwa moduły, **Glass** wyostrza obraz, **Wave** odsłania moduły kolejno, a **Dock** porusza nimi razem. Przycisk **Wypróbuj** pokazuje efekt na pasku. Wyłączenie animacji usuwa też opóźnienia.

![Animacje poszczególnych modułów](docs/images/beta-motion-pl.png)

- **Pasek → Położenie → Odstęp u góry i u dołu**. Przy zastąpieniu paska zadań w trybie automatycznym Smooth tymczasowo rezerwuje miejsce na równe odstępy. Przy skali 150% domyślna wysokość grup to 63 piksele, a odstęp na górze i na dole wynosi po 12 pikseli. Opcja **Windows** zachowuje systemową wysokość paska.
- Listę w menu Start można przewijać gestem na płytce dotykowej lub paskiem przewijania. Kliknięcie wskaźnika języka przełącza układ klawiatury za pomocą Win+Spacja.
- Dzwonek w menu Start i szybkich ustawieniach otwiera powiadomienia. Kliknij zegar, aby zobaczyć powiadomienia, jasność, głośność i skróty. Przycisk kalendarza otwiera plan dnia, minutnik i odtwarzacz.
- W menu **Zasilanie** można włączać i wyłączać oszczędzanie baterii po odłączeniu zasilacza. Smooth sprawdza wynik w systemie Windows. Tymczasowe przełączanie korzysta z nieudokumentowanego interfejsu Windows 10 x64 w kompilacjach 19041–19045. Jeśli system odrzuci żądanie, można otworzyć ustawienia baterii.
- Listę i banery można włączyć w sekcji **Ustawienia → Powiadomienia**. Za zgodą systemu Windows Smooth przechowuje w pamięci do 48 powiadomień. Aby usunąć jedno powiadomienie z centrum akcji systemu Windows, kliknij × na karcie, przeciągnij ją w bok myszą lub przesuń dwoma palcami w lewo albo w prawo na płytce dotykowej obsługującej przewijanie poziome. Kosz w nagłówku usuwa **wszystkie powiadomienia systemu Windows**, również te spoza listy 48 kart. Zamknięcie tymczasowego baneru ukrywa tylko ten baner. Bez dostępu dzwonek otwiera centrum akcji systemu Windows (Win+A). Standardowe powiadomienia Windows odczytuje osobny proces Smooth. Korzysta z prywatnych potoków i kończy pracę po zamknięciu paska lub wyłączeniu funkcji.
- Jeśli powiadomienia brakuje również w centrum akcji (Win+A), sprawdź ustawienia nadawcy. W aplikacjach z własnymi oknami powiadomień, takich jak Telegram Desktop, wybierz powiadomienia systemu Windows, aby widzieć je na liście w Smooth.
- W **Pasek → Wskaźniki → Procent baterii** wybierz liczbę w ikonie, obok ikony lub jej ukrycie.
- W sekcji **Animacje** powiększenie i unoszenie ikon ustawia się osobno.

![Wybór motywu i ustawienia szkła w trybie ciemnym](docs/images/glass-pl.png)

## Podgląd okien i listy szybkiego dostępu

Najedź na ikonę uruchomionej aplikacji i przesuń wskaźnik wzdłuż paska, aby zmienić podgląd. Gdy okna nie mieszczą się w dwóch rzędach, pojawia się przewijana lista. Windows tworzy miniatury w pamięci. Smooth nie zapisuje ich na dysku.

<p align="center"><img width="74%" src="docs/images/window-previews.png" alt="Dwa testowe okna w poprzedniej wersji podglądu"></p>
<p align="center"><em>Podgląd na żywo z wcześniejszej wersji. W beta.2 obraz okna ma niewielki margines wewnątrz karty.</em></p>

Kliknij prawym przyciskiem myszy aplikację na pasku lub w menu Start, aby wyświetlić [listę szybkiego dostępu systemu Windows](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions). Aplikacje udostępniają własne elementy i polecenia. Możesz otworzyć folder w Eksploratorze plików, projekt w VS Code lub stronę w Vivaldi. Lista przeglądarki może się różnić od zestawu otwartych kart. Jeśli brakuje obsługiwanych wpisów, pozostają zwykłe polecenia aplikacji.

Smooth pobiera listę przy otwieraniu menu i nie zapisuje własnej historii. Przewijaj kółkiem myszy, gładzikiem lub klawiszami strzałek. Funkcję możesz wyłączyć w sekcji **Ustawienia → Aplikacje → Listy szybkiego dostępu**.

## Start na środku, szybkie ustawienia po prawej

<p align="center"><img width="59%" src="docs/images/start-pl.png" alt="Ciemne menu Start z wyszukiwaniem lokalnym, przypiętymi programami i listą aplikacji"> <img width="40%" src="docs/images/quick-pl.png" alt="Jasny panel szybkich ustawień z regulacją jasności i głośności"></p>

- **Start.** Przypnij aplikacje, wybierz od czterech do sześciu kolumn i wyłącz wyniki z internetu. Podczas wyszukiwania menu zmienia rozmiar i pozostaje na środku.
- Po zastąpieniu paska systemu naciśnij **Win**, aby otworzyć lub zamknąć menu Start w Smooth. Aby wrócić do menu Windows, wyłącz opcję **Ustawienia → Start i szukanie → Otwieraj menu Start Smooth klawiszem Win**. Skróty Win+E, Win+Spacja i Alt+Tab nadal obsługuje Windows. Lista zawiera również skróty do witryn i dokumentacji. Liczba wierszy określa, ile z nich widać bez przewijania.
- **Głośność.** Kliknij głośnik, aby otworzyć suwak. Przewiń kółkiem, z Shift co 1%. Kliknięcie kółkiem wycisza lub włącza dźwięk. Z menu kontekstowego wybierz **Mikser głośności**.
- Przeciągaj przypięte aplikacje w menu Start, aby zmienić ich kolejność niezależnie od paska. Klawisz **Esc** anuluje przenoszenie.
- Kliknij widżet prawym przyciskiem myszy, aby go ukryć. Przywrócisz go w sekcji **Ustawienia → Pasek**.
- Kliknij tytuł utworu po lewej stronie, aby otworzyć odtwarzacz. Przewijanie, zmiana utworów i wybór źródła zależą od aplikacji. Kliknij utwór prawym przyciskiem i wybierz **Ukryj odtwarzacz na pasku**. Minutnik i banery pozostaną dostępne. Włącz go ponownie w sekcji **Ustawienia → Pasek → Odtwarzacz**.
- Przeciągnij ikonę z siatki na obszar obok zegara, aby ją przypiąć. Gdy przeciągasz przypiętą ikonę, siatka otwiera się automatycznie. Upuść ikonę na siatce lub strzałce, aby ją ukryć. Można też kliknąć ikonę środkowym przyciskiem myszy. Smooth zapisuje wybór we własnym profilu. Aby domyślnie używać systemowej listy, wyłącz **Ustawienia → Pasek → Własny zasobnik**.
- Kliknij ikonę w zasobniku, aby otworzyć aplikację lub listę urządzeń Bluetooth. Prawy przycisk otwiera menu programu. **Ctrl + kliknięcie** wykonuje dwuklik, a **Ctrl + prawy przycisk na ikonie → Zawsze klikaj dwukrotnie** zapamiętuje ten wybór dla danej ikony. **Shift + prawy przycisk na strzałce** otwiera ukryte ikony systemu Windows.

- **Ukrywanie.** W sekcji Pasek wybierz „Gdy przeszkadza” lub „Zawsze”. Zatrzymaj wskaźnik przy krawędzi obszaru roboczego. Po zastąpieniu paska zadań automatyczne ukrywanie udostępnia jego miejsce zmaksymalizowanym oknom na głównym ekranie do chwili przywrócenia paska. Animacja nie zmienia obszaru roboczego.
- **Animacje.** Zdecyduj, jak ikony reagują na najechanie kursorem i kliknięcie. Sam pasek pozostaje na miejscu.

<p align="center"><img width="340" src="docs/images/volume-pl.png" alt="Regulacja głośności jednym kliknięciem"></p>


_Zrzuty ekranu powstały w aplikacji z użyciem danych przykładowych._

## Uruchomienie obok paska Windows

Do kompilacji potrzebujesz 64-bitowego systemu Windows, [języka Rust](https://rustup.rs/) z zestawem narzędzi MSVC, Visual Studio Build Tools z obsługą C++ i Windows SDK. W głównym katalogu repozytorium wykonaj poniższe polecenia.

```powershell
cargo build --release --locked -p smooth-shell
.\target\release\smooth.exe --try
```

Jeśli masz już przenośną wersję ZIP, rozpakuj ją do folderu z prawem zapisu i uruchom **SmoothWin10.exe**. Nowy profil uruchamia się w trybie podglądu. Ustawienia znajdują się w folderze `.data` obok pliku wykonywalnego. Zamknij Smooth przed przeniesieniem folderu.

Nowy profil korzysta z języka interfejsu Windows. Dla języka polskiego i rosyjskiego dostępne są tłumaczenia, a dla pozostałych języków domyślny jest angielski. Zapisany wybór ma pierwszeństwo. Język zmienisz w sekcji **Ustawienia → Ogólne → Język**.

## Zastępowanie głównego paska Windows

Umieść oba paski u dołu głównego ekranu i wyłącz automatyczne ukrywanie w Windows. Smooth ma własne ustawienie. Wybierz **Ustawienia → Ogólne → Windows → Zastąp**. Poniższe skróty działają do końca sesji.

| Skrót | Działanie |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F9</kbd> | Przywróć pasek Windows lub ponownie włącz zastępowanie |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F10</kbd> | Zamknij Smooth i przywróć pasek Windows |

Jeśli po zamknięciu programu pasek Windows pozostaje ukryty, wykonaj `.\SmoothWin10.exe --restore` w folderze uruchomionej kopii. W przypadku kompilacji ze źródeł wykonaj `.\target\release\smooth.exe --restore` w głównym katalogu repozytorium.

## Zakres testów

Aplikację sprawdzono w Windows 10 Pro 21H2 x64, kompilacja 19044, w rozdzielczości 2560 × 1600 przy skali 150%. Zastępowanie działa tylko na głównym ekranie. Skróty Win+E, Win+Spacja i Alt+Tab nadal obsługuje Windows. Wybudzanie ze snu, gry w trybie pełnoekranowym i monitory z różnymi skalami wymagają dalszych testów.

[Kompilacja i testy](CONTRIBUTING.md) · [Zmiany](CHANGELOG.md) · [Przywracanie paska](PORTABLE.md)

## Autorzy i licencja

To niezależny fork [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0). Autorami oryginału są **fursonek i pozostali współtwórcy Smooth**. Zmiany dla Windows 10 z 27–29 grudnia 2026 r. udostępniono na licencji [GPL-3.0-only](LICENSE), bez gwarancji. Biblioteki `compose`, `motion` i `shapes` zachowują licencje MIT lub Apache-2.0 do wyboru.

Dane pogodowe dostarcza [Open-Meteo](https://open-meteo.com/) na licencji [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Windows jest znakiem towarowym firmy Microsoft. Projekt nie jest powiązany z firmą Microsoft.
