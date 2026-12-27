param([string]$Root,[string]$Action,[string]$Platform,[string]$IP,[string]$Profile)
if ([Console]::ReadLine() -ne 'go') { exit 1 }
$ErrorActionPreference = 'Stop'
# The panel reads the pipes as UTF-8; redirected pwsh output otherwise uses the
# OEM code page (CP850), turning "catálogo" into "cat�logo".
[Console]::OutputEncoding = $OutputEncoding = [Text.UTF8Encoding]::new($false)
$env:PYTHONIOENCODING = 'utf-8'
# rustup otherwise picks the toolchain from each dependency's folder; some pin
# Rust 1.57, which cannot build the Torrentio fork ("Unrecognized option: check-cfg").
if (!$env:RUSTUP_TOOLCHAIN) { $env:RUSTUP_TOOLCHAIN = 'stable' }
function Go($name) { Set-Location (Join-Path $Root $name) }
function Check { if ($LASTEXITCODE -ne 0) { throw "Command failed ($LASTEXITCODE)" } }
function Frontend {
    if (!(Test-Path node_modules/webpack/bin/webpack.js)) {
        $pm = (Get-Content package.json -Raw | ConvertFrom-Json).packageManager
        & npx --yes $pm install --frozen-lockfile; Check
    }
}
$AddonBranch = 'stremio-addon'
function NpmInstall { if (Test-Path package-lock.json) { npm ci --no-audit --no-fund } else { npm install --no-audit --no-fund }; Check }
# Dependency downloads (Dependências page). Only known ids; paths are fixed here.
if ($Action.StartsWith('dep:')) {
    switch ($Action.Substring(4)) {
        'dublantio' { Go Dublantio; NpmInstall }
        'torrentio' { Go torrentio-scraper; cargo build --release -p torrentio-addon; Check }
        'subgen' {
            Go stremio-subgen
            if (!(Test-Path .venv/Scripts/python.exe)) { python -m venv .venv; Check }
            & .venv/Scripts/python.exe -m pip install -r requirements.txt; Check
        }
        'livetv' { Go stremio-livetv; NpmInstall }
        'tv-app' {
            Go stremio-tv; Frontend
            # The TV's own streaming server is Rust cross-compiled for ARM
            # (scripts/build-tv-server.js): the musl target, cargo-zigbuild and zig.
            # Without them the LG app still installs, with the PC's server only.
            if (Get-Command rustup -ErrorAction SilentlyContinue) {
                rustup target add armv7-unknown-linux-musleabihf; Check
                if (!(Get-Command cargo-zigbuild -ErrorAction SilentlyContinue)) { cargo install --locked cargo-zigbuild; Check }
                if (!(Get-Command zig -ErrorAction SilentlyContinue)) {
                    & python -c "import ziglang" 2>$null
                    if ($LASTEXITCODE -ne 0) { python -m pip install --user ziglang; Check }
                }
            } else { Write-Output 'Rust (rustup) não encontrado: o app da LG vai sem o servidor da TV.' }
        }
        'webos' {
            # Without the tools package, create it exactly like "Preparar" does.
            if (Test-Path -LiteralPath (Join-Path $Root stremio-tv-tools)) { Go stremio-tv-tools; NpmInstall }
            else { $Action = 'clone:stremio-tv-tools' }
        }
        'streaming' {
            # Stremio's streaming server, without the Stremio desktop app: the
            # official server.js and an FFmpeg build, both pinned by SHA-256.
            # server.js goes last: its presence marks a complete install.
            $dir = Join-Path $Root 'stremio-streaming-server'
            New-Item -ItemType Directory -Force -Path $dir | Out-Null
            $ProgressPreference = 'SilentlyContinue'
            function Fetch($url, $sha256, $out) {
                $part = "$out.part"
                Write-Output "Downloading $url"
                Invoke-WebRequest -Uri $url -OutFile $part
                $got = (Get-FileHash -Algorithm SHA256 -LiteralPath $part).Hash
                if ($got -ne $sha256) { Remove-Item -LiteralPath $part; throw "SHA-256 mismatch for ${url}: $got" }
                Move-Item -Force -LiteralPath $part -Destination $out
            }
            if (!(Test-Path -LiteralPath "$dir\ffmpeg.exe") -or !(Test-Path -LiteralPath "$dir\ffprobe.exe")) {
                $zip = Join-Path $dir 'ffmpeg.zip'
                $unpack = Join-Path $dir 'ffmpeg-unpack'
                Fetch 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip' 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd' $zip
                if (Test-Path -LiteralPath $unpack) { Remove-Item -Recurse -Force -LiteralPath $unpack }
                Expand-Archive -LiteralPath $zip -DestinationPath $unpack
                foreach ($name in 'ffmpeg.exe', 'ffprobe.exe') {
                    $found = Get-ChildItem -LiteralPath $unpack -Recurse -Filter $name | Select-Object -First 1
                    if (!$found) { throw "$name missing from the FFmpeg archive" }
                    Move-Item -Force -LiteralPath $found.FullName -Destination (Join-Path $dir $name)
                }
                Remove-Item -Recurse -Force -LiteralPath $unpack, $zip
            }
            Fetch 'https://dl.strem.io/server/v4.24.0/desktop/server.js' '431c914f621ce945dfd5384232cb85705f27e53e7ad931c2e18a967dfcdae52b' (Join-Path $dir 'server.js')
        }
        'tizen' {
            $sdk = if ($env:TIZEN_STUDIO) { $env:TIZEN_STUDIO } else { 'C:\tizen-studio' }
            if (Test-Path -LiteralPath "$sdk\tools\ide\bin\tizen.bat") { Write-Output "Tizen CLI already installed: $sdk"; exit 0 }
            if (Test-Path -LiteralPath $sdk) { throw "Destination already exists: $sdk" }
            $version = '6.1'
            $name = "web-cli_Tizen_Studio_${version}_windows-64.exe"
            $url = "https://download.tizen.org/sdk/Installer/tizen-studio_$version/$name"
            $installer = Join-Path ([System.IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N') + '-' + $name)
            Write-Output "Downloading $url (~280 MB)"
            $ProgressPreference = 'SilentlyContinue'
            try {
                Invoke-WebRequest -Uri $url -OutFile $installer
                Write-Output "Installing Tizen CLI in $sdk"
                & $installer --accept-license $sdk; Check
            } finally { Remove-Item -LiteralPath $installer -ErrorAction SilentlyContinue }
            if (!(Test-Path -LiteralPath "$sdk\tools\ide\bin\tizen.bat")) { throw 'Tizen CLI not found after installation' }
            Write-Output "Tizen CLI installed: $sdk"
        }
        default { throw 'Unknown dependency' }
    }
    if (!$Action.StartsWith('clone:')) { Write-Output 'Dependency ready.'; exit 0 }
}
# Only known projects can be cloned; never derive paths from arbitrary input.
if ($Action.StartsWith('clone:')) {
    $project = $Action.Substring(6)
    $projects = @('stremio-tv', 'stremio-web', 'torrentio-scraper',
        'stremio-subgen', 'tv-2008-2016', 'stremio-mobile',
        'stremio-livetv', 'Dublantio', 'stremio-native', 'stremio-core', 'stremio-tv-tools')
    if ($project -cnotin $projects) { throw 'Unknown clone project' }
    $destination = Join-Path $Root $project
    if (Test-Path -LiteralPath $destination) { throw "Destination already exists: $destination" }
    if (!(Test-Path -LiteralPath $Root -PathType Container)) { throw 'Workspace does not exist' }
    $staging = Join-Path $Root ('.clone-' + $project + '-' + [guid]::NewGuid().ToString('N'))
    $url = "https://github.com/batatinhafcbatatinha-pixel/$project.git"
    $tag = $null
    if ($project -eq 'tv-2008-2016') { $tag = $AddonBranch }
    if ($project -eq 'stremio-core') {
        $url = 'https://github.com/Stremio/stremio-core.git'
        # The TV build (build-core-legacy.js) needs the tag of the core version stremio-tv uses.
        $tvPackage = Join-Path $Root 'stremio-tv/package.json'
        if (Test-Path -LiteralPath $tvPackage) {
            $version = (Get-Content -LiteralPath $tvPackage -Raw | ConvertFrom-Json).dependencies.'@stremio/stremio-core-web'
            if ($version -match '^\d+\.\d+\.\d+$') { $tag = "stremio-core-web-v$version" }
        }
    }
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
        $cloneArgs = @('clone', '--progress', '--recurse-submodules')
        if ($tag) { $cloneArgs += @('--branch', $tag) }
        Write-Output "Cloning $url $tag"
        & git @cloneArgs -- $url $staging
        Check
    } else {
        # HEAD follows the default branch, including repositories that still use master.
        $archiveUrl = $url.Substring(0, $url.Length - 4) + $(if ($project -eq 'tv-2008-2016') { "/archive/refs/heads/$tag.zip" } elseif ($tag) { "/archive/refs/tags/$tag.zip" } else { '/archive/HEAD.zip' })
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
 'Subgen' { Go stremio-subgen; $env:SUBGEN_PORT='7861'; $ff = Join-Path $Root 'stremio-streaming-server\ffmpeg.exe'; if (!$env:SUBGEN_FFMPEG -and !(Get-Command ffmpeg -ErrorAction SilentlyContinue) -and (Test-Path $ff)) { $env:SUBGEN_FFMPEG = $ff }; if (!(Test-Path .venv/Scripts/python.exe)) { python -m venv .venv; Check; & .venv/Scripts/python.exe -m pip install -r requirements.txt; Check }; & .venv/Scripts/python.exe -m subgen; Check }
 'Live TV' { Go stremio-livetv; $env:PORT='7862'; node src/server.js; Check }
 'Streaming' {
  $dir = Join-Path $Root 'stremio-streaming-server'
  if (!(Test-Path -LiteralPath "$dir\server.js")) { throw 'Servidor de streaming não instalado: baixe-o em Dependências.' }
  # server.js makes the frame strip and converts formats with these.
  $env:FFMPEG_BIN = Join-Path $dir 'ffmpeg.exe'; $env:FFPROBE_BIN = Join-Path $dir 'ffprobe.exe'
  Set-Location -LiteralPath $dir
  Write-Output "Servidor de streaming: http://<ip-do-pc>:11470 (o app da TV instalado pelo painel já vem com este endereço)"
  # The phone app's tuning (stremio-mobile), when that project is here:
  # speed limits yield to playback, late blocks the player waits on are raced.
  $tuning = Join-Path $Root 'stremio-mobile\android\app\src\streaming-server\server-tuning.js'
  if (Test-Path -LiteralPath $tuning) { $env:STREMIO_SERVER_JS = Join-Path $dir 'server.js'; node $tuning } else { node server.js }
  Check
 }
 'TV 2008-2016' {
    Go tv-2008-2016
    # The Stremio addon lives on the stremio-addon branch; main is the standalone web TV.
    if ((Test-Path .git) -and (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) {
        $branch = (& git branch --show-current).Trim()
        if ($branch -ne $AddonBranch) {
            if (& git status --porcelain) { throw "tv-2008-2016 is on '$branch' with local changes; commit or stash them so the panel can switch to $AddonBranch" }
            Write-Output "Switching tv-2008-2016 from '$branch' to $AddonBranch"
            & git fetch origin $AddonBranch; Check
            if (& git branch --list $AddonBranch) { & git checkout $AddonBranch } else { & git checkout -b $AddonBranch --track "origin/$AddonBranch" }
            Check
        }
        & git pull --ff-only --quiet
        if ($LASTEXITCODE -ne 0) { Write-Output 'warning: could not update tv-2008-2016; running the local copy' }
    }
    python -c "import yt_dlp" 2>$null
    if ($LASTEXITCODE -ne 0) { Write-Output 'Installing yt-dlp'; python -m pip install --user -U yt-dlp; Check }
    python -u servidor.py 8008; Check
 }
 'apk' { Go stremio-mobile/android; & .\gradlew.bat assembleRelease --no-daemon --console=plain; Check; $files = @(Get-ChildItem app/build/outputs/apk/release/*.apk); if (!$files) { throw 'APK not found' }; $files.FullName }
 'zip' { Go stremio-native; & .\package.ps1; Check; if (!(Test-Path dist/stremio-native-windows-x64.zip)) { throw 'ZIP not found' }; (Resolve-Path dist/stremio-native-windows-x64.zip).Path }
 'tv' {
    $parsed = [System.Net.IPAddress]::Parse($IP)

    if ($parsed.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) {
        throw 'IPv4 expected'
    }

    Go stremio-tv
    # The app comes with this PC's streaming server address filled in (the
    # address on the route to the TV); its Settings can still change it.
    try {
        $pcIp = @(Find-NetRoute -RemoteIPAddress $IP -ErrorAction Stop | Where-Object { $_.IPAddress } | Select-Object -First 1).IPAddress
        if ($pcIp) { $env:PC_SERVER_URL = "http://${pcIp}:11470/"; Write-Output "Servidor do PC para a TV: $env:PC_SERVER_URL" }
    } catch { Write-Output 'Endereço do PC não encontrado; informe-o na TV em Configurações.' }
    Frontend

    if (!(Test-Path core-legacy/stremio_core_web_bg.wasm)) {
        node scripts/build-core-legacy.js (Join-Path $Root stremio-core)
        Check
    }

    if ($Platform -eq 'LG webOS') {
        $local = Join-Path $Root stremio-tv-tools
        $bin = Join-Path $local 'node_modules/.bin'

        if (!(Test-Path "$bin/ares-install.cmd")) {
            Push-Location $local
            try {
                npm ci
                Check
            } finally {
                Pop-Location
            }
        }

        $env:PATH = "$bin;$env:PATH"

        $alias = 'stremio-' + $IP.Replace('.', '-')

        Write-Host "[webOS] Checking registered devices..."

        $listing = ares-setup-device --list | Out-String
        Check

        $escapedAlias = [regex]::Escape($alias)

        if ($listing -notmatch "(?m)^\s*\*?\s*$escapedAlias(?:\s|$)") {
            Write-Host "[webOS] Registering TV at $IP..."

            ares-setup-device --add $alias `
                -i "host=$IP" `
                -i "port=9922" `
                -i "username=prisoner"

            Check
        }

        Write-Host "[webOS] Testing SSH connection..."

        ares-novacom --device $alias --run "echo connected"

        if ($LASTEXITCODE -ne 0) {
            if ($env:TV_CODE -notmatch '^[a-zA-Z0-9]{6}$') {
                throw 'Invalid LG code'
            }

            Write-Host "[webOS] Requesting SSH private key..."
            Write-Host "[webOS] Developer Mode and Key Server must be ON."

            $env:TV_CODE | ares-novacom --device $alias --getkey

            if ($LASTEXITCODE -ne 0) {
                throw 'Failed to retrieve SSH key. Check TV IP, Developer Mode, Key Server and passphrase.'
            }

            ares-setup-device --modify $alias `
                -i "privatekey=${alias}_webos" `
                -i "passphrase=$env:TV_CODE"

            Check

            Write-Host "[webOS] Verifying SSH authentication..."

            ares-novacom --device $alias --run "echo connected"
            Check
        }

        Write-Host "[webOS] Building application..."

        # The 2018-2019 LGs (webOS 4) need a lighter package of their own.
        $system = ares-device --system-info --device $alias | Out-String
        if ($system -match '(?m)^\s*sdkVersion\s*:\s*4\.') {
            Write-Host "[webOS] webOS 4 TV: using its lighter package."
            node scripts/build-webos.js --webos4
            Check
            $pkg = @(Get-ChildItem 'dist-webos4/*.ipk')
        } else {
            node scripts/build-webos.js
            Check
            $pkg = @(Get-ChildItem 'dist-webos/*.ipk')
        }

        if ($pkg.Count -ne 1) {
            throw 'Expected a single IPK'
        }

        Write-Host "[webOS] Installing $($pkg[0].Name)..."

        ares-install --device $alias $pkg[0].FullName
        Check

        Write-Host "[webOS] Launching Stremio..."

        ares-launch --device $alias io.github.batatinha.stremiotv
        Check

        Write-Host "[webOS] Installation completed successfully."
    } else {
        if ($Profile -and $Profile -notmatch '^[\w .-]+$') {
            throw 'Invalid profile'
        }

        $env:TIZEN_PROFILE = $Profile

        $sdk = if ($env:TIZEN_STUDIO) {
            $env:TIZEN_STUDIO
        } else {
            'C:\tizen-studio'
        }

        $env:PATH += ";$sdk\tools;$sdk\tools\ide\bin"

        Write-Host "[Tizen] Building application..."

        node scripts/build-tizen.js
        Check

        $serial = "${IP}:26101"

        Write-Host "[Tizen] Connecting to $serial..."

        sdb connect $serial
        Check

        Write-Host "[Tizen] Installing application..."

        tizen install -s $serial -n StremioTV.wgt -- (Join-Path (Get-Location) dist-tizen)
        Check

        Write-Host "[Tizen] Installation completed successfully."
    }
}
 default { throw 'Unknown operation' }
}


