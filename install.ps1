# MonadSpace 1-Line Windows Installer (PowerShell)
# Usage:
#   irm https://raw.githubusercontent.com/King4s/monadspace/main/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = "King4s/monadspace"
$ApiUrl = "https://api.github.com/repos/$Repo/releases/latest"

Write-Host "==> Fetching latest MonadSpace release from GitHub ($Repo)..."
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
    Write-Host "==> Downloading MonadSpace $Tag ($($ZipAsset.name))..."
    Invoke-WebRequest -Uri $ZipAsset.browser_download_url -OutFile $ZipPath

    if ($SumsAsset) {
        Write-Host "==> Verifying SHA-256 checksum..."
        $SumsText = (Invoke-WebRequest -Uri $SumsAsset.browser_download_url -UseBasicParsing).Content
        $Line = ($SumsText -split "`n") | Where-Object { $_ -match [regex]::Escape($ZipAsset.name) } | Select-Object -First 1
        if ($Line) {
            $Expected = ($Line.Trim() -split "\s+")[0].ToLower()
            $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
            if ($Expected -ne $Actual) {
                throw "SHA-256 mismatch! Expected $Expected, got $Actual"
            }
            Write-Host "    SHA-256 verified OK."
        }
    }

    $InstallDir = Join-Path $env:LOCALAPPDATA "MonadSpace"
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    $ExeSrc = Get-ChildItem -Path $TmpDir -Recurse -Filter "monadspace.exe" | Select-Object -First 1
    if (-not $ExeSrc) { throw "monadspace.exe not found inside archive." }

    Copy-Item -Path $ExeSrc.FullName -Destination (Join-Path $InstallDir "monadspace.exe") -Force

    # Add to User PATH if not already present
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$InstallDir*") {
        $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $InstallDir } else { "$UserPath;$InstallDir" }
        [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
        $env:Path = "$env:Path;$InstallDir"
    }

    $Ver = & (Join-Path $InstallDir "monadspace.exe") --version
    Write-Host "==> Installed: $Ver ($InstallDir\monadspace.exe)"
    Write-Host "==> Ready! Run 'monadspace status', 'monadspace config', or 'monadspace daemon'."
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
