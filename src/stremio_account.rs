
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::{
    sync::Mutex,
    thread,
    time::Duration,
};

const API: &str = "https://api.strem.io/api";
const SERVICE: &str = "StremioControlCenter";
const ACCOUNT: &str = "authKey";
const REAL_DEBRID: &str = "realDebridKey";

static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// An addon the panel installs in the account, served by one of its services.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Addon {
    pub name: &'static str,
    pub service: &'static str,
    pub port: u16,
    /// Installed with the Real-Debrid key in its configuration path.
    pub debrid: bool,
}

const fn addon(name: &'static str, service: &'static str, port: u16, debrid: bool) -> Addon {
    Addon { name, service, port, debrid }
}

/// The Torrentio service serves both: the plain addon at /manifest.json and the
/// Real-Debrid one at /realdebrid=KEY/manifest.json, each its own entry in the account.
pub const ADDONS: [Addon; 6] = [
    addon("Dublantio", "Dublantio", 7001, false),
    addon("Torrentio Fork", "Torrentio", 7000, false),
    addon("Torrentio Fork RD", "Torrentio", 7000, true),
    addon("Subgen", "Subgen", 7861, false),
    addon("Live TV", "Live TV", 7862, false),
    addon("TV 2008-2016", "TV 2008-2016", 8008, false),
];

pub fn find(name: &str) -> Option<Addon> {
    ADDONS.iter().copied().find(|addon| addon.name == name)
}

fn client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())
}

fn api(method: &str, payload: Value) -> Result<Value, String> {
    let response = client()?
        .post(format!("{API}/{method}"))
        .json(&payload)
        .send()
        .map_err(|_| format!("Falha de conexão: {method}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "API retornou HTTP {}",
            response.status()
        ));
    }

    let body: Value = response
        .json()
        .map_err(|_| "Resposta inválida da API".to_string())?;

    if let Some(error) = body.get("error") {
        if !error.is_null() {
            return Err(format!("Stremio recusou a operação: {method}"));
        }
    }

    body.get("result")
        .cloned()
        .ok_or_else(|| format!("Resposta sem resultado: {method}"))
}

pub fn login(email: &str, password: &str) -> Result<String, String> {
    let result = api(
        "login",
        json!({
            "type": "Login",
            "email": email,
            "password": password
        }),
    )?;

    let key = result["authKey"]
        .as_str()
        .ok_or("AuthKey não encontrada")?
        .to_owned();

    get_addons(&key)?;
    save_session(&key)?;

    Ok(key)
}

pub fn save_session(key: &str) -> Result<(), String> {
    keyring::Entry::new(SERVICE, ACCOUNT)
        .map_err(|e| e.to_string())?
        .set_password(key)
        .map_err(|e| e.to_string())
}

pub fn load_session() -> Option<String> {
    keyring::Entry::new(SERVICE, ACCOUNT)
        .ok()?
        .get_password()
        .ok()
}

pub fn logout() -> Result<(), String> {
    keyring::Entry::new(SERVICE, ACCOUNT)
        .map_err(|e| e.to_string())?
        .delete_credential()
        .map_err(|e| e.to_string())
}

pub fn save_debrid_key(key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, REAL_DEBRID).map_err(|e| e.to_string())?;
    if key.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        entry.set_password(key).map_err(|e| e.to_string())
    }
}

pub fn load_debrid_key() -> String {
    keyring::Entry::new(SERVICE, REAL_DEBRID)
        .and_then(|entry| entry.get_password())
        .unwrap_or_default()
}

pub fn get_addons(key: &str) -> Result<Vec<Value>, String> {
    let result = api(
        "addonCollectionGet",
        json!({
            "type": "AddonCollectionGet",
            "authKey": key
        }),
    )?;

    result["addons"]
        .as_array()
        .cloned()
        .ok_or_else(|| "Coleção de addons inválida".into())
}

fn set_addons(key: &str, addons: Vec<Value>) -> Result<(), String> {
    api(
        "addonCollectionSet",
        json!({
            "type": "AddonCollectionSet",
            "authKey": key,
            "addons": addons
        }),
    )?;

    Ok(())
}

pub fn local_ip() -> Result<String, String> {
    local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .map_err(|e| e.to_string())
}

/// Manifest URL of `addon` on this PC. The Real-Debrid addon needs `debrid_key`.
pub fn manifest_url(host: &str, addon: Addon, debrid_key: &str) -> Result<String, String> {
    let port = addon.port;
    if !addon.debrid {
        return Ok(format!("http://{host}:{port}/manifest.json"));
    }
    if debrid_key.is_empty() || !debrid_key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Informe a chave do Real-Debrid em Configurações".into());
    }
    Ok(format!("http://{host}:{port}/realdebrid={debrid_key}/manifest.json"))
}

