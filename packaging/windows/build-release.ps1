param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Push-Location $RepoRoot
try {
    if (-not $Version) {
        $cargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
        if ($cargoToml -match '(?m)^\s*version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
        } else {
            throw "Failed to extract version from Cargo.toml"
        }
    }

    Write-Host "Building Orien v$Version (release)..."
    cargo build --release --bin orien
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release --bin orien failed" }

    $IcoPath = Join-Path $PSScriptRoot "orien.ico"
    Write-Host "Exporting Windows icon to $IcoPath..."
    cargo run --release -p orien-platform --example export_ico -- $IcoPath
    if ($LASTEXITCODE -ne 0) { throw "export_ico failed" }

    $DistDir = Join-Path $RepoRoot "dist"
    if (-not (Test-Path $DistDir)) {
        New-Item -ItemType Directory -Path $DistDir | Out-Null
    }

    $ExePath = Join-Path $RepoRoot "target\release\orien.exe"
    $StageDir = Join-Path $DistDir "orien-v$Version-x86_64-pc-windows-msvc"
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force $StageDir
    }
    New-Item -ItemType Directory -Path $StageDir | Out-Null

    Copy-Item $ExePath (Join-Path $StageDir "orien.exe")
    Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md")
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE")
    Copy-Item (Join-Path $RepoRoot "CHANGELOG.md") (Join-Path $StageDir "CHANGELOG.md")

    $ZipPath = Join-Path $DistDir "orien-v$Version-x86_64-pc-windows-msvc.zip"
    Write-Host "Creating portable ZIP at $ZipPath..."
    Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal -Force
    Remove-Item -Recurse -Force $StageDir

    $Iscc = Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
    if (-not $Iscc) {
        $Candidates = @(
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
            "${env:ProgramFiles(x86)}\Inno Setup 7\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 7\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
        )
        $Iscc = $Candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }

    if ($Iscc) {
        Write-Host "Compiling Inno Setup installer using $Iscc..."
        & $Iscc "/DMyAppVersion=$Version" "/DSourceExe=$ExePath" (Join-Path $PSScriptRoot "orien.iss")
        if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
    } else {
        Write-Warning "Inno Setup (iscc) not found; skipping .exe installer generation."
    }

    $ChecksumLines = @()
    Get-ChildItem -Path $DistDir -File | Sort-Object Name | ForEach-Object {
        $Hash = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $ChecksumLines += "$Hash  $($_.Name)"
    }
    $SumsPath = Join-Path $DistDir "SHA256SUMS.txt"
    $ChecksumLines | Set-Content -Path $SumsPath -Encoding ASCII
    Write-Host "Wrote checksums to $SumsPath"
}
finally {
    Pop-Location
}
