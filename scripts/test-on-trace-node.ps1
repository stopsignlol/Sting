<#
.SYNOPSIS
    Package the Sting repo, sync it to trace-node, and run Cargo tests on Linux.

.EXAMPLE
    .\scripts\test-on-trace-node.ps1
    .\scripts\test-on-trace-node.ps1 -Args "--test m38_proof -- --quiet"
#>
param(
    [Alias("Args")]
    [string]$CargoArgs = "-- --quiet",
    [string]$RemoteHost = "trace-node",
    [string]$RemoteDir = "/home/trace/sting",
    [string]$RemoteArchive = "/tmp/sting-sync.tar.gz"
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$LocalArchive = Join-Path ([System.IO.Path]::GetTempPath()) "sting-sync.tar.gz"

# Prefer Windows bsdtar: Git's /usr/bin/tar treats "C:\..." as a remote host.
$TarPath = $null
foreach ($candidate in @("$env:SystemRoot\System32\tar.exe", "C:\Windows\System32\tar.exe")) {
    if (Test-Path -LiteralPath $candidate) {
        $TarPath = $candidate
        break
    }
}
if (-not $TarPath) {
    $TarCmd = Get-Command tar.exe -ErrorAction SilentlyContinue
    if (-not $TarCmd) { $TarCmd = Get-Command tar -ErrorAction SilentlyContinue }
    if (-not $TarCmd) { throw "Could not find tar.exe on PATH." }
    $TarPath = $TarCmd.Source
}
try {
    if (Test-Path $LocalArchive) {
        Remove-Item -Force $LocalArchive
    }

    Write-Host "Packaging $RepoRoot -> $LocalArchive ..."
    & $TarPath -czf $LocalArchive `
        -C $RepoRoot `
        --exclude="compiler/target" `
        --exclude=".git" `
        --exclude="experiments" `
        --exclude="*.exe" `
        --exclude="*.sting-inc" `
        .
    if ($LASTEXITCODE -ne 0) {
        throw "tar failed with exit code $LASTEXITCODE"
    }

    $ArchiveSize = (Get-Item $LocalArchive).Length
    Write-Host ("Archive size: {0:N0} bytes ({1:N2} MiB)" -f $ArchiveSize, ($ArchiveSize / 1MB))

    Write-Host "Uploading to ${RemoteHost}:${RemoteArchive} ..."
    & scp $LocalArchive "${RemoteHost}:${RemoteArchive}"
    if ($LASTEXITCODE -ne 0) {
        throw "scp failed with exit code $LASTEXITCODE"
    }

    $RemoteCmd = "set -euo pipefail; mkdir -p '$RemoteDir'; tar -xzf '$RemoteArchive' -C '$RemoteDir'; rm -f '$RemoteArchive'; cd '$RemoteDir/compiler'; export PATH=`$HOME/.cargo/bin:`$PATH; cargo test --no-fail-fast $CargoArgs"
    Write-Host "Running remote tests on ${RemoteHost}: cargo test --no-fail-fast $CargoArgs"
    & ssh $RemoteHost $RemoteCmd
    $TestExit = $LASTEXITCODE
    if ($TestExit -ne 0) {
        throw "Remote cargo test failed with exit code $TestExit"
    }

    Write-Host "Remote tests passed."
}
finally {
    if (Test-Path $LocalArchive) {
        Remove-Item -Force $LocalArchive -ErrorAction SilentlyContinue
    }
}