/// Whether a manifest path (what follows host:port/) is the slot of `addon`: the bare
/// manifest for a plain addon, any configuration carrying a Real-Debrid key for the RD one.
fn same_slot(path: &str, addon: Addon) -> bool {
    if !addon.debrid {
        return path == "manifest.json";
    }
    path.strip_suffix("/manifest.json").is_some_and(|config| {
        !config.contains('/') && config.split('|').any(|pair| pair.starts_with("realdebrid="))
    })
}

pub fn fetch_manifest(url: &str) -> Result<Value, String> {
    let response = client()?
        .get(url)
        .send()
        .map_err(|_| "Servidor indisponível".to_string())?;

    if !response.status().is_success() {
        return Err(format!("Manifest HTTP {}", response.status()));
    }

    let manifest: Value = response
        .json()
        .map_err(|_| "Manifest não é um JSON válido".to_string())?;

    for field in ["id", "name", "version"] {
        if manifest[field].as_str().is_none() {
            return Err(format!("Manifest sem campo válido: {field}"));
        }
    }

    if !manifest["resources"].is_array()
        || !manifest["types"].is_array()
    {
        return Err("Manifest incompatível com Stremio".into());
    }

    if manifest["behaviorHints"]["configurationRequired"]
        .as_bool()
        .unwrap_or(false)
    {
        return Err("Addon exige configuração adicional".into());
    }

    Ok(manifest)
}

pub fn wait_manifest(url: &str) -> Result<Value, String> {
    let mut last_error = String::new();

    for _ in 0..60 {
        match fetch_manifest(url) {
            Ok(manifest) => return Ok(manifest),
            Err(error) => last_error = error,
        }

        thread::sleep(Duration::from_secs(2));
    }

    Err(format!("Manifest indisponível: {last_error}"))
}

pub fn install_addon(
    key: &str,
    host: &str,
    addon: Addon,
    debrid_key: &str,
) -> Result<String, String> {
    let url = manifest_url(host, addon, debrid_key)?;
    let manifest = wait_manifest(&url)?;

    let name = manifest["name"]
        .as_str()
        .unwrap_or("Addon")
        .to_owned();

    // Impede que duas threads sobrescrevam a coleção
    // simultaneamente dentro do Control Center.
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Falha no bloqueio de sincronização")?;

    let mut addons = get_addons(key)?;

    if !merge_addon(&mut addons, &url, addon, manifest) {
        return Ok(format!("{name} já está instalado"));
    }

    set_addons(key, addons)?;

    let confirmed = get_addons(key)?
        .iter()
        .any(|addon| {
            addon["transportUrl"].as_str() == Some(url.as_str())
        });

    if !confirmed {
        return Err("Instalação não confirmada pela API".into());
    }

    Ok(format!("{name} sincronizado com a conta"))
}

/// Removes every local copy of `addon` from the account (any LAN address, same slot).
pub fn uninstall_addon(key: &str, addon: Addon) -> Result<String, String> {
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Falha no bloqueio de sincronização")?;
    let mut addons = get_addons(key)?;
    let before = addons.len();
    addons.retain(|entry| !is_local_copy(entry, addon));
    if addons.len() == before {
        return Ok(format!("{} não estava na conta", addon.name));
    }
    set_addons(key, addons)?;
    if get_addons(key)?.iter().any(|entry| is_local_copy(entry, addon)) {
        return Err("Remoção não confirmada pela API".into());
    }
    Ok(format!("{} removido da conta", addon.name))
}

/// An entry served by this PC (private or loopback address) on `addon`'s port and slot.
fn is_local_copy(entry: &Value, addon: Addon) -> bool {
    entry["transportUrl"]
        .as_str()
        .and_then(|transport| transport.strip_prefix("http://"))
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(authority, path)| authority.rsplit_once(':').map(|(ip, p)| (ip, p, path)))
        .is_some_and(|(ip, p, path)| {
            same_slot(path, addon)
                && p == addon.port.to_string()
                && ip.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback())
        })
}

