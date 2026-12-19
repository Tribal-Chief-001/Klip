# ==============================================================================
# Klip Windows Production Installer & Environment Setup
# Zero-friction setup: binary + SHA-256 check, PATH, daemon & tray autostart.
#
# Usage:
#   irm https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.ps1))) -Uninstall
# ==============================================================================
[CmdletBinding()]
param (
    [string]$SourcePath = "",
    [string]$Version = "",
    [switch]$SkipAutoStart = $false,
    [switch]$SkipTray = $false,
    [switch]$Uninstall = $false
)

$ErrorActionPreference = "Stop"
$Repo = "Tribal-Chief-001/Klip"
$DefaultTag = "v0.13.0-alpha"
$InstallDir = Join-Path $env:LOCALAPPDATA "Klip\bin"
$KlipExe = Join-Path $InstallDir "klip.exe"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

Write-Host @"
 _    _ _
| | _| (_)_ __
| |/ / | | '_ \
|   <| | | |_) |
|_|\_\_|_| .__/
         |_|
End-to-End Encrypted Clipboard Sync
"@ -ForegroundColor Cyan

function Broadcast-EnvChange {
    try {
        if (-not ("KlipEnv.NativeMethods" -as [type])) {
            Add-Type -Namespace KlipEnv -Name NativeMethods -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Auto)]
public static extern IntPtr SendMessageTimeout(
    IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam,
    uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
        }
        $result = [UIntPtr]::Zero
        [KlipEnv.NativeMethods]::SendMessageTimeout(
            [IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, "Environment", 0x0002, 2000, [ref]$result
        ) | Out-Null
    } catch {
        # Best effort only; new terminals still read registry PATH.
    }
}

function Stop-KlipProcesses {
    if (Test-Path $KlipExe) {
        try { & $KlipExe stop *> $null } catch {}
    }
    Get-Process -Name "klip" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
}

