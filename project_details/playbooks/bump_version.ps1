param(
    [Parameter(Mandatory=$true)]
    [string]$NewVersion
)

$repoRoot = (git rev-parse --show-toplevel)
if (-not $repoRoot) {
    Write-Host "Error: Not a git repository." -ForegroundColor Red
    exit 1
}
Set-Location $repoRoot

if ($NewVersion -notmatch "^\d+\.\d+\.\d+$") {
    Write-Host "Error: Version must match x.y.z format." -ForegroundColor Red
    exit 1
}

Write-Host "Bumping version to v$NewVersion..." -ForegroundColor Cyan

$CargoPath = "Cargo.toml"
if (Test-Path $CargoPath) {
    $cargoContent = Get-Content $CargoPath
    $cargoContent = $cargoContent -replace '^version = ".*"', "version = `"$NewVersion`""
    Set-Content -Path $CargoPath -Value $cargoContent
    Write-Host "Updated Cargo.toml" -ForegroundColor Green
}

Write-Host "Updating Cargo.lock..." -ForegroundColor Cyan
cargo update --workspace
Write-Host "Updated Cargo.lock" -ForegroundColor Green

Write-Host "Compiling updated binaries..." -ForegroundColor Cyan
cargo build --bins
if ($LASTEXITCODE -ne 0) {
    Write-Host "Error: cargo build failed." -ForegroundColor Red
    exit 1
}

& "$PSScriptRoot\verify_binaries.ps1" -Profile debug
if ($LASTEXITCODE -ne 0) {
    Write-Host "Error: Dual-binary parity verification failed." -ForegroundColor Red
    exit 1
}

$TapePath = "project_details/assets/demo.tape"
$ChangelogDir = "project_details\changelog\v$NewVersion"
$RunTapeScript = ".skills\changelog-plus\scripts\run-tape.ps1"
if (Test-Path $TapePath) {
    $tapeText = Get-Content -Raw -Path $TapePath
    $piiPatterns = @($env:USERNAME, $env:COMPUTERNAME, '/mnt/', '/home/', 'C:\', '\Users\', 'wsl.localhost')
    foreach ($pii in $piiPatterns) {
        if (($pii) -and ($tapeText.Contains($pii))) {
            Write-Error "PII gate: demo.tape contains forbidden pattern '$pii'."
            exit 1
        }
    }

    $isWin = $IsWindows -or ($PSVersionTable.Platform -match 'Win') -or ($env:OS -match 'Windows')
    if ($isWin) {
        if (-not (Get-Command wsl -ErrorAction SilentlyContinue)) {
            Write-Error "WSL is required for headless VHS capture on Windows."
            exit 1
        }
        Write-Host "Compiling Linux capture binary via WSL..." -ForegroundColor Cyan
        $wslRoot = (wsl wslpath -u "$($PWD.Path)").Trim()
        wsl bash -lc "cd '$wslRoot' && cargo build --target-dir target/wsl --bin code-spog"
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Linux capture build failed in WSL."
            exit 1
        }
    }

    if (Test-Path $RunTapeScript) {
        & $RunTapeScript -TapePath $TapePath -Version $NewVersion
        if ($LASTEXITCODE -ne 0) {
            Write-Error "Changelog Plus tape capture failed."
            exit 1
        }
    } else {
        Write-Error "Missing Changelog Plus runner: $RunTapeScript"
        exit 1
    }

    if (Test-Path 'target\wsl') {
        Remove-Item -Recurse -Force 'target\wsl' -ErrorAction SilentlyContinue
    }

    $gifPath = Join-Path $ChangelogDir 'demo.gif'
    if (-not (Test-Path $gifPath)) {
        Write-Error "Failure gate: $gifPath missing after capture."
        exit 1
    }
    $gifBytes = [IO.File]::ReadAllBytes($gifPath)
    $gifHeader = [System.Text.Encoding]::ASCII.GetString($gifBytes, 0, [Math]::Min(6, $gifBytes.Length))
    if ($gifHeader -ne 'GIF89a') {
        Write-Error "Failure gate: $gifPath does not have valid GIF89a header."
        exit 1
    }
}

Write-Host "Version bump complete! Update $ChangelogDir\readme.md and root readme.md before committing." -ForegroundColor Yellow
