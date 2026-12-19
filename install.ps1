# MonadSpace 1-Line Windows Installer (PowerShell)
# Usage:
#   irm https://raw.githubusercontent.com/King4s/monadspace/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = "King4s/monadspace"
$ApiUrl = "https://api.github.com/repos/$Repo/releases/latest"
$InstallDir = Join-Path $env:LOCALAPPDATA "MonadSpace"
$ExePath = Join-Path $InstallDir "monadspace.exe"
$IsUpgrade = Test-Path $ExePath

Write-Host ""
Write-Host "  MonadSpace Installer for Windows" -ForegroundColor Cyan
Write-Host "  --------------------------------" -ForegroundColor DarkGray

Write-Host "[1/5] Checking latest release on GitHub ($Repo)..." -ForegroundColor White
$Release = Invoke-RestMethod -Uri $ApiUrl -Headers @{ "User-Agent" = "monadspace-installer" }
$Tag = $Release.tag_name
$ZipAsset = $Release.assets | Where-Object { $_.name -like "*-windows-x86_64.zip" } | Select-Object -First 1
if (-not $ZipAsset) {
    throw "No windows-x86_64.zip asset found in release $Tag."
}

$SumsAsset = $Release.assets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1
$TmpDir = Join-Path $env:TEMP ("monadspace-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $ZipAsset.name
    Write-Host "[2/5] Downloading MonadSpace $Tag..." -ForegroundColor White
    Invoke-WebRequest -Uri $ZipAsset.browser_download_url -OutFile $ZipPath

    if ($SumsAsset) {
        $SumsText = (Invoke-WebRequest -Uri $SumsAsset.browser_download_url -UseBasicParsing).Content
        $Line = ($SumsText -split "`n") | Where-Object { $_ -match [regex]::Escape($ZipAsset.name) } | Select-Object -First 1
        if ($Line) {
            $Expected = ($Line.Trim() -split "\s+")[0].ToLower()
            $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
            if ($Expected -ne $Actual) {
                throw "SHA-256 mismatch! Expected $Expected, got $Actual"
            }
            Write-Host "      SHA-256 verified OK." -ForegroundColor Green
        }
    }

    # Stop any previous running monadspace daemon cleanly before replacing exe
    Get-Process -Name "monadspace" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300

    Write-Host "[3/5] Installing to $InstallDir..." -ForegroundColor White
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    $ExeSrc = Get-ChildItem -Path $TmpDir -Recurse -Filter "monadspace.exe" | Select-Object -First 1
    if (-not $ExeSrc) { throw "monadspace.exe not found inside archive." }
    Copy-Item -Path $ExeSrc.FullName -Destination $ExePath -Force

    $IcoPath = Join-Path $InstallDir "monadspace.ico"
    $IcoSrc = Get-ChildItem -Path $TmpDir -Recurse -Filter "monadspace.ico" | Select-Object -First 1
    if ($IcoSrc) {
        Copy-Item -Path $IcoSrc.FullName -Destination $IcoPath -Force
    }

    # Tiny silent launcher scripts so neither daemon nor Start Menu GUI flashes a black console window
    $SilentVbs = Join-Path $InstallDir "launch-daemon.vbs"
    @(
        'Set sh = CreateObject("WScript.Shell")'
        ('sh.Run """' + $ExePath + '"" daemon", 0, False')
    ) | Set-Content -Path $SilentVbs -Encoding ASCII

    $GuiVbs = Join-Path $InstallDir "launch-config.vbs"
    @(
        'Set sh = CreateObject("WScript.Shell")'
        ('sh.Run """' + $ExePath + '"" config", 0, False')
    ) | Set-Content -Path $GuiVbs -Encoding ASCII

    $JumpVbs = Join-Path $InstallDir "launch-jump.vbs"
    @(
        'Set sh = CreateObject("WScript.Shell")'
        ('sh.Run """' + $ExePath + '"" jump", 0, False')
    ) | Set-Content -Path $JumpVbs -Encoding ASCII

    # Add to User PATH
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$InstallDir*") {
        $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $InstallDir } else { "$UserPath;$InstallDir" }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
    }

    Write-Host "[4/5] Adding Start Menu shortcuts, Autostart & Windows Apps entry..." -ForegroundColor White
    $Wsh = New-Object -ComObject WScript.Shell
    $StartMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) "MonadSpace"
    New-Item -ItemType Directory -Path $StartMenuDir -Force | Out-Null

    function New-Shortcut($Name, $Target, $Args, $Desc) {
        $sc = $Wsh.CreateShortcut((Join-Path $StartMenuDir "$Name.lnk"))
        $sc.TargetPath = $Target
        if ($Args) { $sc.Arguments = $Args }
        $sc.WorkingDirectory = $InstallDir
        $sc.Description = $Desc
        if (Test-Path $IcoPath) { $sc.IconLocation = "$IcoPath,0" }
        $sc.Save()
    }

    New-Shortcut "MonadSpace" "wscript.exe" "`"$SilentVbs`"" "Start MonadSpace background workspace daemon & tray icon"
    New-Shortcut "MonadSpace Settings" "wscript.exe" "`"$GuiVbs`"" "Configure monitors, workspaces, layouts and auto-launch rules"
    New-Shortcut "MonadSpace Quick-Switcher" "wscript.exe" "`"$JumpVbs`"" "Fuzzy jump to any window or workspace (Win+Alt+G)"
    New-Shortcut "Uninstall MonadSpace" $ExePath "uninstall" "Restore all windows and cleanly uninstall MonadSpace"

    # Register Windows Autostart (current user, silent)
    $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    Set-ItemProperty -Path $RunKey -Name "MonadSpace" -Value "wscript.exe `"$SilentVbs`""

    # Register in Windows Settings -> Apps -> Installed Apps so users can uninstall normally
    $VerRaw = (& $ExePath --version) -replace '^monadspace\s+', ''
    $UninstKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MonadSpace"
    New-Item -Path $UninstKey -Force | Out-Null
    Set-ItemProperty -Path $UninstKey -Name "DisplayName" -Value "MonadSpace"
    Set-ItemProperty -Path $UninstKey -Name "DisplayVersion" -Value $VerRaw.Trim()
    Set-ItemProperty -Path $UninstKey -Name "Publisher" -Value "MonadSpace (King4s)"
    Set-ItemProperty -Path $UninstKey -Name "InstallLocation" -Value $InstallDir
    if (Test-Path $IcoPath) {
        Set-ItemProperty -Path $UninstKey -Name "DisplayIcon" -Value $IcoPath
    }
    Set-ItemProperty -Path $UninstKey -Name "UninstallString" -Value "`"$ExePath`" uninstall"
    Set-ItemProperty -Path $UninstKey -Name "URLInfoAbout" -Value "https://github.com/King4s/monadspace"
    Set-ItemProperty -Path $UninstKey -Name "NoModify" -Value 1 -Type DWord
    Set-ItemProperty -Path $UninstKey -Name "NoRepair" -Value 1 -Type DWord

    Write-Host "[5/5] Starting MonadSpace tray icon & global hotkeys..." -ForegroundColor White
    Start-Process -FilePath "wscript.exe" -ArgumentList "`"$SilentVbs`"" -WindowStyle Hidden
    Start-Sleep -Milliseconds 600

    # On first-time install, immediately open Settings GUI so the user sees MonadSpace live!
    if (-not $IsUpgrade) {
        Start-Process -FilePath "wscript.exe" -ArgumentList "`"$GuiVbs`""
    }

    Write-Host ""
    Write-Host "  MonadSpace $VerRaw is now installed and running!" -ForegroundColor Green
    Write-Host "  - Look for the MonadSpace icon in your Windows System Tray (bottom-right)." -ForegroundColor Gray
    Write-Host "  - Also added to Start Menu -> MonadSpace & Windows Settings -> Apps." -ForegroundColor Gray
    Write-Host ""
    Write-Host "  Global Hotkeys:" -ForegroundColor Cyan
    Write-Host "    Win+Alt+1..4    Switch workspace (greedyView)"
    Write-Host "    Win+Alt+S       Swap monitors"
    Write-Host "    Win+Alt+Space   Cycle layout (Tall / Monocle / Floating)"
    Write-Host "    Win+Alt+G       Quick-Switcher"
    Write-Host "    Win+Alt+C       Open Settings"
    Write-Host ""
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
