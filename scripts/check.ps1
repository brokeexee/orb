# Everything CI runs, in the same order. Windows PowerShell version of check.sh.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Step($name, [scriptblock]$body) {
    Write-Host "== $name"
    & $body
    if ($LASTEXITCODE -ne 0) { throw "$name failed" }
}

Step 'format'      { cargo fmt --all -- --check }
Step 'lint'        { cargo clippy --workspace --all-targets -- -D warnings }
Step 'test'        { cargo test --workspace }
Step 'cross-check' { python analysis/crosscheck.py }
Step 'audit-check' { python analysis/audit_check.py }

Write-Host '== data is current'
$fresh = (cargo run --quiet --package orb-cli -- export) -join "`n"
$stored = ((Get-Content data/reference-cluster.csv) -join "`n")
if ($fresh -ne $stored) { throw 'data/reference-cluster.csv is out of date; run scripts/regenerate-data' }

Write-Host 'all checks passed'

