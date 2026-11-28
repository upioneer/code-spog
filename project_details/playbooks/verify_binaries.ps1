param(
    [ValidateSet('debug', 'release', 'all')]
    [string]$Profile = 'release'
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $repoRoot

$isWin = $IsWindows -or ($PSVersionTable.Platform -match 'Win') -or ($env:OS -match 'Windows')
$ext = if ($isWin) { '.exe' } else { '' }

$srcFiles = @()
if (Test-Path 'Cargo.toml') { $srcFiles += Get-Item 'Cargo.toml' }
if (Test-Path 'build.rs') { $srcFiles += Get-Item 'build.rs' }
if (Test-Path 'src') { $srcFiles += Get-ChildItem -Path 'src' -Recurse -File }
$newestSrcUtc = ($srcFiles | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1).LastWriteTimeUtc

$profilesToCheck = if ($Profile -eq 'all') { @('debug', 'release') } else { @($Profile) }
$failed = $false

foreach ($prof in $profilesToCheck) {
    $dir = Join-Path $repoRoot "target\$prof"
    $binMain = Join-Path $dir "code-spog$ext"
    $binAlias = Join-Path $dir "spog$ext"

    Write-Host "=== Verifying dual-binary parity ($prof) ===" -ForegroundColor Cyan

    if ((-not (Test-Path $binMain)) -or (-not (Test-Path $binAlias))) {
        Write-Host "FAIL [$prof]: Missing executable(s). code-spog=$($binMain) spog=$($binAlias)" -ForegroundColor Red
        $failed = $true
        continue
    }

    $itemMain = Get-Item $binMain
    $itemAlias = Get-Item $binAlias

    if (($itemMain.LastWriteTimeUtc -lt $newestSrcUtc) -or ($itemAlias.LastWriteTimeUtc -lt $newestSrcUtc)) {
        Write-Host "FAIL [$prof]: Stale binary detected (older than newest source file $newestSrcUtc)." -ForegroundColor Red
        Write-Host "  code-spog: $($itemMain.LastWriteTimeUtc)"
        Write-Host "  spog:      $($itemAlias.LastWriteTimeUtc)"
        $failed = $true
        continue
    }

    $deltaSeconds = [Math]::Abs(($itemMain.LastWriteTimeUtc - $itemAlias.LastWriteTimeUtc).TotalSeconds)
    if ($deltaSeconds -gt 30) {
        Write-Host "FAIL [$prof]: Binary timestamp drift of $([Math]::Round($deltaSeconds, 1))s (> 30s) between code-spog and spog." -ForegroundColor Red
        Write-Host "  code-spog: $($itemMain.LastWriteTimeUtc) ($($itemMain.Length) bytes)"
        Write-Host "  spog:      $($itemAlias.LastWriteTimeUtc) ($($itemAlias.Length) bytes)"
        $failed = $true
        continue
    }

    $vMain = (& $binMain --version 2>&1 | Out-String).Trim()
    $cMain = $LASTEXITCODE
    $vAlias = (& $binAlias --version 2>&1 | Out-String).Trim()
    $cAlias = $LASTEXITCODE

    $jMain = (& $binMain --version-json 2>&1 | Out-String).Trim()
    $jcMain = $LASTEXITCODE
    $jAlias = (& $binAlias --version-json 2>&1 | Out-String).Trim()
    $jcAlias = $LASTEXITCODE

    if (($cMain -ne 0) -or ($cAlias -ne 0) -or ($jcMain -ne 0) -or ($jcAlias -ne 0)) {
        Write-Host "FAIL [$prof]: --version or --version-json exited non-zero." -ForegroundColor Red
        $failed = $true
        continue
    }

    if (($vMain -ne $vAlias) -or ($jMain -ne $jAlias) -or ([string]::IsNullOrWhiteSpace($vMain))) {
        Write-Host "FAIL [$prof]: Version output mismatch between binaries." -ForegroundColor Red
        Write-Host "  code-spog: $vMain | $jMain"
        Write-Host "  spog:      $vAlias | $jAlias"
        $failed = $true
        continue
    }

    Write-Host "PASS [$prof]: $vMain | $jMain" -ForegroundColor Green
    Write-Host "  code-spog: $($itemMain.Length) bytes @ $($itemMain.LastWriteTimeUtc)"
    Write-Host "  spog:      $($itemAlias.Length) bytes @ $($itemAlias.LastWriteTimeUtc)"
}

if ($failed) {
    exit 1
}
