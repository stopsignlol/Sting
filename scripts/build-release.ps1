<#
.SYNOPSIS
    Build the Sting compiler in release mode on Windows (CARGO_BUILD_JOBS=1).
#>
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CompilerDir = Join-Path $RepoRoot "compiler"
$BinPath = Join-Path $CompilerDir "target\release\sting.exe"

$env:CARGO_BUILD_JOBS = "1"

Push-Location $CompilerDir
try {
    Write-Host "Building sting (release, CARGO_BUILD_JOBS=1)..."
    & cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

if (-not (Test-Path $BinPath)) {
    throw "Expected binary not found at $BinPath"
}

$SizeBytes = (Get-Item $BinPath).Length
Write-Host "Binary: $BinPath"
Write-Host ("Size:   {0:N0} bytes ({1:N2} MiB)" -f $SizeBytes, ($SizeBytes / 1MB))

$VersionOut = & $BinPath --version 2>&1
if ($LASTEXITCODE -eq 0) {
    Write-Host "Version: $VersionOut"
} else {
    Write-Host "Version: (--version not yet supported by this build; exit $LASTEXITCODE)"
}
