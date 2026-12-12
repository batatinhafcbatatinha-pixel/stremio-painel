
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

static SYNC_LOCK: Mutex<()> = Mutex::new(());

pub const ADDONS: [(&str, u16); 5] = [
    ("Dublantio", 7001),
    ("Torrentio", 7000),
    ("Subgen", 7861),
    ("Live TV", 7862),
    ("TV 2008-2016", 8008),
];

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

pub fn manifest_url(host: &str, port: u16) -> String {
    format!("http://{host}:{port}/manifest.json")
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
    port: u16,
) -> Result<String, String> {
    let url = manifest_url(host, port);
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

    if !merge_addon(&mut addons, &url, port, manifest) {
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

/// Puts the addon at `url` in the collection. An entry of the same addon on another
/// local-network address and the same port (the PC's IP changed) is moved to `url`
/// in place, and further stale copies are removed. Returns whether anything changed.
fn merge_addon(addons: &mut Vec<Value>, url: &str, port: u16, manifest: Value) -> bool {
    let id = manifest["id"].as_str().map(str::to_owned);
    let stale = |addon: &Value| {
        let Some(transport) = addon["transportUrl"].as_str() else { return false };
        let local_copy = transport
            .strip_prefix("http://")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(authority, path)| authority.rsplit_once(':').map(|(ip, p)| (ip, p, path)))
            .is_some_and(|(ip, p, path)| {
                path == "manifest.json"
                    && p == port.to_string()
                    && ip.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback())
            });
        transport == url || (local_copy && id.is_some() && addon["manifest"]["id"].as_str() == id.as_deref())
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

pub fn installed(key: &str, host: &str, port: u16) -> Result<bool, String> {
    let url = manifest_url(host, port);

    Ok(get_addons(key)?
        .iter()
        .any(|addon| {
            addon["transportUrl"].as_str() == Some(url.as_str())
        }))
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
        assert!(merge_addon(&mut addons, "http://192.168.15.8:7862/manifest.json", 7862, manifest.clone()));
        let urls: Vec<_> = addons.iter().map(|a| a["transportUrl"].as_str().unwrap()).collect();
        assert_eq!(urls, [
            "https://v3-cinemeta.strem.io/manifest.json",
            "http://192.168.15.8:7862/manifest.json",
            "http://192.168.15.4:7000/manifest.json",
        ]);
        assert!(!merge_addon(&mut addons, "http://192.168.15.8:7862/manifest.json", 7862, manifest));
    }
    #[test]
    fn other_addons_and_public_urls_are_left_alone() {
        let mut addons = vec![addon("https://example.com:7000/manifest.json", "torrentio")];
        assert!(merge_addon(&mut addons, "http://192.168.15.8:7000/manifest.json", 7000, json!({ "id": "torrentio" })));
        assert_eq!(addons.len(), 2);
    }
}
