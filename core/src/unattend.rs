//! Generated Windows files: unattend.xml (OOBE skip, local account, locale),
//! SetupComplete.cmd (debloat/telemetry), startnet.cmd (WinPE stage 2: bcdboot + drivers).

use crate::windows::WinInstallOptions;

fn x(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

pub fn generate(o: &WinInstallOptions, oem_key: Option<String>, ui_lang: &str) -> String {
    let kbd = if o.keyboard_layouts.is_empty() { "0409:00000409".to_string() } else { o.keyboard_layouts.join(";") };
    let key = oem_key.map(|k| format!("<ProductKey>{}</ProductKey>", x(&k))).unwrap_or_default();
    let account = if o.local_account {
        format!(r#"
      <UserAccounts>
        <LocalAccounts>
          <LocalAccount wcm:action="add">
            <Name>{u}</Name>
            <Group>Administrators</Group>
            <DisplayName>{u}</DisplayName>
            <Password><Value></Value><PlainText>true</PlainText></Password>
          </LocalAccount>
        </LocalAccounts>
      </UserAccounts>
      <AutoLogon>
        <Enabled>true</Enabled>
        <Username>{u}</Username>
        <LogonCount>1</LogonCount>
        <Password><Value></Value><PlainText>true</PlainText></Password>
      </AutoLogon>"#, u = x(&o.user_name))
    } else { String::new() };

    format!(r#"<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
  <!-- Max Boot: generated -->
  <settings pass="specialize">
    <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <ComputerName>{comp}</ComputerName>
      <TimeZone>{tz}</TimeZone>
      {key}
    </component>
    <component name="Microsoft-Windows-Deployment" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <RunSynchronous>
        <RunSynchronousCommand wcm:action="add"><Order>1</Order><Path>reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v BypassNRO /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add"><Order>2</Order><Path>reg add HKLM\SYSTEM\Setup\MoSetup /v AllowUpgradesWithUnsupportedTPMOrCPU /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add"><Order>3</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassTPMCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add"><Order>4</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassSecureBootCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
        <RunSynchronousCommand wcm:action="add"><Order>5</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassRAMCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand>
      </RunSynchronous>
    </component>
  </settings>
  <settings pass="oobeSystem">
    <component name="Microsoft-Windows-International-Core" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <InputLocale>{kbd}</InputLocale>
      <SystemLocale>{loc}</SystemLocale>
      <UILanguage>{ui}</UILanguage>
      <UILanguageFallback>en-US</UILanguageFallback>
      <UserLocale>{loc}</UserLocale>
    </component>
    <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS">
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>
        <HideOnlineAccountScreens>{local}</HideOnlineAccountScreens>
        <HideWirelessSetupInOOBE>false</HideWirelessSetupInOOBE>
        <ProtectYourPC>3</ProtectYourPC>
        <SkipMachineOOBE>true</SkipMachineOOBE>
        <SkipUserOOBE>true</SkipUserOOBE>
      </OOBE>{account}
      <FirstLogonCommands>
        <SynchronousCommand wcm:action="add"><Order>1</Order><CommandLine>cmd /c C:\Windows\Setup\Scripts\SetupComplete.cmd</CommandLine><Description>Max Boot post-install</Description></SynchronousCommand>
      </FirstLogonCommands>
    </component>
  </settings>
</unattend>
"#, comp = x(&o.computer_name), tz = x(&o.timezone), key = key, kbd = x(&kbd), loc = x(&o.locale), ui = x(ui_lang), local = o.local_account, account = account)
}

pub fn setup_complete(o: &WinInstallOptions) -> String {
    let mut s = String::from("@echo off\r\nrem Max Boot post-install\r\n");
    s.push_str("if exist C:\\Drivers pnputil /add-driver C:\\Drivers\\*.inf /subdirs /install\r\n");
    if o.minimal_telemetry {
        s.push_str("reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection /v AllowTelemetry /t REG_DWORD /d 0 /f\r\n");
        s.push_str("reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\OneDrive /v DisableFileSyncNGSC /t REG_DWORD /d 1 /f\r\n");
        s.push_str("reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent /v DisableWindowsConsumerFeatures /t REG_DWORD /d 1 /f\r\n");
        s.push_str("reg add HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager /v SubscribedContent-338388Enabled /t REG_DWORD /d 0 /f\r\n");
        s.push_str("reg add HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager /v SilentInstalledAppsEnabled /t REG_DWORD /d 0 /f\r\n");
        s.push_str("sc config DiagTrack start= disabled\r\n");
    }
    if o.debloat {
        for app in ["Microsoft.BingNews", "Microsoft.BingWeather", "Microsoft.GamingApp", "Microsoft.GetHelp", "Microsoft.Getstarted", "Microsoft.MicrosoftOfficeHub", "Microsoft.MicrosoftSolitaireCollection", "Microsoft.People", "Microsoft.Todos", "Microsoft.WindowsFeedbackHub", "Microsoft.Xbox.TCUI", "Microsoft.XboxGameOverlay", "Microsoft.XboxGamingOverlay", "Microsoft.XboxIdentityProvider", "Microsoft.XboxSpeechToTextOverlay", "Microsoft.YourPhone", "Microsoft.ZuneMusic", "Microsoft.ZuneVideo", "MicrosoftTeams", "MSTeams", "Clipchamp.Clipchamp", "Microsoft.549981C3F5F10", "Microsoft.OutlookForWindows", "Microsoft.Copilot", "king.com.CandyCrushSaga", "SpotifyAB.SpotifyMusic", "Disney.37853FC22B2CE", "Microsoft.MixedReality.Portal"] {
            s.push_str(&format!("powershell -NoProfile -Command \"Get-AppxPackage -AllUsers *{}* | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue; Get-AppxProvisionedPackage -Online | Where-Object DisplayName -like '*{}*' | Remove-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue\"\r\n", app, app));
        }
        s.push_str("reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsCopilot /v TurnOffWindowsCopilot /t REG_DWORD /d 1 /f\r\n");
        s.push_str("reg add HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced /v TaskbarDa /t REG_DWORD /d 0 /f\r\n");
        s.push_str("reg add HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced /v ShowTaskViewButton /t REG_DWORD /d 0 /f\r\n");
        s.push_str("reg add HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Search /v SearchboxTaskbarMode /t REG_DWORD /d 1 /f\r\n");
    }
    if o.defer_updates {
        s.push_str("reg add HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU /v NoAutoUpdate /t REG_DWORD /d 1 /f\r\n");
    }
    s.push_str("reg add HKLM\\SYSTEM\\Setup\\MoSetup /v AllowUpgradesWithUnsupportedTPMOrCPU /t REG_DWORD /d 1 /f\r\n");
    s.push_str("del /q C:\\Windows\\Panther\\unattend.xml 2>nul\r\n");
    s.push_str("del /q C:\\Windows\\Panther\\maxboot.tag 2>nul\r\n");
    s
}

/// WinPE stage-2 script: locate the applied Windows (by marker) + ESP, run bcdboot, add drivers,
/// re-register other Windows installs (dual boot), remove our stage-2 files, reboot.
pub fn startnet(drivers: bool, dualboot: bool) -> String {
    let drv = if drivers { "if exist %W%\\Drivers dism /image:%W%\\ /add-driver /driver:%W%\\Drivers /recurse /forceunsigned\n" } else { "" };
    let others = if dualboot { "for %%d in (C D E F G H I J K L M N O P Q R T U V W Y Z) do if /i not \"%%d:\"==\"%W%\" if exist %%d:\\Windows\\System32\\config\\SYSTEM bcdboot %%d:\\Windows /s %S% /f UEFI /addlast\n" } else { "" };
    let restore = if dualboot { "if exist %S%\\EFI\\Boot\\bootx64.efi.maxboot.bak ( copy /y %S%\\EFI\\Boot\\bootx64.efi.maxboot.bak %S%\\EFI\\Boot\\bootx64.efi >nul & del /q %S%\\EFI\\Boot\\bootx64.efi.maxboot.bak ) else ( copy /y %S%\\EFI\\Microsoft\\Boot\\bootmgfw.efi %S%\\EFI\\Boot\\bootx64.efi >nul )\n" } else { "copy /y %S%\\EFI\\Microsoft\\Boot\\bootmgfw.efi %S%\\EFI\\Boot\\bootx64.efi >nul\n" };
    let body = format!(r#"@echo off
wpeinit
echo Max Boot: stage 2
set W=
for %%d in (C D E F G H I J K L M N O P Q R T U V W Y Z) do if not defined W if exist %%d:\Windows\Panther\maxboot.tag set W=%%d:
if not defined W ( echo Windows bo'limi topilmadi ^(maxboot.tag^) & pause & exit /b 1 )
set S=
mountvol S: /s >nul 2>&1
if exist S:\sources\boot.wim set S=S:
if not defined S mountvol S: /d >nul 2>&1
if not defined S for %%d in (C D E F G H I J K L M N O P Q R T U V W Y Z) do if not defined S if exist %%d:\sources\boot.wim if exist %%d:\EFI\Boot\bootx64.efi set S=%%d:
if not defined S (
  echo list vol > %TEMP%\dp.txt
  for /f "tokens=2" %%v in ('diskpart /s %TEMP%\dp.txt ^| findstr /i "FAT32"') do if not defined S (
    echo select volume %%v > %TEMP%\dp2.txt
    echo assign letter=S >> %TEMP%\dp2.txt
    diskpart /s %TEMP%\dp2.txt >nul
    if exist S:\sources\boot.wim ( set S=S: ) else ( echo select volume %%v > %TEMP%\dp3.txt & echo remove letter=S >> %TEMP%\dp3.txt & diskpart /s %TEMP%\dp3.txt >nul )
  )
)
if not defined S ( echo EFI bo'limi topilmadi & pause & exit /b 1 )
echo Windows=%W%  ESP=%S%
{drv}bcdboot %W%\Windows /s %S% /f UEFI
if errorlevel 1 ( echo bcdboot xato & pause & exit /b 1 )
bcdedit /store %S%\EFI\Microsoft\Boot\BCD /set {{default}} recoveryenabled No >nul
{others}del /q %S%\EFI\Microsoft\Boot\BCD.maxboot.bak 2>nul
rd /s /q %S%\sources 2>nul
rd /s /q %S%\boot 2>nul
{restore}echo Tayyor. Qayta yuklanmoqda...
wpeutil reboot
"#, drv = drv, others = others, restore = restore);
    body.replace("\r\n", "\n").replace('\n', "\r\n")
}
