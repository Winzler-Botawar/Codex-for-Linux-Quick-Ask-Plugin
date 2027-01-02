# Build from a Windows x64 MSVC shell with Rust, Node.js and npm on PATH.
[CmdletBinding()]
param(
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '..\dist-windows'),
    [switch]$SkipInstall,
    [switch]$WithWebView2Bootstrapper
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this script on Windows.' }

function Invoke-CheckedBuildCommand {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program $($Arguments -join ' ') failed with exit code $LASTEXITCODE."
    }
}

$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
Push-Location -LiteralPath (Join-Path $PSScriptRoot '..')
try {
    foreach ($tool in 'node.exe', 'npm.cmd', 'rustc.exe', 'cargo.exe') {
        Get-Command $tool -ErrorAction Stop | Out-Null
    }
    if (-not ((& rustc.exe -vV) -contains 'host: x86_64-pc-windows-msvc')) {
        throw 'Select the x86_64-pc-windows-msvc Rust toolchain before building.'
    }
    if (-not $SkipInstall) {
        Invoke-CheckedBuildCommand npm.cmd @('ci', '--no-audit', '--no-fund')
    }
    Invoke-CheckedBuildCommand npm.cmd @('run', 'build')
    $manifest = 'src-tauri/Cargo.toml'
    $flags = @('--release', '--locked', '--manifest-path', $manifest)
    if ($WithWebView2Bootstrapper) {
        if (-not $env:QUICK_ASK_WEBVIEW2_BOOTSTRAPPER) {
            throw 'Use build-windows-setup.ps1 to supply the verified WebView2 bootstrapper.'
        }
        $flags += @('--features', 'webview2-bootstrapper')
    }
    Invoke-CheckedBuildCommand cargo.exe (@('test') + $flags)
    # Cargo reports the actual artifact path, including custom target directories.
    $messages = & cargo.exe build @flags --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'Cargo release build failed.' }
    $exe = $messages | ForEach-Object {
        $record = $_ | ConvertFrom-Json
        if ($record.reason -eq 'compiler-artifact' -and $record.target.name -eq 'quick-ask' -and $record.executable) {
            $record.executable
        }
    } | Select-Object -Last 1
    if (-not $exe -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw 'Cargo did not report a Quick Ask executable.'
    }

    [System.IO.Directory]::CreateDirectory($output) | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $output 'QuickAsk.exe') -Force
    Copy-Item -LiteralPath 'README-Windows.md', 'LICENSE' -Destination $output -Force
    Get-FileHash -LiteralPath (Join-Path $output 'QuickAsk.exe') -Algorithm SHA256 | Format-List
} finally {
    Pop-Location
}
