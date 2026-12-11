param([string]$Root,[string]$Action,[string]$Platform,[string]$IP,[string]$Profile)
if ([Console]::ReadLine() -ne 'go') { exit 1 }
$ErrorActionPreference = 'Stop'
$env:PYTHONIOENCODING = 'utf-8'
function Go($name) { Set-Location (Join-Path $Root $name) }
function Check { if ($LASTEXITCODE -ne 0) { throw "Command failed ($LASTEXITCODE)" } }
function Frontend {
    if (!(Test-Path node_modules/webpack/bin/webpack.js)) {
        $pm = (Get-Content package.json -Raw | ConvertFrom-Json).packageManager
        & npx --yes $pm install --frozen-lockfile; Check
    }
}
# Only known projects can be cloned; never derive paths from arbitrary input.
if ($Action.StartsWith('clone:')) {
    $project = $Action.Substring(6)
    $projects = @('stremio-tv', 'stremio-web', 'torrentio-scraper',
        'stremio-subgen', 'tv-2008-2016', 'stremio-mobile',
        'stremio-livetv', 'Dublantio', 'stremio-shell-ng', 'stremio-core', 'stremio-tv-tools')
    if ($project -cnotin $projects) { throw 'Unknown clone project' }
    $destination = Join-Path $Root $project
    if (Test-Path -LiteralPath $destination) { throw "Destination already exists: $destination" }
    if (!(Test-Path -LiteralPath $Root -PathType Container)) { throw 'Workspace does not exist' }
    $staging = Join-Path $Root ('.clone-' + $project + '-' + [guid]::NewGuid().ToString('N'))
    $url = "https://github.com/batatinhafcbatatinha-pixel/$project.git"
    if ($project -eq 'stremio-core') { $url = 'https://github.com/Stremio/stremio-core.git' }
    $env:GIT_TERMINAL_PROMPT = '0'
    $env:GCM_INTERACTIVE = 'Never'
    # Publish only completed projects. Interrupted downloads never appear as installed.
    if ($project -eq 'stremio-tv-tools') {
        New-Item -ItemType Directory -Path $staging | Out-Null
        Push-Location $staging
        try {
            '{"private":true,"dependencies":{"@webos-tools/cli":"^3.2.6","puppeteer-core":"^26.0.0","ws":"^8.23.1"}}' | Set-Content -LiteralPath package.json -Encoding utf8
            & npm install --no-audit --no-fund
            Check
        } finally { Pop-Location }
    } elseif (Get-Command git -CommandType Application -ErrorAction SilentlyContinue) {
        Write-Output "Cloning $url"
        & git clone --progress --recurse-submodules -- $url $staging
        Check
    } else {
        # HEAD follows the default branch, including repositories that still use master.
        $archiveUrl = $url.Substring(0, $url.Length - 4) + '/archive/HEAD.zip'
        $archive = $staging + '.zip'
        Write-Output "Git not found. Downloading $archiveUrl"
        Invoke-WebRequest -Uri $archiveUrl -OutFile $archive
        Expand-Archive -LiteralPath $archive -DestinationPath $staging
        $entries = @(Get-ChildItem -LiteralPath $staging -Force)
        if ($entries.Count -ne 1 -or !$entries[0].PSIsContainer) {
            throw 'Unexpected repository archive layout'
        }
        # GitHub wraps the repository in one directory; publish its contents directly.
        if (Test-Path -LiteralPath $destination) { throw "Destination already exists: $destination" }
        [System.IO.Directory]::Move($entries[0].FullName, $destination)
        [System.IO.Directory]::Delete($staging) # empty wrapper only
        [System.IO.File]::Delete($archive)
        Write-Output "Download completed: $destination"
        exit 0
    }
    if (Test-Path -LiteralPath $destination) { throw "Destination already exists: $destination" }
    [System.IO.Directory]::Move($staging, $destination)
    Write-Output "Clone completed: $destination"
    exit 0
}
switch ($Action) {
 'Dublantio' { Go Dublantio; $env:PORT='7001'; if (!(Test-Path node_modules/express)) { npm ci; Check }; node server.js; Check }
 'Torrentio' { Go torrentio-scraper/addon; if (!$env:DATABASE_URI) { $env:TORRENTIO_SOURCE_URL='https://torrentio.strem.fun'; Write-Output 'Torrentio Fork: catálogo público, filtros e ordenação locais.' } else { Remove-Item Env:TORRENTIO_SOURCE_URL -ErrorAction SilentlyContinue }; $env:HOST='0.0.0.0'; $env:PORT='7000'; $env:STATIC_DIR='static'; cargo run --release -p torrentio-addon; Check }
 'Subgen' { Go stremio-subgen; $env:SUBGEN_PORT='7861'; if (!(Test-Path .venv/Scripts/python.exe)) { python -m venv .venv; Check; & .venv/Scripts/python.exe -m pip install -r requirements.txt; Check }; & .venv/Scripts/python.exe -m subgen; Check }
 'Live TV' { Go stremio-livetv; $env:PORT='7862'; node src/server.js; Check }
 'TV 2008-2016' { Go tv-2008-2016; python -u servidor.py 8008; Check }
 'apk' { Go stremio-mobile/android; & .\gradlew.bat assembleRelease --no-daemon --console=plain; Check; $files = @(Get-ChildItem app/build/outputs/apk/release/*.apk); if (!$files) { throw 'APK not found' }; $files.FullName }
 'zip' { Go stremio-web; Frontend; npm run build; Check; Go stremio-shell-ng; $env:CARGO_TARGET_DIR=Join-Path (Get-Location) target; cargo build --release; Check; & .\scripts\fork-assets.ps1 -WebBuild (Join-Path $Root stremio-web/build) -Package; if (!(Test-Path dist/StremioFork-portable.zip)) { throw 'ZIP not found' }; (Resolve-Path dist/StremioFork-portable.zip).Path }
 'tv' {
    $parsed = [System.Net.IPAddress]::Parse($IP)
    if ($parsed.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) { throw 'IPv4 expected' }
    Go stremio-tv; Frontend
    if (!(Test-Path core-legacy/stremio_core_web_bg.wasm)) { node scripts/build-core-legacy.js (Join-Path $Root stremio-core); Check }
    if ($Platform -eq 'LG webOS') {
        if ($env:TV_CODE -notmatch '^[a-zA-Z0-9]{6}$') { throw 'Invalid LG code' }
        $local = Join-Path $Root stremio-tv-tools
        if (!(Get-Command ares-install -ErrorAction SilentlyContinue) -and !(Test-Path "$local/node_modules/.bin/ares-install.cmd")) { Push-Location $local; npm ci; Check; Pop-Location }
        $env:PATH = "$local/node_modules/.bin;$env:PATH"
        node scripts/build-webos.js; Check
        $pkg = @(Get-ChildItem dist-webos/*.ipk)
        if ($pkg.Count -ne 1) { throw 'Expected a single IPK' }
        $alias = 'stremio-' + $IP.Replace('.','-')
        $listing = ares-setup-device --list | Out-String
        if ($listing -notmatch "(?m)^\s*$alias\s") { ares-setup-device --add $alias -i "host=$IP" -i port=9922 -i username=prisoner; Check }
        $env:TV_CODE | ares-novacom --device $alias --getkey; Check
        ares-install --device $alias $pkg[0].FullName; Check
    } else {
        if ($Profile -and $Profile -notmatch '^[\w .-]+$') { throw 'Invalid profile' }
        $env:TIZEN_PROFILE=$Profile
        $sdk=if ($env:TIZEN_STUDIO) { $env:TIZEN_STUDIO } else { 'C:\tizen-studio' }
        $env:PATH += ";$sdk\tools;$sdk\tools\ide\bin"
        node scripts/build-tizen.js; Check
        $serial="${IP}:26101"; sdb connect $serial; Check
        tizen install -s $serial -n StremioTV.wgt -- (Join-Path (Get-Location) dist-tizen); Check
    }
 }
 default { throw 'Unknown operation' }
}


