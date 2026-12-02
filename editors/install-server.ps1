# Downloads the kotlin-analyzer server from the project's GitHub releases,
# checks its SHA-256 and installs it as <Directory>\kotlin-analyzer.exe:
# install-server.sh's twin for Windows (x64; Windows on ARM runs it emulated).
#
#   install-server.ps1 [-Version <x.y.z>] [-Directory <dir>]
#
# Defaults: the latest release, into %LOCALAPPDATA%\Programs\kotlin-analyzer.
# KOTLIN_ANALYZER_DOWNLOADS overrides where releases are downloaded from:
# <base>/v<version>/<asset>, or <base>/latest/<asset>.
param(
    [string] $Version = "latest",
    [string] $Directory = (Join-Path $env:LOCALAPPDATA "Programs\kotlin-analyzer")
)
$ErrorActionPreference = "Stop"
# Windows PowerShell 5.1: GitHub needs TLS 1.2, which it doesn't offer by
# default; and its progress bar makes a download many times slower.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$ProgressPreference = "SilentlyContinue"

$repositoryDownloads = "https://github.com/bash-spbu/kotlin-analyzer/releases"
$asset = "kotlin-analyzer-x86_64-pc-windows-msvc.gz"

if ($env:KOTLIN_ANALYZER_DOWNLOADS -and $Version -eq "latest") {
    $release = "$env:KOTLIN_ANALYZER_DOWNLOADS/latest"
} elseif ($env:KOTLIN_ANALYZER_DOWNLOADS) {
    $release = "$env:KOTLIN_ANALYZER_DOWNLOADS/v$Version"
} elseif ($Version -eq "latest") {
    $release = "$repositoryDownloads/latest/download"
} else {
    $release = "$repositoryDownloads/download/v$Version"
}

$work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $packed = Join-Path $work $asset
    Write-Host "Downloading $release/$asset"
    Invoke-WebRequest -UseBasicParsing -Uri "$release/$asset" -OutFile $packed
    Invoke-WebRequest -UseBasicParsing -Uri "$release/$asset.sha256" -OutFile "$packed.sha256"

    $expected = ((Get-Content "$packed.sha256" -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 -Path $packed).Hash.ToLowerInvariant()
    if ($expected -ne $actual) {
        throw "install-server.ps1: $asset has SHA-256 $actual, the release says $expected"
    }

    New-Item -ItemType Directory -Force -Path $Directory | Out-Null
    $unpacked = Join-Path $work "kotlin-analyzer.exe"
    $source = [IO.File]::OpenRead($packed)
    $target = [IO.File]::Create($unpacked)
    $gzip = New-Object IO.Compression.GZipStream($source, [IO.Compression.CompressionMode]::Decompress)
    try { $gzip.CopyTo($target) } finally { $target.Close(); $gzip.Close() }
    $binary = Join-Path $Directory "kotlin-analyzer.exe"
    Move-Item -Force $unpacked $binary
    & $binary --version

    $onPath = ($env:PATH -split ';') -contains $Directory
    if (-not $onPath) {
        Write-Host "Note: $Directory isn't on the PATH; add it, or point the editor at $binary."
    }
} finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
