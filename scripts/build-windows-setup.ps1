# Build the Chinese, current-user installer on Windows x64.
[CmdletBinding()]
param(
    [string]$OutputDirectory = (Join-Path $PSScriptRoot '..\dist-windows'),
    [string]$CacheDirectory = (Join-Path $PSScriptRoot '..\dist-windows\setup-tools'),
    [switch]$SkipInstall
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Run this script on Windows.' }
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$cache = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($CacheDirectory)
$payload = Join-Path $cache 'installed-payload'
$bootstrapper = Join-Path $cache 'MicrosoftEdgeWebview2Setup.exe'
$archive = Join-Path $cache 'nsis-3.13.zip'
$setup = Join-Path $output 'QuickAsk-Windows-x64-Setup.exe'
$previousBootstrapper = $env:QUICK_ASK_WEBVIEW2_BOOTSTRAPPER

function Get-InstallerTool {
    param([string]$Url, [string]$File)
    if (-not (Test-Path -LiteralPath $File -PathType Leaf)) {
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile "$File.part"
        Move-Item -LiteralPath "$File.part" -Destination $File -Force
    }
}

[System.IO.Directory]::CreateDirectory($cache) | Out-Null
[System.IO.Directory]::CreateDirectory($output) | Out-Null
Get-InstallerTool 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' $bootstrapper
$signature = Get-AuthenticodeSignature -LiteralPath $bootstrapper
if ($signature.Status -ne 'Valid' -or
    $signature.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -ne 'Microsoft Corporation') {
    throw 'Invalid Microsoft WebView2 bootstrapper signature. Check the cached download.'
}
Get-InstallerTool 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' $archive
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8') {
    throw 'NSIS archive hash mismatch. Check the cached download.'
}
Expand-Archive -LiteralPath $archive -DestinationPath $cache -Force
$compiler = Join-Path $cache 'nsis-3.13\makensis.exe'
try {
    $env:QUICK_ASK_WEBVIEW2_BOOTSTRAPPER = $bootstrapper
    & (Join-Path $PSScriptRoot 'build-windows.ps1') -OutputDirectory $payload -SkipInstall:$SkipInstall -WithWebView2Bootstrapper
} finally {
    $env:QUICK_ASK_WEBVIEW2_BOOTSTRAPPER = $previousBootstrapper
}

$version = (Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $PSScriptRoot '..\src-tauri\tauri.conf.json') | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected major.minor.patch version.' }
& $compiler /V3 /INPUTCHARSET UTF8 "/DPAYLOAD=$payload" "/DSETUP_FILE=$setup" "/DAPP_VERSION=$version" (Join-Path $PSScriptRoot 'windows\QuickAsk.nsi')
if ($LASTEXITCODE -ne 0) { throw 'NSIS compilation failed.' }
Get-FileHash -LiteralPath $setup -Algorithm SHA256 | Format-List
