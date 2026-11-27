@echo off
where cargo >nul 2>nul || (echo Установите Rust: https://rustup.rs и Visual Studio Build Tools ^(C++^) & pause & exit /b 1)
cargo build --release || (pause & exit /b 1)
echo.
echo Готово: target\release\kbrowser.exe
pause
