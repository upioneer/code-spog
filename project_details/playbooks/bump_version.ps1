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
if (Test-Path $TapePath) {
    $tapeText = Get-Content -Raw -Path $TapePath
    $piiPatterns = @($env:USERNAME, $env:COMPUTERNAME, '/mnt/', '/home/', 'C:\', '\Users\', 'wsl.localhost')
    foreach ($pii in $piiPatterns) {
        if (($pii) -and ($tapeText.Contains($pii))) {
            Write-Error "PII gate: demo.tape contains forbidden pattern '$pii'."
            exit 1
        }
    }

    $vhsCommand = $null
    $isWin = $IsWindows -or ($PSVersionTable.Platform -match 'Win') -or ($env:OS -match 'Windows')

    if ($isWin) {
        if ((Get-Command wsl -ErrorAction SilentlyContinue) -and (wsl bash -c "export PATH='/usr/local/bin:'`"`$PATH`"; command -v vhs")) {
            $wslPath = (wsl wslpath -u "$($PWD.Path)").Trim()
            $wslTapePath = $TapePath -replace '\\', '/'
            $script = @"
export PATH="/usr/local/bin:`$PATH"
cd '$wslPath'
vhs '$wslTapePath'
"@
            $script = $script -replace "`r`n", "`n"
            [IO.File]::WriteAllText("$PWD/run_vhs.sh", $script)
            $vhsCommand = "wsl bash run_vhs.sh; rm run_vhs.sh"
        }
    } elseif (Get-Command vhs -ErrorAction SilentlyContinue) {
        $vhsCommand = "vhs $TapePath"
    }

    if ($vhsCommand) {
        Invoke-Expression $vhsCommand
        if (-not (Test-Path $ChangelogDir)) {
            New-Item -ItemType Directory -Force -Path $ChangelogDir | Out-Null
        }
        foreach ($asset in @('demo.gif', 'demo.png', 'demo_main.png', 'demo_final.png')) {
            if (Test-Path $asset) {
                Move-Item -Force $asset "$ChangelogDir\$asset"
            }
        }
    } else {
        Write-Host "Notice: 'vhs' not available. Skipping automated TUI capture." -ForegroundColor Yellow
    }
}

Write-Host "Version bump complete! Create $ChangelogDir\readme.md before committing." -ForegroundColor Yellow
