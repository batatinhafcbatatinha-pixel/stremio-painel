"""Comandos dos checkouts locais. Executado pelo painel em um processo por operação."""
import ipaddress
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys

PROJECTS = {
    "stremio-tv": "scripts/build-webos.js", "stremio-web": "webpack.config.js",
    "torrentio-scraper": "addon/Cargo.toml", "stremio-tv-tools": "package.json",
    "stremio-subgen": "subgen/__main__.py", "tv-2008-2016": "servidor.py",
    "stremio-mobile": "android/gradlew.bat", "stremio-core": "stremio-core-web/Cargo.toml",
    "stremio-livetv": "src/server.js", "Dublantio": "server.js",
    "stremio-shell-ng": "scripts/fork-assets.ps1",
}
SERVICES = {
    "Dublantio": ("Dublantio", 7001),
    "Torrentio": ("torrentio-scraper", 7000),
    "Subgen": ("stremio-subgen", 7861),
    "Live TV": ("stremio-livetv", 7862),
    "TV 2008–2016": ("tv-2008-2016", 8008),
}


def discover(root):
    return {name: root / name for name, marker in PROJECTS.items() if (root / name / marker).is_file()}


def tool(name):
    path = shutil.which(name)
    if not path:
        raise ValueError(f"Instale {name} e inclua o executável no PATH.")
    return path


def run(folder, args, **kw):
    print(f"› {Path(args[0]).name} · {folder.name}", flush=True)
    return subprocess.run(list(map(str, args)), cwd=folder, check=True, **kw)


def frontend(folder):
    if not (folder / "node_modules/webpack/bin/webpack.js").exists():
        version = json.loads((folder / "package.json").read_text())["packageManager"]
        run(folder, [tool("npx"), "--yes", version, "install", "--frozen-lockfile"])


