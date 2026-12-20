//! Dependências instaláveis dos servidores e das ferramentas de TV:
//! onde ficam, como saber se estão instaladas e quanto ocupam.
use std::path::{Path, PathBuf};

pub struct Dep {
    /// Identificador aceito pelo worker em `dep:<id>`.
    pub id: &'static str,
    pub name: &'static str,
    /// Servidor ou tarefa que usa a dependência.
    pub used_by: &'static str,
    pub detail: &'static str,
    /// Projeto do workspace que precisa existir antes do download.
    pub project: Option<&'static str>,
    /// Pasta da dependência, relativa ao workspace (vazia: SDK do Tizen).
    pub dir: &'static str,
    /// Arquivo, relativo a `dir`, que indica uma instalação completa.
    pub marker: &'static str,
}

pub const TIZEN: &str = "tizen";
pub const STREAMING: &str = "streaming";

pub static DEPS: [Dep; 8] = [
    Dep { id: "dublantio", name: "Pacotes npm", used_by: "Dublantio", detail: "Node.js · npm ci", project: Some("Dublantio"), dir: "Dublantio/node_modules", marker: "express" },
    Dep { id: "torrentio", name: "Build Rust (release)", used_by: "Torrentio", detail: "Cargo · compila o torrentio-addon", project: Some("torrentio-scraper"), dir: "torrentio-scraper/target", marker: "release/torrentio-addon.exe" },
    Dep { id: "subgen", name: "Ambiente Python (.venv)", used_by: "Subgen", detail: "Python · pip install -r requirements.txt", project: Some("stremio-subgen"), dir: "stremio-subgen/.venv", marker: "Scripts/python.exe" },
    Dep { id: "livetv", name: "Pacotes npm", used_by: "Live TV", detail: "Node.js · npm", project: Some("stremio-livetv"), dir: "stremio-livetv/node_modules", marker: "" },
    Dep { id: "tv-app", name: "Pacotes do app da TV", used_by: "Instalar na TV", detail: "Frontend do stremio-tv", project: Some("stremio-tv"), dir: "stremio-tv/node_modules", marker: "webpack/bin/webpack.js" },
    Dep { id: "webos", name: "CLI LG webOS (ares)", used_by: "Instalar na TV", detail: "@webos-tools/cli via npm", project: None, dir: "stremio-tv-tools/node_modules", marker: ".bin/ares-install.cmd" },
    Dep { id: STREAMING, name: "Servidor de streaming", used_by: "Streaming", detail: "server.js 4.24.0 (dl.strem.io) + FFmpeg 9.1 · SHA-256 conferido", project: None, dir: "stremio-streaming-server", marker: "server.js" },
    Dep { id: TIZEN, name: "CLI Samsung Tizen", used_by: "Instalar na TV", detail: "Tizen Studio 6.1 web-cli · download.tizen.org", project: None, dir: "", marker: "tools/ide/bin/tizen.bat" },
];

/// Pasta do SDK do Tizen, a mesma que o worker usa para instalar na TV.
pub fn tizen_dir() -> PathBuf {
    std::env::var_os("TIZEN_STUDIO")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\tizen-studio"))
}

pub fn dir(root: &Path, dep: &Dep) -> PathBuf {
    if dep.id == TIZEN { tizen_dir() } else { root.join(dep.dir) }
}

pub fn installed(root: &Path, dep: &Dep) -> bool {
    let d = dir(root, dep);
    if dep.marker.is_empty() { d.is_dir() } else { d.join(dep.marker).exists() }
}

/// Bytes ocupados pela pasta. Links e junções não são seguidos, então pacotes
/// compartilhados (pnpm) não são contados duas vezes nem fora do workspace.
pub fn size(path: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(d) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let Ok(t) = entry.file_type() else { continue };
            if t.is_symlink() {
                continue;
            } else if t.is_dir() {
                pending.push(entry.path());
            } else if let Ok(m) = entry.metadata() {
                total += m.len();
            }
        }
    }
    Some(total)
}

/// Apaga a pasta da dependência. Recusa caminhos que não parecem a dependência
/// esperada, para nunca apagar outra coisa por engano (ex.: TIZEN_STUDIO errado).
pub fn remove(root: &Path, dep: &Dep) -> Result<(), String> {
    let d = dir(root, dep);
    if !d.is_dir() {
        return Ok(());
    }
    let looks_right = if dep.id == TIZEN {
        d.join("sdk.info").is_file() || d.join(dep.marker).is_file()
    } else if dep.id == STREAMING {
        d == root.join(dep.dir) && (d.join("server.js").is_file() || d.join("ffmpeg.exe").is_file() || d.join("ffmpeg.zip.part").is_file())
    } else {
        root.join(dep.dir.split('/').next().unwrap_or_default()).is_dir()
            && d.file_name().is_some_and(|n| matches!(n.to_str(), Some("node_modules" | "target" | ".venv")))
    };
    if !looks_right {
        return Err(format!("{} não parece ser a pasta da dependência", d.display()));
    }
    std::fs::remove_dir_all(&d).map_err(|e| format!("Falha ao remover {}: {e}", d.display()))
}

/// Tamanho legível em pt-BR, como "1,4 GB".
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 || value >= 100. {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn human_sizes() {
        assert_eq!(human(0), "0 B");
        assert_eq!(human(1536), "1,5 KB");
        assert_eq!(human(300 * 1024 * 1024), "300 MB");
        assert_eq!(human(3 * 1024 * 1024 * 1024 / 2), "1,5 GB");
    }
    #[test]
    fn size_and_remove_only_touch_the_dependency() {
        let root = std::env::temp_dir().join(format!("stremio-deps-test-{}", std::process::id()));
        let modules = root.join("Dublantio/node_modules/express");
        std::fs::create_dir_all(&modules).unwrap();
        std::fs::write(modules.join("index.js"), [0u8; 100]).unwrap();
        std::fs::write(root.join("Dublantio/server.js"), "x").unwrap();
        let dep = &DEPS[0];
        assert!(installed(&root, dep));
        assert_eq!(size(&dir(&root, dep)), Some(100));
        remove(&root, dep).unwrap();
        assert!(!installed(&root, dep));
        assert!(root.join("Dublantio/server.js").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn worker_handles_every_dependency() {
        let worker = include_str!("../worker.ps1");
        for dep in &DEPS {
            assert!(worker.contains(&format!("'{}' {{", dep.id)), "worker sem dep:{}", dep.id);
        }
    }
}
