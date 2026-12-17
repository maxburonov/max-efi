@echo off
chcp 65001 >nul
rem Max EFI — Windows'da yiğiş. Ikki marta bosing.
cd /d "%~dp0"
set NEED=0
where cargo >nul 2>nul || (echo Rust örnatilmoqda... & winget install -e --id Rustlang.Rustup --accept-source-agreements --accept-package-agreements & set NEED=1)
where npm >nul 2>nul || (echo Node.js örnatilmoqda... & winget install -e --id OpenJS.NodeJS.LTS --accept-source-agreements --accept-package-agreements & set NEED=1)
if not exist "%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" (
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
for %%f in (target\release\bundle\nsis\*.exe) do copy /y "%%f" "%USERPROFILE%\Desktop\" >nul & set OUT=%%~nxf
echo.
echo Tayyor: Ish stolida %OUT%
start "" "%USERPROFILE%\Desktop\%OUT%"
pause
