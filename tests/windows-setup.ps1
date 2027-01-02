# Use a clean, unlocked Windows test desktop with WebView2 already present.
# Uses current-user shortcuts and uninstall metadata only for the test run.
[CmdletBinding()]
param(
    [string]$Setup = (Join-Path $PSScriptRoot '..\dist-windows\QuickAsk-Windows-x64-Setup.exe'),
    [string]$Payload = (Join-Path $PSScriptRoot '..\dist-windows\setup-tools\installed-payload'),
    [switch]$Interactive
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use x64 PowerShell.' }
$setupFile = (Resolve-Path -LiteralPath $Setup).Path
$original = (Resolve-Path -LiteralPath (Join-Path $Payload 'QuickAsk.exe')).Path
$expected = (Get-FileHash -LiteralPath $original).Hash
$root = Join-Path $env:LOCALAPPDATA 'Programs\Quick Ask'
$exe = Join-Path $root 'QuickAsk.exe'
$uninstaller = Join-Path $root 'Uninstall.exe'
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickAskDesktop'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Quick Ask.lnk'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Quick Ask.lnk'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Invoke-SetupTestProcess {
    param([string]$File, [string]$Argument)
    $proc = Start-Process -FilePath $File -ArgumentList $Argument -Wait -WindowStyle Hidden -PassThru
    if ($proc.ExitCode -ne 0) { throw "$File returned $($proc.ExitCode)" }
}

foreach ($path in @($root, $entry, $menu, $desktop)) {
    if (Test-Path -LiteralPath $path) { throw "Existing installation or shortcut. Aborting test ($path)." }
}
if (Get-ItemProperty -LiteralPath $runKey -Name QuickAskDesktop -ErrorAction SilentlyContinue) {
    throw 'An existing Quick Ask startup entry is present. Aborting test.'
}

try {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($phase in 'fresh install', 'reinstall') {
        Invoke-SetupTestProcess $setupFile '/S'
        if ((Get-FileHash -LiteralPath $exe).Hash -ne $expected) { throw 'Payload mismatch.' }
        $record = Get-ItemProperty -LiteralPath $entry
        if ($record.InstallLocation -ne $root -or $record.UninstallString -ne ('"' + $uninstaller + '"')) {
            throw 'Uninstall metadata mismatch.'
        }
        foreach ($link in $desktop, $menu) {
            if ($shell.CreateShortcut($link).TargetPath -ne $exe) { throw "Invalid shortcut at $link." }
        }
        foreach ($name in 'README-Windows.md', 'LICENSE.txt', 'Uninstall.exe') {
            if (-not (Test-Path -LiteralPath (Join-Path $root $name))) { throw "Missing $name." }
        }
        Invoke-SetupTestProcess $exe '--ensure-webview2'
        Write-Output "$phase OK, WebView2 ready, shortcuts and registration verified"
    }
    if ($Interactive) {
        & python.exe -X utf8 (Join-Path $PSScriptRoot 'windows.py') $exe
        if ($LASTEXITCODE -ne 0) { throw 'Installed application smoke test failed.' }
    }
} finally {
    if ((Test-Path -LiteralPath $uninstaller) -and (Test-Path -LiteralPath $exe) -and
        (Get-FileHash -LiteralPath $exe).Hash -eq $expected) {
        Invoke-SetupTestProcess $uninstaller '/S'
    }
}

foreach ($path in @($root, $entry, $menu, $desktop)) {
    if (Test-Path -LiteralPath $path) { throw "Uninstaller left $path" }
}
Write-Output 'Clean uninstall OK'
