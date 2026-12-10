param([string]$Scenario, [string]$Root)
$ErrorActionPreference = 'Stop'

if ($Scenario) {
    # Mock only external commands; run the real worker and ZIP extraction.
    function Get-Command {
        param($Name, $CommandType, $ErrorAction)
        if ($Name -ne 'git') { throw "Unexpected command: $Name" }
        if ($Scenario -in @('git', 'git-failure')) { 'git.exe' }
    }
    function git {
        if ($Scenario -eq 'git-failure') { $global:LASTEXITCODE = 1; return }
        if ($args[0] -ne 'clone' -or $args[2] -ne '--recurse-submodules') { throw 'Clone arguments changed' }
        New-Item -ItemType Directory -Path $args[-1] | Out-Null
        Set-Content -LiteralPath (Join-Path $args[-1] 'cloned.txt') -Value 'git'
        $global:LASTEXITCODE = 0
    }
    function Invoke-WebRequest {
        param($Uri, $OutFile)
        if ($Scenario -ne 'no-git') { throw 'Download must only run without Git' }
        if ($Uri -ne 'https://github.com/batatinhafcbatatinha-pixel/Dublantio/archive/HEAD.zip') {
            throw "Unexpected download URL: $Uri"
        }
        $fixture = Join-Path $Root 'fixture/Dublantio-main'
        New-Item -ItemType Directory -Path $fixture -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $fixture 'package.json') -Value '{"name":"fixture"}'
        Compress-Archive -LiteralPath $fixture -DestinationPath $OutFile
    }
    & "$PSScriptRoot/../worker.ps1" -Root $Root -Action 'clone:Dublantio'
    exit $LASTEXITCODE
}

$testRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('stremio-download-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot | Out-Null
foreach ($case in @('no-git', 'git', 'git-failure', 'existing')) {
    $workspace = Join-Path $testRoot $case
    New-Item -ItemType Directory -Path $workspace | Out-Null
    $destination = Join-Path $workspace 'Dublantio'
    if ($case -eq 'existing') {
        New-Item -ItemType Directory -Path $destination | Out-Null
        Set-Content -LiteralPath (Join-Path $destination 'keep.txt') -Value 'keep'
    }
    $output = 'go' | & pwsh -NoProfile -File $PSCommandPath -Scenario $case -Root $workspace 2>&1
    $success = $LASTEXITCODE -eq 0
    if ($success -ne ($case -in @('no-git', 'git'))) { throw "Unexpected result for ${case}: $output" }
    switch ($case) {
        'no-git' {
            if (!(Test-Path -LiteralPath (Join-Path $destination 'package.json'))) { throw 'Archive not flattened' }
            if (@(Get-ChildItem -LiteralPath $workspace -Filter '.clone-*').Count) { throw 'Temporary files remain' }
        }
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
