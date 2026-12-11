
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

    if let Some(existing) = addons.iter_mut().find(|addon| {
        addon["transportUrl"].as_str() == Some(url.as_str())
    }) {
        if existing["manifest"] == manifest {
            return Ok(format!("{name} já está instalado"));
        }

        existing["manifest"] = manifest;
    } else {
        addons.push(json!({
            "transportUrl": url,
            "transportName": "http",
            "manifest": manifest,
            "flags": {
                "official": false,
                "protected": false
            }
        }));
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

pub fn installed(key: &str, host: &str, port: u16) -> Result<bool, String> {
    let url = manifest_url(host, port);

    Ok(get_addons(key)?
        .iter()
        .any(|addon| {
            addon["transportUrl"].as_str() == Some(url.as_str())
        }))
}