def package(root, action):
    projects = discover(root)
    if action == "apk":
        android = projects["stremio-mobile"] / "android"
        run(android, [android / "gradlew.bat", "assembleRelease", "--no-daemon", "--console=plain"])
        outputs = list((android / "app/build/outputs/apk/release").glob("*.apk"))
    else:
        web, shell = projects["stremio-web"], projects["stremio-shell-ng"]
        frontend(web)
        run(web, [tool("npm"), "run", "build"])
        run(shell, [tool("cargo"), "build", "--release"], env={**os.environ, "CARGO_TARGET_DIR": str(shell / "target")})
        # The fork's script owns these generated folders (and recreates them).
        for rel in ("web", "dist/StremioFork", "dist/StremioFork-portable.zip"):
            if not (shell / rel).resolve().is_relative_to(shell.resolve()):
                raise ValueError(f"Saída fora do projeto: {rel}")
        run(shell, [tool("pwsh"), "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                    shell / PROJECTS["stremio-shell-ng"], "-WebBuild", web / "build", "-Package"])
        outputs = [shell / "dist/StremioFork-portable.zip"]
    if not outputs or not all(p.is_file() and p.stat().st_size for p in outputs):
        raise ValueError("O build terminou sem gerar o pacote esperado.")
    for output in outputs:
        print(f"Pacote: {output}", flush=True)


def prepare_tv(root, platform):
    projects = discover(root)
    tv = projects["stremio-tv"]
    frontend(tv)
    if not (tv / "core-legacy/stremio_core_web_bg.wasm").exists():
        run(tv, [tool("node"), "scripts/build-core-legacy.js", projects["stremio-core"]])
    if platform == "LG webOS":
        if "stremio-tv-tools" in projects:
            local = projects["stremio-tv-tools"]
            if not shutil.which("ares-install") and not (local / "node_modules/.bin/ares-install.cmd").exists():
                run(local, [tool("npm"), "ci"])
            os.environ["PATH"] = str(local / "node_modules/.bin") + os.pathsep + os.environ["PATH"]
        tool("ares-install")
        run(tv, [tool("node"), "scripts/build-webos.js"])
        packages = list((tv / "dist-webos").glob("*.ipk"))
    else:
        # The upstream build invokes its profile name via a shell.
        if not re.fullmatch(r"[\w .-]+", os.environ.get("TIZEN_PROFILE") or "default"):
            raise ValueError("Use um nome simples para o perfil Tizen.")
        run(tv, [tool("node"), "scripts/build-tizen.js"])
        packages = [tv / "dist-tizen/StremioTV.wgt"]
    if len(packages) != 1 or not packages[0].is_file():
        raise ValueError("Pacote da TV ausente. Verifique o SDK e o perfil de assinatura.")
    return packages[0]


def install(root, platform, address, code):
    ip = str(ipaddress.IPv4Address(address.strip()))
    if platform == "LG webOS" and not re.fullmatch(r"[A-Za-z0-9]{6}", code):
        raise ValueError("Digite os seis caracteres exibidos no Developer Mode da LG.")
    if platform == "Samsung Tizen":
        sdk = Path(os.environ.get("TIZEN_STUDIO", r"C:\tizen-studio")) / "tools"
        os.environ["PATH"] += os.pathsep + str(sdk) + os.pathsep + str(sdk / "ide/bin")
        tool("sdb")
        tool("tizen")
    pkg = prepare_tv(root, platform)
    if platform == "LG webOS":
        alias = "stremio-" + ip.replace(".", "-")
        listing = run(root, [tool("ares-setup-device"), "--list"], capture_output=True).stdout.decode(errors="replace")
        if not any(line.split()[:1] == [alias] for line in listing.splitlines()):
            run(root, [tool("ares-setup-device"), "--add", alias, "-i", f"host={ip}", "-i", "port=9922", "-i", "username=prisoner"])
        run(root, [tool("ares-novacom"), "--device", alias, "--getkey"], input=(code+"\n").encode(), timeout=60)
        run(root, [tool("ares-install"), "--device", alias, pkg])
    else:
        serial = ip + ":26101"
        run(root, [tool("sdb"), "connect", serial])
        run(pkg.parent, [tool("tizen"), "install", "-s", serial, "-n", pkg.name, "--", pkg.parent])


def serve(root, name, database):
    project, port = SERVICES[name]
    folder = discover(root)[project]
    with socket.socket() as sock:
        sock.settimeout(.3)
        if sock.connect_ex(("127.0.0.1", port)) == 0:
            raise ValueError(f"Porta {port} já está ocupada.")
    env = {**os.environ, "PORT": str(port)}
    if name == "Dublantio":
        if not (folder / "node_modules/express").exists():
            run(folder, [tool("npm"), "ci"])
        args = [tool("node"), "server.js"]
    elif name == "Live TV":
        args = [tool("node"), "src/server.js"]
    elif name == "Torrentio":
        folder /= "addon"
        if not database:
            raise ValueError("Informe a DATABASE_URI do PostgreSQL do fork.")
        env.update(DATABASE_URI=database, STATIC_DIR="static")
        args = [tool("cargo"), "run", "--release", "-p", "torrentio-addon"]
    elif name == "Subgen":
        python = folder / ".venv/Scripts/python.exe"
        if not python.exists():
            run(folder, [sys.executable, "-m", "venv", ".venv"])
            run(folder, [python, "-m", "pip", "install", "-r", "requirements.txt"])
        env["SUBGEN_PORT"] = str(port)
        args = [python, "-m", "subgen"]
    else:
        import importlib.util
        if not importlib.util.find_spec("yt_dlp"):
            run(folder, [sys.executable, "-m", "pip", "install", "--user", "yt-dlp"])
        args = [sys.executable, "-u", "servidor.py", str(port)]
    run(folder, args, env=env)


def execute(request):
    root = Path(request["root"]).resolve(strict=True)
    action = request["action"]
    if action in SERVICES:
        serve(root, action, request.get("database") or os.getenv("DATABASE_URI"))
    elif action == "tv":
        if request.get("profile"):
            os.environ["TIZEN_PROFILE"] = request["profile"]
        install(root, request["platform"], request["ip"], request["code"])
    elif action in {"apk", "zip"}:
        package(root, action)
    else:
        raise ValueError("Operação desconhecida.")


if __name__ == "__main__":
    try:
        execute(json.loads(sys.stdin.buffer.readline()))
    except KeyError as exc:
        sys.exit(f"Projeto ou configuração ausente: {exc}")
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        sys.exit(str(exc))
