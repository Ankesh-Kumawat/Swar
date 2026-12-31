@echo off
echo Stopping any running Swar / Rust UI Demo instances...
taskkill /F /IM swar.exe >nul 2>&1
taskkill /F /IM rust_ui_demo.exe >nul 2>&1

if "%~1"=="" (
    echo Building and starting Swar...
    cargo run
) else (
    echo Building and starting %~1...
    cargo run --bin %~1
)
