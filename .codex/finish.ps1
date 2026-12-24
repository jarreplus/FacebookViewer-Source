param([string]$Prepare)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
function Read-GitValue {
    $value = & git @args
    if ($LASTEXITCODE -ne 0) { throw "git $args failed" }
    return $value
}
$pending = Read-GitValue rev-parse --git-path codex-pending.json
if ($Prepare) {
    Read-GitValue diff --cached --check
    $plan = @{head = Read-GitValue rev-parse HEAD; tree = Read-GitValue write-tree; message = $Prepare}
    $plan | ConvertTo-Json | Set-Content -LiteralPath $pending -Encoding UTF8
    exit 0
}
if (!(Test-Path -LiteralPath $pending)) { '{}'; exit 0 }
$plan = Get-Content -Raw -LiteralPath $pending -Encoding UTF8 | ConvertFrom-Json
if ($plan.head -ne (Read-GitValue rev-parse HEAD) -or $plan.tree -ne (Read-GitValue write-tree)) {
    '{"systemMessage":"Commit skipped. HEAD or staged files changed."}'
    exit 0
}
foreach ($state in 'MERGE_HEAD','CHERRY_PICK_HEAD','REVERT_HEAD','rebase-merge','rebase-apply') {
    if (Test-Path -LiteralPath (Read-GitValue rev-parse --git-path $state)) {
        '{"systemMessage":"Commit skipped during a Git operation."}'
        exit 0
    }
}
Read-GitValue commit --quiet -m $plan.message | Out-Null
Remove-Item -LiteralPath $pending
'{}'