/// Puts the addon at `url` in the collection. An entry of the same addon on another
/// local-network address and the same port (the PC's IP changed) is moved to `url`
/// in place, and further stale copies are removed. Returns whether anything changed.
fn merge_addon(addons: &mut Vec<Value>, url: &str, slot: Addon, manifest: Value) -> bool {
    let id = manifest["id"].as_str().map(str::to_owned);
    let stale = |addon: &Value| {
        let Some(transport) = addon["transportUrl"].as_str() else { return false };
        transport == url
            || (is_local_copy(addon, slot) && id.is_some() && addon["manifest"]["id"].as_str() == id.as_deref())
    };
    let Some(first) = addons.iter().position(|addon| stale(addon)) else {
        addons.push(json!({
            "transportUrl": url,
            "transportName": "http",
            "manifest": manifest,
            "flags": { "official": false, "protected": false }
        }));
        return true;
    };
    let before = addons.len();
    let mut index = 0;
    addons.retain(|addon| {
        let keep = index == first || !stale(addon);
        index += 1;
        keep
    });
    let removed = before != addons.len();
    let entry = &mut addons[first];
    let changed = removed || entry["transportUrl"].as_str() != Some(url) || entry["manifest"] != manifest;
    entry["transportUrl"] = json!(url);
    entry["manifest"] = manifest;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    fn addon(url: &str, id: &str) -> Value {
        json!({ "transportUrl": url, "manifest": { "id": id, "version": "1" } })
    }
    #[test]
    fn moved_pc_replaces_stale_local_copies_in_place() {
        let mut addons = vec![
            addon("https://v3-cinemeta.strem.io/manifest.json", "cinemeta"),
            addon("http://192.168.15.3:7862/manifest.json", "livetv"),
            addon("http://192.168.15.4:7000/manifest.json", "torrentio"),
            addon("http://192.168.15.4:7862/manifest.json", "livetv"),
        ];
        let manifest = json!({ "id": "livetv", "version": "1" });
        let live = find("Live TV").unwrap();
        assert!(merge_addon(&mut addons, "http://192.168.15.8:7862/manifest.json", live, manifest.clone()));
        let urls: Vec<_> = addons.iter().map(|a| a["transportUrl"].as_str().unwrap()).collect();
        assert_eq!(urls, [
            "https://v3-cinemeta.strem.io/manifest.json",
            "http://192.168.15.8:7862/manifest.json",
            "http://192.168.15.4:7000/manifest.json",
        ]);
        assert!(!merge_addon(&mut addons, "http://192.168.15.8:7862/manifest.json", live, manifest));
    }
    #[test]
    fn other_addons_and_public_urls_are_left_alone() {
        let mut addons = vec![addon("https://example.com:7000/manifest.json", "torrentio")];
        let plain = find("Torrentio Fork").unwrap();
        assert!(merge_addon(&mut addons, "http://192.168.15.8:7000/manifest.json", plain, json!({ "id": "torrentio" })));
        assert_eq!(addons.len(), 2);
    }
    #[test]
    fn plain_and_debrid_torrentio_are_separate_entries() {
        let (plain, rd) = (find("Torrentio Fork").unwrap(), find("Torrentio Fork RD").unwrap());
        let manifest = json!({ "id": "torrentio" });
        let mut addons = vec![
            addon("http://192.168.15.4:7000/manifest.json", "torrentio"),
            addon("http://192.168.15.4:7000/sort=size|realdebrid=OLD/manifest.json", "torrentio"),
        ];
        let rd_url = manifest_url("192.168.15.8", rd, "NEW").unwrap();
        assert_eq!(rd_url, "http://192.168.15.8:7000/realdebrid=NEW/manifest.json");
        // The RD copy moves to the new address and key; the plain one is left alone.
        assert!(merge_addon(&mut addons, &rd_url, rd, manifest.clone()));
        let urls: Vec<_> = addons.iter().map(|a| a["transportUrl"].as_str().unwrap()).collect();
        assert_eq!(urls, ["http://192.168.15.4:7000/manifest.json", rd_url.as_str()]);
        assert!(merge_addon(&mut addons, "http://192.168.15.8:7000/manifest.json", plain, manifest));
        assert_eq!(addons.len(), 2);
        // Removing one keeps the other.
        addons.retain(|entry| !is_local_copy(entry, plain));
        assert_eq!(addons.len(), 1);
        assert!(is_local_copy(&addons[0], rd));
    }
    #[test]
    fn debrid_addon_needs_a_plain_key() {
        let rd = find("Torrentio Fork RD").unwrap();
        assert!(manifest_url("192.168.15.8", rd, "").is_err());
        assert!(manifest_url("192.168.15.8", rd, "abc/../x").is_err());
        assert!(manifest_url("192.168.15.8", find("Subgen").unwrap(), "").is_ok());
    }
}