function Remove-FromUserPath {
    param([string]$DirToRemove)
    $EnvKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
    if (-not $EnvKey) { return }
    try {
        $UserPath = $EnvKey.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $Entries = @($UserPath -split ';' | Where-Object { $_ -ne "" -and $_.TrimEnd('\') -ine $DirToRemove.TrimEnd('\') })
        $NewPath = $Entries -join ';'
        if ($NewPath -ne $UserPath) {
            $EnvKey.SetValue("Path", $NewPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
            Broadcast-EnvChange
            Write-Host "[✓] Removed $DirToRemove from User PATH" -ForegroundColor Green
        }
    } finally {
        $EnvKey.Close()
    }
}

# ------------------------------------------------------------------------------
# Uninstall Mode
# ------------------------------------------------------------------------------
if ($Uninstall) {
    Write-Host "[INFO] Uninstalling Klip..." -ForegroundColor Cyan

    if (Test-Path $KlipExe) {
        try { & $KlipExe tray uninstall *> $null } catch {}
    }

    Stop-KlipProcesses

    # Remove Run keys (daemon + legacy tray entry)
    foreach ($valName in @("Klip", "KlipTray")) {
        if (Get-ItemProperty -Path $RunKey -Name $valName -ErrorAction SilentlyContinue) {
            Remove-ItemProperty -Path $RunKey -Name $valName -ErrorAction SilentlyContinue
            Write-Host "[✓] Removed startup entry: $valName" -ForegroundColor Green
        }
    }

    # Remove scheduled task if user registered one manually
    try {
        Unregister-ScheduledTask -TaskName "KlipDaemon" -Confirm:$false -ErrorAction SilentlyContinue
    } catch {}

    Remove-FromUserPath -DirToRemove $InstallDir

    if (Test-Path $KlipExe) {
        Remove-Item -Path $KlipExe -Force
        Write-Host "[✓] Removed binary: $KlipExe" -ForegroundColor Green
    } else {
        Write-Host "[INFO] No binary found at $KlipExe" -ForegroundColor Cyan
    }

    # Clean empty bin directory if nothing else is inside
    if ((Test-Path $InstallDir) -and ((Get-ChildItem -Path $InstallDir -Force | Measure-Object).Count -eq 0)) {
        Remove-Item -Path $InstallDir -Force -ErrorAction SilentlyContinue
    }

    Write-Host ""
    Write-Host "[✓] Klip has been removed." -ForegroundColor Green
    Write-Host "    Kept your settings/keys at: $env:APPDATA\klip"
    Write-Host "    Kept your received files at: $env:USERPROFILE\Downloads\Klip"
    exit 0
}

# ------------------------------------------------------------------------------
# Install / Upgrade Mode
# ------------------------------------------------------------------------------
# 1. Setup Destination Path
if (-not (Test-Path $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    Write-Host "[✓] Created installation directory: $InstallDir" -ForegroundColor Green
}

# 2. Stop existing klip daemon/tray before overwriting klip.exe
Stop-KlipProcesses

# 3. Locate or Download Binary
$BinaryFound = $false

if ($SourcePath -ne "" -and (Test-Path $SourcePath)) {
    Write-Host "[INFO] Copying provided binary from $SourcePath..." -ForegroundColor Cyan
    Copy-Item -Path $SourcePath -Destination $KlipExe -Force
    $BinaryFound = $true
} elseif ($Version -eq "" -and $MyInvocation.MyCommand.Path) {
    $ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $RepoRoot = Split-Path -Parent $ScriptDir
    $ReleaseCandidate = Join-Path $RepoRoot "target\release\klip.exe"
    $DebugCandidate = Join-Path $RepoRoot "target\debug\klip.exe"

    if (Test-Path $ReleaseCandidate) {
        Write-Host "[INFO] Using compiled release binary from $ReleaseCandidate" -ForegroundColor Cyan
        Copy-Item -Path $ReleaseCandidate -Destination $KlipExe -Force
        $BinaryFound = $true
    } elseif (Test-Path $DebugCandidate) {
        Write-Host "[INFO] Using compiled debug binary from $DebugCandidate" -ForegroundColor Cyan
        Copy-Item -Path $DebugCandidate -Destination $KlipExe -Force
        $BinaryFound = $true
    } elseif ((Test-Path (Join-Path $RepoRoot "Cargo.toml")) -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Host "[INFO] Building klip for Windows from source using cargo..." -ForegroundColor Cyan
        Push-Location $RepoRoot
        try {
            cargo build --release --bin klip
            if (Test-Path $ReleaseCandidate) {
                Copy-Item -Path $ReleaseCandidate -Destination $KlipExe -Force
                $BinaryFound = $true
            }
        } finally {
            Pop-Location
        }
    }
}

if (-not $BinaryFound) {
    $AssetName = "klip-windows-x86_64.exe"
    $DownloadUrl = if ($Version -ne "") {
        "https://github.com/$Repo/releases/download/$Version/$AssetName"
    } else {
        "https://github.com/$Repo/releases/download/$DefaultTag/$AssetName"
    }

    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13
        if ($Version -eq "") {
            Write-Host "[INFO] Finding latest $AssetName release on GitHub..." -ForegroundColor Cyan
            $ReleasesApi = "https://api.github.com/repos/$Repo/releases?per_page=10"
            $Releases = Invoke-RestMethod -Uri $ReleasesApi -UseBasicParsing -Headers @{ "User-Agent" = "Klip-Installer" } -ErrorAction SilentlyContinue
            if ($Releases -and $Releases.Count -gt 0) {
                foreach ($rel in $Releases) {
                    $Asset = $rel.assets | Where-Object { $_.name -eq $AssetName } | Select-Object -First 1
                    if ($Asset -and $Asset.browser_download_url) {
                        $DownloadUrl = $Asset.browser_download_url
                        break
                    }
                }
            }
        }
    } catch {
        # Fallback to pinned default URL
    }

    Write-Host "[INFO] Downloading binary from $DownloadUrl..." -ForegroundColor Cyan
    $TempExe = "$KlipExe.tmp"
    try {
        Invoke-WebRequest -Uri $DownloadUrl -OutFile $TempExe -UseBasicParsing
        try {
            $SumText = (Invoke-WebRequest -Uri "$DownloadUrl.sha256" -UseBasicParsing).Content
            $Expected = ($SumText -split '\s+')[0].Trim().ToLower()
            $Actual = (Get-FileHash $TempExe -Algorithm SHA256).Hash.ToLower()
            if (-not $Expected) {
                Remove-Item $TempExe -Force -ErrorAction SilentlyContinue
                throw "Checksum file from $DownloadUrl.sha256 was empty or malformed"
            }
            if ($Expected -ne $Actual) {
                Remove-Item $TempExe -Force -ErrorAction SilentlyContinue
                throw "SHA-256 verification failed for $DownloadUrl (expected $Expected, got $Actual)"
            }
            Write-Host "[✓] Verified SHA-256 checksum" -ForegroundColor Green
        } catch [System.Net.WebException] {
            Write-Warning "Checksum file unavailable; continuing without hash verification."
        }
        Move-Item -Path $TempExe -Destination $KlipExe -Force
        if (Test-Path $KlipExe) {
            $BinaryFound = $true
        }
    } catch {
        Remove-Item $TempExe -Force -ErrorAction SilentlyContinue
        Write-Error "Failed to download or verify Klip binary: $_"
        exit 1
    }
}

if (-not (Test-Path $KlipExe)) {
    Write-Error "Failed to install klip.exe. Please ensure a binary or cargo compiler is available."
    exit 1
}

Write-Host "[✓] Installed klip.exe to $KlipExe" -ForegroundColor Green

# 4. Add to User PATH persistently (preserving REG_EXPAND_SZ)
$EnvKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
try {
    $UserPath = if ($EnvKey) { $EnvKey.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) } else { "" }
    $PathEntries = @($UserPath -split ';' | Where-Object { $_ -ne "" })
    $AlreadyPresent = ($PathEntries | Where-Object { $_.TrimEnd('\') -ieq $InstallDir.TrimEnd('\') }).Count -gt 0

    if (-not $AlreadyPresent) {
        Write-Host "[INFO] Adding $InstallDir to persistent User PATH..." -ForegroundColor Cyan
        $NewPath = ($PathEntries + $InstallDir) -join ';'
        if ($EnvKey) {
            $EnvKey.SetValue("Path", $NewPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
        } else {
            [Environment]::SetEnvironmentVariable("Path", $NewPath, [EnvironmentVariableTarget]::User)
        }
        Broadcast-EnvChange
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "[✓] User PATH updated" -ForegroundColor Green
    } else {
        Write-Host "[✓] PATH already contains $InstallDir" -ForegroundColor Green
    }
} finally {
    if ($EnvKey) { $EnvKey.Close() }
}

# 5. Configure Auto-Start (BOTH daemon and tray)
if (-not $SkipAutoStart) {
    if (-not (Test-Path $RunKey)) {
        New-Item -Path $RunKey -Force | Out-Null
    }
    # Daemon login autostart (uses same 'Klip' Run key name as Inno Setup installer)
    $DaemonRunValue = "`"$KlipExe`" start"
    Set-ItemProperty -Path $RunKey -Name "Klip" -Value $DaemonRunValue
    Write-Host "[✓] Configured Klip daemon to start automatically on login" -ForegroundColor Green

    if (-not $SkipTray) {
        Write-Host "[INFO] Registering Klip tray icon for login startup..." -ForegroundColor Cyan
        try {
            & $KlipExe tray install | Out-Null
            if ($LASTEXITCODE -eq 0) {
                Write-Host "[✓] Configured Klip tray icon to start automatically on login" -ForegroundColor Green
            } else {
                Write-Warning "Could not register tray autostart (exit $LASTEXITCODE)."
            }
        } catch {
            Write-Warning "Could not register tray autostart automatically: $_"
        }
    }
}

# 6. Launch Background Daemon & System Tray immediately
Write-Host "[INFO] Starting Klip background daemon..." -ForegroundColor Cyan
Start-Process -FilePath $KlipExe -ArgumentList "start" -WindowStyle Hidden
Start-Sleep -Seconds 2

if (-not $SkipTray) {
    Write-Host "[INFO] Launching Klip system tray icon..." -ForegroundColor Cyan
    try {
        $TrayOut = (& $KlipExe tray start 2>&1) -join " "
        if ($LASTEXITCODE -eq 0) {
            Write-Host "[✓] Klip tray icon started" -ForegroundColor Green
        } elseif ($TrayOut -match "already running") {
            Write-Host "[INFO] Klip tray icon is already running." -ForegroundColor Cyan
        } else {
            Write-Warning "Could not start tray automatically: $TrayOut"
        }
    } catch {
        Write-Warning "Could not start tray automatically: $_"
    }
}

Write-Host "[INFO] Checking Klip daemon health..." -ForegroundColor Cyan
try {
    & $KlipExe status
} catch {
    Write-Warning "Daemon is still initializing. Run 'klip status' in a moment."
}

Write-Host ""
Write-Host "[✓] Klip is installed and running!" -ForegroundColor Green
Write-Host "  1. Link your phone / other PC:  klip pair"
Write-Host "  2. Open the terminal app:       klip"
Write-Host "  3. Check sync health anytime:   klip status"
Write-Host "  4. If Windows Firewall prompts, allow Private networks."
Write-Host "  • Uninstall: & ([scriptblock]::Create((irm https://raw.githubusercontent.com/$Repo/main/scripts/install.ps1))) -Uninstall"
Write-Host "  • Open a new PowerShell window if 'klip' is not found yet."
