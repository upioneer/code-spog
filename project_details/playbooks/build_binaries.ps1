param(
    [ValidateSet('debug', 'release', 'all')]
    [string]$Profile = 'all'
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $repoRoot

$isWin = ($IsWindows -or ($PSVersionTable.Platform -match 'Win') -or ($env:OS -match 'Windows'))
$ext = if ($isWin) { '.exe' } else { '' }

function Clear-StaleDir {
    param([string]$StaleDir)
    if (-not (Test-Path $StaleDir)) {
        return @()
    }
    $remaining = @()
    foreach ($item in (Get-ChildItem -Path $StaleDir -File -ErrorAction SilentlyContinue)) {
        try {
            Remove-Item -Path $item.FullName -Force -ErrorAction Stop
        } catch {
            $remaining += $item.Name
        }
    }
    return $remaining
}

$profilesToBuild = if ($Profile -eq 'all') { @('debug', 'release') } else { @($Profile) }

foreach ($prof in $profilesToBuild) {
    Write-Host "=== Hot-swap build ($prof) ===" -ForegroundColor Cyan

    $profDir = Join-Path $repoRoot "target\$prof"
    $depsDir = Join-Path $profDir 'deps'
    $staleDir = Join-Path $profDir '.stale'

    if (Test-Path $profDir) {
        if (-not (Test-Path $staleDir)) {
            New-Item -ItemType Directory -Path $staleDir -Force | Out-Null
        }
        $null = Clear-StaleDir -StaleDir $staleDir

        $stamp = "$([DateTime]::UtcNow.ToString('yyyyMMddHHmmssfff'))-$PID"
        $candidates = @(
            @{ Tag = 'bin_code-spog'; Path = (Join-Path $profDir "code-spog$ext") },
            @{ Tag = 'bin_spog'; Path = (Join-Path $profDir "spog$ext") },
            @{ Tag = 'deps_code_spog'; Path = (Join-Path $depsDir "code_spog$ext") },
            @{ Tag = 'deps_spog'; Path = (Join-Path $depsDir "spog$ext") }
        )

        foreach ($entry in $candidates) {
            if (Test-Path $entry.Path) {
                $dest = Join-Path $staleDir "$($entry.Tag).$stamp$ext"
                Move-Item -Path $entry.Path -Destination $dest -Force
            }
        }
    }

    # Cargo reports progress on stderr, which Windows PowerShell 5.1 turns into a
    # terminating error while $ErrorActionPreference is 'Stop'. Relax it for the
    # native call only; exit-code propagation below still enforces failure.
    $prevEAP = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        if ($prof -eq 'release') {
            cargo build --release --bins
        } else {
            cargo build --bins
        }
    } finally {
        $ErrorActionPreference = $prevEAP
    }
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $lockedLeftovers = Clear-StaleDir -StaleDir $staleDir
    if ($lockedLeftovers.Count -gt 0) {
        Write-Host "Notice [$prof]: Preserved active in-memory image(s) in $staleDir ($($lockedLeftovers.Count) file(s)); restart or open a new terminal to use the new build." -ForegroundColor Yellow
    }

    & (Join-Path $PSScriptRoot 'verify_binaries.ps1') -Profile $prof
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}
