$ErrorActionPreference = 'Continue'
$harnesses = @('opencode', 'agy', 'muse', 'gemini', 'claude', 'codex', 'pwsh', 'code-scaffold')

foreach ($cmd in $harnesses) {
    Write-Output "========================================"
    $found = Get-Command $cmd -ErrorAction SilentlyContinue
    if (-not $found) {
        Write-Output "HARNESS: $cmd -> NOT INSTALLED"
        continue
    }
    Write-Output "HARNESS: $cmd -> $($found.Source)"
    try {
        & $cmd --version 2>&1 | Select-Object -First 3
    } catch {
        Write-Output "Version probe failed: $_"
    }
    try {
        & $cmd --help 2>&1 | Select-Object -First 45
    } catch {
        Write-Output "Help probe failed: $_"
    }
}
