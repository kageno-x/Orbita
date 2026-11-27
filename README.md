# kbrowser

Кастомизируемый браузер на Rust (`wry` + `tao`, нативный WebView системы).

## Зависимости
- Linux (Debian/Ubuntu): `sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev`
- Windows: WebView2 (есть в Windows 10/11). macOS: ничего.
- Rust 1.80+ (`rustup`)

## Запуск
    cargo run --release
    cargo run --release -- https://rust-lang.org "rust lifetimes"
    cargo run --release -- --incognito

## Возможности
Вкладки, адресная строка с поиском, назад/вперёд/обновить, история, закладки (`Ctrl+B`/`Ctrl+H`
или `kb:bookmarks`, `kb:history`, `kb:clear-history` в адресной строке), зум, печать, DevTools,
загрузки, cookie/сессии между запусками, инкогнито, блокировка доменов,
пользовательские CSS/JS на всех сайтах, префикс-поисковики (`google кот`, `yandex погода`).

## Настройка: `~/.config/kbrowser/config.toml`
Файл создаётся при первом запуске со всеми параметрами. Тема (`[theme]`), хоткеи (`[keybindings]`),
поисковики (`[search_engines]`), `user_css`, `user_js`, `chrome_css` (CSS для интерфейса браузера),
`blocked_domains`, `user_agent`, `default_zoom` и т.д. Перезапуск браузера применяет изменения.
