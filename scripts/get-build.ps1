# Downloads the Windows test programs from the newest passing CI run of a
# pull request, or of main when no number is given, into
# Downloads\Apps\battlebook-<commit>, and prints each exe's SHA-256.
#
#   scripts\get-build.ps1 -Pr <number>
#   scripts\get-build.ps1
param([int]$Pr)

$ErrorActionPreference = 'Stop'
$repo = 'Invalidity/BattleBook'

$sha = if ($Pr) {
    gh pr view $Pr --repo $repo --json headRefOid -q .headRefOid
} else {
    gh api "repos/$repo/commits/main" -q .sha
}
$short = $sha.Substring(0, 7)
$run = gh run list --repo $repo --workflow ci.yml --commit $sha --status success --limit 1 --json databaseId -q '.[0].databaseId'
if (-not $run) {
    throw "No passing CI run for $short yet. Check the Actions tab, then try again."
}

$dest = Join-Path $HOME "Downloads\Apps\battlebook-$short"
if (Test-Path $dest) {
    throw "$dest already exists. Delete or rename it to download again."
}
gh run download $run --repo $repo --dir $dest
if ($LASTEXITCODE -ne 0) { throw "gh run download failed for run $run." }

Get-ChildItem $dest -Recurse -Filter *.exe | ForEach-Object {
    $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$hash  $($_.FullName.Substring($dest.Length + 1))"
}
"Saved to $dest"
