<p align="center"><img src="docs/images/smooth-win10.png" width="100%" alt="Smooth Win10"></p>

<p align="center"><a href="README.md">English</a> &nbsp;·&nbsp; <a href="README.ru.md">Русский</a> &nbsp;·&nbsp; <strong>Polski</strong></p>

<p align="center"><strong>Pływający pasek zadań z widokiem na tapetę pulpitu.</strong><br>
Windows 10 x64 &nbsp; · &nbsp; Rust &nbsp; · &nbsp; 0.2.0-alpha.1 &nbsp; · &nbsp; <a href="LICENSE">GPL-3.0-only</a></p>

![Po lewej wykres obciążenia procesora, na środku Start i aplikacje, po prawej wskaźniki i zegar](docs/images/bar-pl.png)

Smooth Win10 to wersja [Smooth autorstwa fursonek](https://github.com/fursonek/smooth) dla Windows 10. Menu Start i aplikacje znajdują się na środku ekranu. W przerwach między grupami widać tapetę. Gdy zmaksymalizujesz okno, pasek może dopasować wysokość do miejsca zarezerwowanego przez Windows.

## Start na środku, szybkie ustawienia po prawej

<p align="center"><img width="59%" src="docs/images/start-pl.png" alt="Ciemne menu Start z wyszukiwaniem lokalnym, przypiętymi programami i listą aplikacji"> <img width="40%" src="docs/images/quick-pl.png" alt="Jasny panel szybkich ustawień z regulacją jasności i głośności"></p>

- **Start.** Przypnij aplikacje, wybierz od czterech do sześciu kolumn i wyłącz wyniki z internetu. Podczas wyszukiwania menu zmienia rozmiar i pozostaje na środku.
- **Głośność.** Kliknij głośnik, aby otworzyć suwak. Przewiń kółkiem, z Shift co 1%. Kliknięcie kółkiem wycisza lub włącza dźwięk. Prawy przycisk otwiera mikser.
- **Ukrywanie.** W sekcji Pasek wybierz „Gdy przeszkadza” lub „Zawsze”. Zatrzymaj wskaźnik przy krawędzi obszaru roboczego. Windows może zachować miejsce na własny pasek.
- **Animacje.** Zdecyduj, jak ikony reagują na najechanie kursorem i kliknięcie. Sam pasek pozostaje na miejscu.

<p align="center"><img width="340" src="docs/images/volume-pl.png" alt="Regulacja głośności jednym kliknięciem"></p>

<details>
<summary><strong>Zobacz ustawienia animacji</strong></summary>

Otwórz **Ustawienia → Animacje** i kliknij **Wypróbuj**, by zobaczyć efekt na ikonie Start. Możesz zmienić prędkość, wyłączyć odbijanie ikon lub wyłączyć wszystkie animacje.

![Ustawienia animacji z wyborem reakcji na kliknięcie i przyciskiem podglądu](docs/images/motion-pl.png)

</details>

_Zrzuty ekranu powstały w aplikacji z użyciem danych przykładowych. Po uruchomieniu za paskiem widać Twój pulpit._

## Uruchomienie obok paska Windows

Do kompilacji potrzebujesz 64-bitowego systemu Windows, [języka Rust](https://rustup.rs/) z zestawem narzędzi MSVC, Visual Studio Build Tools z obsługą C++ i Windows SDK. W głównym katalogu repozytorium wykonaj poniższe polecenia.

```powershell
cargo build --release --locked -p smooth-shell
.\target\release\smooth.exe --try
```

Jeśli masz już przenośną wersję ZIP, rozpakuj ją do folderu z prawem zapisu i uruchom **SmoothWin10.exe**. W obu przypadkach program otwiera się w trybie podglądu. Ustawienia znajdują się w folderze `.data` obok pliku wykonywalnego. Zamknij Smooth przed przeniesieniem folderu.

Przy pierwszym uruchomieniu interfejs jest po rosyjsku. Kliknij pasek prawym przyciskiem myszy, otwórz **Настройки → Общие → Язык** i wybierz **Polski**. Język możesz później zmienić w **Ustawienia → Ogólne → Język**.

## Tymczasowe zastąpienie paska Windows

Umieść oba paski u dołu głównego ekranu i wyłącz automatyczne ukrywanie w Windows. Smooth ma własne ustawienie. Wybierz **Ustawienia → Ogólne → Windows → Zastąp**. Poniższe skróty działają do końca sesji.

| Skrót | Działanie |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F9</kbd> | Przywróć pasek Windows lub ponownie włącz zastępowanie |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>F10</kbd> | Zamknij Smooth i przywróć pasek Windows |

Jeśli po zamknięciu programu pasek Windows pozostaje ukryty, wykonaj `.\SmoothWin10.exe --restore` w folderze uruchomionej kopii. W przypadku kompilacji ze źródeł wykonaj `.\target\release\smooth.exe --restore` w głównym katalogu repozytorium.

## Zakres testów

Aplikację sprawdzono w Windows 10 Pro 21H2 x64, kompilacja 19044, w rozdzielczości 2560 × 1600 przy skali 150%. Zastępowanie działa tylko na głównym ekranie. Klawisz Win i skrót Alt+Tab nadal obsługuje Windows. Wybudzanie ze snu, gry w trybie pełnoekranowym i monitory z różnymi skalami wymagają dalszych testów.

[Kompilacja i testy](CONTRIBUTING.md) · [Zmiany](CHANGELOG.md) · [Przywracanie paska](PORTABLE.md)

## Autorzy i licencja

To niezależny fork [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0). Autorami oryginału są **fursonek i pozostali współtwórcy Smooth**. Zmiany dla Windows 10 z 27 grudnia 2026 r. udostępniono na licencji [GPL-3.0-only](LICENSE), bez gwarancji. Biblioteki `compose`, `motion` i `shapes` zachowują licencje MIT lub Apache-2.0 do wyboru.

Dane pogodowe dostarcza [Open-Meteo](https://open-meteo.com/) na licencji [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Windows jest znakiem towarowym firmy Microsoft. Projekt nie jest powiązany z firmą Microsoft.
