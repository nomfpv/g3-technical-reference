@echo off
cd /d "%~dp0"
echo Cleaning Tauri/React scaffold out of goggles-ui ...
echo.
echo NOTE: stop Claude first (Ctrl+C), otherwise files are locked.
echo.

for %%D in (src src-tauri .vite dist) do (
  if exist "%%D" (
    move /Y "%%D" "_old-tauri\%%D" >nul 2>&1
    if exist "%%D" rmdir /s /q "%%D" 2>nul
    if exist "%%D" (echo   LOCKED: %%D) else (echo   removed: %%D)
  )
)

for %%F in (package.json package-lock.json index.html tsconfig.json vite.config.ts) do (
  if exist "%%F" (
    move /Y "%%F" "_old-tauri\" >nul 2>&1
    if exist "%%F" (echo   LOCKED: %%F) else (echo   removed: %%F)
  )
)

echo.
echo Remaining:
dir /b
echo.
echo If anything says LOCKED, close Claude and run this again.
echo.
pause
