param([string]$Scenario, [string]$Root)
$ErrorActionPreference = 'Stop'

if ($Scenario) {
    # Mock only external commands; run the real worker and ZIP extraction.
    function Get-Command {
        param($Name, $CommandType, $ErrorAction)
        if ($Name -ne 'git') { throw "Unexpected command: $Name" }
        if ($Scenario -in @('git', 'git-failure', 'core-git', 'tv-git')) { 'git.exe' }
    }
    function git {
        if ($Scenario -eq 'git-failure') { $global:LASTEXITCODE = 1; return }
        if ($args[0] -ne 'clone' -or $args[2] -ne '--recurse-submodules') { throw 'Clone arguments changed' }
        if ($Scenario -eq 'core-git' -and ($args -join ' ') -notmatch '--branch stremio-core-web-v0\.68\.0 .*github\.com/Stremio/stremio-core\.git ') {
            throw "Core not cloned at the TV's version: $args"
        }
        if ($Scenario -eq 'tv-git' -and ($args -join ' ') -notmatch '--branch stremio-addon .*/tv-2008-2016\.git ') {
            throw "TV 2008-2016 not cloned from the addon branch: $args"
        }
        New-Item -ItemType Directory -Path $args[-1] | Out-Null
        Set-Content -LiteralPath (Join-Path $args[-1] 'cloned.txt') -Value 'git'
        $global:LASTEXITCODE = 0
    }
    function Invoke-WebRequest {
        param($Uri, $OutFile)
        if ($Scenario -notin @('no-git', 'core-zip', 'tv-zip')) { throw 'Download must only run without Git' }
        $expected = if ($Scenario -eq 'tv-zip') {
            'https://github.com/batatinhafcbatatinha-pixel/tv-2008-2016/archive/refs/heads/stremio-addon.zip'
        } elseif ($Scenario -eq 'core-zip') {
            'https://github.com/Stremio/stremio-core/archive/refs/tags/stremio-core-web-v0.68.0.zip'
        } else { 'https://github.com/batatinhafcbatatinha-pixel/Dublantio/archive/HEAD.zip' }
        if ($Uri -ne $expected) {
            throw "Unexpected download URL: $Uri"
        }
        $fixture = Join-Path $Root 'fixture/Dublantio-main'
        New-Item -ItemType Directory -Path $fixture -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $fixture 'package.json') -Value '{"name":"fixture"}'
        Compress-Archive -LiteralPath $fixture -DestinationPath $OutFile
    }
    $project = if ($Scenario -like 'core-*') { 'stremio-core' } elseif ($Scenario -like 'tv-*') { 'tv-2008-2016' } else { 'Dublantio' }
    & "$PSScriptRoot/../worker.ps1" -Root $Root -Action "clone:$project"
    exit $LASTEXITCODE
}

$testRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('stremio-download-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot | Out-Null
foreach ($case in @('no-git', 'git', 'git-failure', 'existing', 'core-git', 'core-zip', 'tv-git', 'tv-zip')) {
    $workspace = Join-Path $testRoot $case
    New-Item -ItemType Directory -Path $workspace | Out-Null
    $destination = Join-Path $workspace 'Dublantio'
    if ($case -like 'tv-*') { $destination = Join-Path $workspace 'tv-2008-2016' }
    if ($case -like 'core-*') {
        $destination = Join-Path $workspace 'stremio-core'
        New-Item -ItemType Directory -Path (Join-Path $workspace 'stremio-tv') | Out-Null
        Set-Content -LiteralPath (Join-Path $workspace 'stremio-tv/package.json') -Value '{"dependencies":{"@stremio/stremio-core-web":"0.68.0"}}'
    }
    if ($case -eq 'existing') {
        New-Item -ItemType Directory -Path $destination | Out-Null
        Set-Content -LiteralPath (Join-Path $destination 'keep.txt') -Value 'keep'
    }
    $output = 'go' | & pwsh -NoProfile -File $PSCommandPath -Scenario $case -Root $workspace 2>&1
    $success = $LASTEXITCODE -eq 0
    if ($success -ne ($case -notin @('git-failure', 'existing'))) { throw "Unexpected result for ${case}: $output" }
    switch ($case) {
        'no-git' {
            if (!(Test-Path -LiteralPath (Join-Path $destination 'package.json'))) { throw 'Archive not flattened' }
            if (@(Get-ChildItem -LiteralPath $workspace -Filter '.clone-*').Count) { throw 'Temporary files remain' }
        }
        { $_ -in @('core-git', 'core-zip', 'tv-git', 'tv-zip') } { if (!(Test-Path -LiteralPath $destination)) { throw 'Core not published' } }
        'git' { if (!(Test-Path -LiteralPath (Join-Path $destination 'cloned.txt'))) { throw 'Clone not used' } }
        'git-failure' { if (Test-Path -LiteralPath $destination) { throw 'Failed clone published' } }
        'existing' {
            if ((Get-Content -LiteralPath (Join-Path $destination 'keep.txt')) -ne 'keep') { throw 'Existing project changed' }
        }
    }
    Write-Output "PASS: $case"
}
# Keep the isolated fixtures for inspection; never remove user workspaces.
Write-Output "Fixtures: $testRoot"
