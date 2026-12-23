@echo off
setlocal
title HEINJI
cd /d "%~dp0"
set "URL=http://localhost:7878"
set "PORT=7878"

rem Already running? Just open it.
curl -s -o nul --max-time 2 %URL% && (
  start "" %URL%
  exit /b 0
)

where cargo >nul 2>nul || (
  echo Rust isn't installed. Get it from https://rustup.rs and run this again.
  pause
  exit /b 1
)

echo Preparing HEINJI. The first run can take a minute.
cargo build --release --quiet || (
  echo.
  echo The build failed. The error is shown above.
  pause
  exit /b 1
)

rem Open the browser once the server has had a moment to start.
start "" /b cmd /c "ping -n 2 127.0.0.1 >nul & start %URL%"
echo Close this window to stop HEINJI.
target\release\heinji.exe
echo.
echo HEINJI has stopped.
pause
