@echo off
chcp 65001 >nul
rem Max EFI — Windows'da yiğiş. Ikki marta bosing.
cd /d "%~dp0"
set NEED=0
where cargo >nul 2>nul || (echo Rust örnatilmoqda... & winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements & set NEED=1)
where npm >nul 2>nul || (echo Node.js örnatilmoqda... & winget install -e --id OpenJS.NodeJS.LTS --accept-source-agreements --accept-package-agreements & set NEED=1)
set VSW="%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
set HASVC=
if exist %VSW% for /f "usebackq delims=" %%i in (`%VSW% -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set HASVC=1
if not defined HASVC (
  echo C++ Build Tools örnatilmoqda ^(bir marta, 10-15 daqiqa^)...
  winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements --accept-package-agreements --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  set NEED=1
)
if "%NEED%"=="1" (
  echo.
  echo Kerakli dasturlar örnatildi. Şu oynani yoping va Build-Windows.bat ni yana bir marta işga tuşiring.
  pause
  exit /b
)
if not exist node_modules call npm install
call npx tauri build --bundles nsis
if errorlevel 1 (echo. & echo Yiğiş xato bilan tugadi - yuqoridagi yozuvlarga qarang. & pause & exit /b 1)
for /f "usebackq delims=" %%d in (`powershell -NoProfile -Command "[Environment]::GetFolderPath('Desktop')"`) do set DESK=%%d
for /f "delims=" %%f in ('dir /b /o:d target\release\bundle\nsis\*.exe') do set OUT=%%f
copy /y "target\release\bundle\nsis\%OUT%" "%DESK%\" >nul
echo.
echo Tayyor: Ish stolida %OUT%
start "" "%DESK%\%OUT%"
pause
