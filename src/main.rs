#![windows_subsystem = "windows"]
use eframe::egui::*;
mod deps;
mod process_logs;
mod stremio_account;
mod ui;
use std::collections::HashSet;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use ui::*;
use winapi::um::{handleapi::CloseHandle, jobapi2::*, winnt::*};
/// Services the panel runs. An empty folder marks the streaming server, which the
/// panel downloads itself (Dependências) instead of a project folder.
const SERVICES: [(&str, &str, u16, &str); 6] = [
    (
        "Dublantio",
        "Dublantio",
        7001,
        "Catálogo de filmes e séries dublados",
    ),
    (
        "Torrentio",
        "torrentio-scraper",
        7000,
        "Busca de fontes para filmes e séries",
    ),
    ("Subgen", "stremio-subgen", 7861, "Geração de legendas"),
    ("Live TV", "stremio-livetv", 7862, "Canais ao vivo"),
    (
        "TV 2008-2016",
        "tv-2008-2016",
        8008,
        "Programação nostálgica",
    ),
    (STREAMING, "", 11470, "Reprodução e conversão de vídeo no PC"),
];
const STREAMING: &str = "Streaming";

/// Whether the streaming server (official `server.js` and FFmpeg, downloaded under
/// Dependências) is there. Without a streaming server the TV cannot play torrents
/// unless it uses its own (stremio-tv's TV server).
fn streaming_ready(root: &Path) -> bool {
    deps::DEPS.iter().any(|d| d.id == deps::STREAMING && deps::installed(root, d))
}
const PROJECTS: [&str; 11] = [
    "stremio-tv",
    "stremio-web",
    "torrentio-scraper",
    "stremio-tv-tools",
    "stremio-subgen",
    "tv-2008-2016",
    "stremio-mobile",
    "stremio-core",
    "stremio-livetv",
    "Dublantio",
    "stremio-native",
];
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Tv,
    Packages,
    Account,
    Deps,
    Settings,
    Activity,
}
impl Page {
    const ALL: [Page; 7] = [
        Page::Overview,
        Page::Tv,
        Page::Packages,
        Page::Account,
        Page::Deps,
        Page::Settings,
        Page::Activity,
    ];
    fn title(self) -> &'static str {
        match self {
            Page::Overview => "Visão geral",
            Page::Tv => "Instalar na TV",
            Page::Packages => "Gerar pacotes",
            Page::Account => "Conta Stremio",
            Page::Deps => "Dependências",
            Page::Settings => "Configurações",
            Page::Activity => "Atividade",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Page::Overview => Icon::Grid,
            Page::Tv => Icon::Tv,
            Page::Packages => Icon::Package,
            Page::Account => Icon::User,
            Page::Deps => Icon::Stack,
            Page::Settings => Icon::Gear,
            Page::Activity => Icon::List,
        }
    }
}
struct Job {
    child: Child,
    handle: HANDLE,
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
enum DepEvent {
    Size(&'static str, Option<u64>),
    Removed(&'static str, Result<(), String>),
}
enum AccountEvent {
    Login(Result<String, String>),
    Addon(String, Result<String, String>),
    Removed(String, Result<String, String>),
}
struct App {
    email: String,
    password: String,
    auth_key: Option<String>,
    host: String,
    account_status: String,
    auto_install: bool,
    login_pending: bool,
    sync_pending: HashSet<String>,
    /// Addons to sync once their port opens (a first build can take minutes).
    sync_on_online: HashSet<String>,
    /// Real-Debrid API key for the Torrentio Fork RD addon (Credential Manager).
    debrid_key: String,
    addon_states: HashMap<String, String>,
    account_tx: mpsc::Sender<AccountEvent>,
    account_rx: mpsc::Receiver<AccountEvent>,
    root: PathBuf,
    page: Page,
    jobs: HashMap<String, Job>,
    states: HashMap<String, String>,
    logs: Vec<String>,
    tx: mpsc::Sender<(String, String)>,
    rx: mpsc::Receiver<(String, String)>,
    ip: String,
    code: String,
    profile: String,
    db: String,
    lg: bool,
    log_filter: String,
    git_available: bool,
    dep_sizes: HashMap<&'static str, Option<u64>>,
    dep_sizing: HashSet<&'static str>,
    dep_removing: HashSet<&'static str>,
    dep_confirm: Option<&'static str>,
    dep_tx: mpsc::Sender<DepEvent>,
    dep_rx: mpsc::Receiver<DepEvent>,
}
fn valid_ipv4(s: &str) -> bool {
    s.trim()
        .parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| !ip.is_loopback() && !ip.is_unspecified())
}
/// Mesmas regras que o worker aplica ao código da LG e ao perfil Tizen.
fn valid_lg_code(s: &str) -> bool {
    s.len() == 6 && s.chars().all(|c| c.is_ascii_alphanumeric())
}
fn valid_profile(s: &str) -> bool {
    s.chars().all(|c| c.is_alphanumeric() || " _.-".contains(c))
}
impl App {
    fn login_account(&mut self) {
        if self.login_pending || self.auth_key.is_some() { return; }
        if self.email.trim().is_empty() || self.password.is_empty() {
            self.account_status = "Preencha e-mail e senha".into(); return;
        }
        let email = self.email.trim().to_owned();
        let password = std::mem::take(&mut self.password);
        let tx = self.account_tx.clone();
        self.login_pending = true;
        self.account_status = "Conectando...".into();
        std::thread::spawn(move || {
            let _ = tx.send(AccountEvent::Login(stremio_account::login(&email, &password)));
        });
    }
    fn sync_addon(&mut self, name: &str) {
        let Some(addon) = stremio_account::find(name) else { return; };
        let Some(key) = self.auth_key.clone() else { return; };
        if self.sync_pending.contains(name) { return; }
        let host = self.host.trim().to_owned();
        if !host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| !ip.is_loopback() && !ip.is_unspecified()) {
            self.addon_states.insert(name.into(), "IPv4 inválido".into()); return;
        }
        if addon.debrid && self.debrid_key.is_empty() {
            self.addon_states.insert(name.into(), "Sem chave RD".into()); return;
        }
        self.sync_pending.insert(name.into());
        self.addon_states.insert(name.into(), "Sincronizando...".into());
        let name = name.to_owned();
        let debrid_key = self.debrid_key.clone();
        let tx = self.account_tx.clone();
        std::thread::spawn(move || {
            let result = stremio_account::install_addon(&key, &host, addon, &debrid_key);
            let _ = tx.send(AccountEvent::Addon(name, result));
        });
    }
    fn remove_addon(&mut self, name: &str) {
        let Some(addon) = stremio_account::find(name) else { return; };
        let Some(key) = self.auth_key.clone() else { return; };
        if !self.sync_pending.insert(name.into()) { return; }
        self.sync_on_online.remove(name);
        self.addon_states.insert(name.into(), "Removendo...".into());
        let name = name.to_owned();
        let tx = self.account_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(AccountEvent::Removed(name, stremio_account::uninstall_addon(&key, addon)));
        });
    }
    /// Addons installed without asking: all of them, the RD one once it has a key.
    fn installs_on_its_own(&self, addon: &stremio_account::Addon) -> bool {
        !addon.debrid || !self.debrid_key.is_empty()
    }
    fn sync_all(&mut self) {
        for addon in stremio_account::ADDONS {
            if self.installs_on_its_own(&addon) && self.states.get(addon.service).map(String::as_str) == Some("Online") {
                self.sync_addon(addon.name);
            }
        }
    }
    /// Syncs `name` now if its server answers, or as soon as its port opens.
    fn sync_when_online(&mut self, name: &str) {
        let Some(addon) = stremio_account::find(name) else { return; };
        if self.auth_key.is_none() || !self.jobs.contains_key(addon.service) { return; }
        if self.states.get(addon.service).map(String::as_str) == Some("Online") {
            self.sync_addon(name);
        } else {
            self.sync_on_online.insert(name.into());
            self.addon_states.insert(name.into(), "Aguardando servidor".into());
        }
    }
    fn available(&self, folder: &str) -> bool {
        if folder.is_empty() {
            streaming_ready(&self.root)
        } else {
            self.root.join(folder).is_dir()
        }
    }
    fn start_all(&mut self, install: bool) {
        for (name, folder, _, _) in SERVICES {
            if self.available(folder) {
                self.start(name);
            }
        }
        if !install { return; }
        for addon in stremio_account::ADDONS {
            if self.installs_on_its_own(&addon) { self.sync_when_online(addon.name); }
        }
    }
    /// Forgets the syncs waiting on `service`, which stopped before its port opened.
    fn drop_waiting_syncs(&mut self, service: &str) {
        for addon in stremio_account::ADDONS.iter().filter(|a| a.service == service) {
            if self.sync_on_online.remove(addon.name) { self.addon_states.remove(addon.name); }
        }
    }
    fn account_events(&mut self) {
        while let Ok(event) = self.account_rx.try_recv() {
            match event {
                AccountEvent::Login(result) => {
                    self.login_pending = false;
                    match result {
                        Ok(key) => { self.auth_key = Some(key); self.account_status = "Conectado".into(); self.logs.push("[Stremio] Conta conectada".into()); if self.auto_install { self.sync_all(); } }
                        Err(e) => self.account_status = e,
                    }
                }
                AccountEvent::Addon(name, result) => {
                    self.sync_pending.remove(&name);
                    let (state, message) = match result {
                        Ok(message) => ("Instalado", message),
                        Err(message) => ("Falha na instalação", message),
                    };
                    self.addon_states.insert(name.clone(), state.into());
                    self.logs.push(format!("[{name}] {message}"));
                }
                AccountEvent::Removed(name, result) => {
                    self.sync_pending.remove(&name);
                    let (state, message) = match result {
                        Ok(message) => ("Não instalado", message),
                        Err(message) => ("Falha na remoção", message),
                    };
                    self.addon_states.insert(name.clone(), state.into());
                    self.logs.push(format!("[{name}] {message}"));
                }
            }
        }
    }
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (account_tx, account_rx) = mpsc::channel();
        let (dep_tx, dep_rx) = mpsc::channel();
        let auth_key = stremio_account::load_session();
        let account_status = if auth_key.is_some() { "Sessão restaurada" } else { "Não conectado" }.to_owned();
        let root = std::env::var_os("STREMIO_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"A:\Projetos"));
        Self {
            email: String::new(),
            password: String::new(),
            auth_key,
            host: stremio_account::local_ip().unwrap_or_default(),
            account_status,
            auto_install: true,
            login_pending: false,
            sync_pending: HashSet::new(),
            sync_on_online: HashSet::new(),
            debrid_key: stremio_account::load_debrid_key(),
            addon_states: HashMap::new(),
            account_tx,
            account_rx,
            root,
            page: Page::Overview,
            jobs: HashMap::new(),
            states: HashMap::new(),
            logs: vec!["Painel pronto. Escolha uma operação.".into()],
            tx,
            rx,
            ip: String::new(),
            code: String::new(),
            profile: String::new(),
            db: std::env::var("DATABASE_URI").unwrap_or_default(),
            lg: true,
            log_filter: String::new(),
            git_available: Command::new("git")
                .arg("--version")
                .creation_flags(0x08000000)
                .output()
                .is_ok(),
            dep_sizes: HashMap::new(),
            dep_sizing: HashSet::new(),
            dep_removing: HashSet::new(),
            dep_confirm: None,
            dep_tx,
            dep_rx,
        }
    }
    fn start(&mut self, key: &str) {
        if self.jobs.contains_key(key) {
            return;
        }
        match self.spawn(key) {
            Ok(job) => {
                self.jobs.insert(key.into(), job);
                self.states.insert(key.into(), "Executando".into());
            }
            Err(e) => {
                self.logs.push(format!("[{key}] {e}"));
                self.states.insert(key.into(), "Falhou".into());
            }
        }
    }
    fn spawn(&self, key: &str) -> Result<Job, String> {
        if let Some((_, _, port, _)) = SERVICES.iter().find(|x| x.0 == key) {
            if std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([127, 0, 0, 1], *port)),
                Duration::from_millis(100),
            )
            .is_ok()
            {
                return Err(if key == STREAMING {
                    format!("Porta {port} já ocupada: outro servidor de streaming (o Stremio desktop, por exemplo) já está aberto e serve a TV.")
                } else {
                    format!("Porta {port} já ocupada.")
                });
            }
        }
        if key == STREAMING && !streaming_ready(&self.root) {
            return Err("Servidor de streaming não instalado: baixe-o em Dependências.".into());
        }
        let path = std::env::temp_dir().join(format!("stremio-worker-{}.ps1", std::process::id()));
        std::fs::write(&path, include_str!("../worker.ps1")).map_err(|e| e.to_string())?;
        let mut child = Command::new("pwsh")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(path)
            .arg("-Root")
            .arg(&self.root)
            .args([
                "-Action",
                key,
                "-Platform",
                if self.lg { "LG webOS" } else { "Samsung Tizen" },
                "-IP",
                &self.ip,
                "-Profile",
                &self.profile,
            ])
            .env("TV_CODE", &self.code)
            .env("DATABASE_URI", &self.db)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::piped())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if handle.is_null()
                || SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &mut info as *mut _ as _,
                    std::mem::size_of_val(&info) as u32,
                ) == 0
                || AssignProcessToJobObject(handle, child.as_raw_handle() as _) == 0
            {
                let _ = child.kill();
                if !handle.is_null() {
                    CloseHandle(handle);
                }
                return Err("Falha ao criar grupo de processos".into());
            }
            if let Some(mut stdin) = child.stdin.take() {
                if stdin.write_all(b"go\n").is_err() {
                    CloseHandle(handle);
                    let _ = child.kill();
                    return Err("Falha ao iniciar worker".into());
                }
            }
            let mut readers: Vec<Box<dyn BufRead + Send>> = vec![];
            if let Some(o) = child.stdout.take() {
                readers.push(Box::new(BufReader::new(o)))
            }
            if let Some(o) = child.stderr.take() {
                readers.push(Box::new(BufReader::new(o)))
            }
            for r in readers {
                let tx = self.tx.clone();
                let key = key.to_owned();
                let secrets = [self.code.clone(), self.db.clone()];
                std::thread::spawn(move || {
                    for line in process_logs::lines(r) {
                        let mut safe = line;
                        for secret in &secrets {
                            if !secret.is_empty() {
                                safe = safe.replace(secret, "••••")
                            }
                        }
                        let _ = tx.send((key.clone(), safe));
                    }
                });
            }
            Ok(Job { child, handle })
        }
    }
    fn stop(&mut self, key: &str) {
        self.jobs.remove(key);
        self.drop_waiting_syncs(key);
        self.states.insert(key.into(), "Parado".into());
        self.logs.push(format!("[{key}] Encerrado."));
    }
    fn is_running(&self, key: &str) -> bool {
        self.jobs.contains_key(key)
    }
    fn online_count(&self) -> usize {
        SERVICES
            .iter()
            .filter(|s| self.states.get(s.0).map(String::as_str) == Some("Online"))
            .count()
    }
    fn stop_all(&mut self) {
        for (name, _, _, _) in SERVICES {
            if self.is_running(name) {
                self.stop(name);
            }
        }
    }
    fn clone_control(&mut self, ui: &mut Ui, folder: &str) {
        let key = format!("clone:{folder}");
        if self.is_running(&key) {
            ui.spinner();
            text(ui, "Preparando…", SMALL, PURPLE);
            return;
        }
        let label = if folder == "stremio-tv-tools" {
            "Preparar"
        } else if !self.git_available {
            "Baixar"
        } else {
            "Clonar"
        };
        if button_ex(ui, label, Tone::Secondary, 96., None).clicked() {
            self.start(&key);
        }
        if self.states.get(&key).is_some_and(|s| s == "Falhou") {
            text(ui, "Falhou: veja Atividade", CAPTION, RED);
        }
    }
    /// Botão principal de um serviço ou tarefa (iniciar, instalar, compilar ou parar).
    fn controls(&mut self, ui: &mut Ui, key: &str, disabled: Option<&str>) {
        if self.is_running(key) {
            if button_ex(ui, "Parar", Tone::Danger, 96., None).clicked() {
                self.stop(key)
            }
        } else {
            let label = match key {
                "tv" => "Instalar",
                "apk" | "zip" => "Compilar",
                _ => "Iniciar",
            };
            if button_ex(ui, label, Tone::Primary, 96., disabled).clicked() {
                self.start(key)
            }
        }
    }
    fn status(&self, key: &str) -> (&str, Color32) {
        let s = self.states.get(key).map(String::as_str).unwrap_or("Parado");
        let c = match s {
            "Online" | "Concluído" => GREEN,
            "Executando" => PURPLE,
            "Falhou" => RED,
            _ => MUTED,
        };
        (s, c)
    }
    fn sidebar(&mut self, ctx: &Context) {
        SidePanel::left("nav")
            .exact_width(210.)
            .resizable(false)
            .frame(Frame::new().fill(SIDEBAR).inner_margin(14))
            .show(ctx, |ui| {
                ui.add_space(14.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(42., 42.), Sense::hover());
                    ui.painter().rect_filled(r, 8, BRAND);
                    ui.painter().add(Shape::convex_polygon(
                        vec![
                            r.center() + vec2(-7., -10.),
                            r.center() + vec2(11., 0.),
                            r.center() + vec2(-7., 10.),
                        ],
                        INK,
                        Stroke::NONE,
                    ));
                    ui.vertical(|ui| {
                        title(ui, "Stremio", 20.);
                        text(ui, "Painel local", SMALL, MUTED);
                    });
                });
                ui.add_space(24.);
                for page in Page::ALL {
                    let connected = page == Page::Account && self.auth_key.is_some();
                    if nav_item(ui, page.icon(), page.title(), self.page == page, connected) {
                        self.page = page;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    text(ui, concat!("v", env!("CARGO_PKG_VERSION"), " · Windows"), CAPTION, MUTED);
                    let running = self.jobs.len();
                    let online = self.online_count();
                    let summary = match running {
                        0 => "Nenhum processo ativo".to_owned(),
                        1 => "1 processo ativo".to_owned(),
                        n => format!("{n} processos ativos"),
                    };
                    text(ui, summary, SMALL, MUTED);
                    if self.page != Page::Overview {
                        text(ui, format!("{online} de {} online", SERVICES.len()), TEXT, INK);
                    }
                    ui.separator();
                });
            });
    }
    fn overview_page(&mut self, ui: &mut Ui) {
        let any_running = SERVICES.iter().any(|s| self.is_running(s.0));
        let can_start = SERVICES.iter().any(|s| !self.is_running(s.0) && self.available(s.1));
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let heading = match self.online_count() {
                    0 => "Nenhum servidor ligado".to_owned(),
                    1 => "1 servidor ligado".to_owned(),
                    n if n == SERVICES.len() => "Tudo ligado".to_owned(),
                    n => format!("{n} de {} servidores ligados", SERVICES.len()),
                };
                title(ui, heading, TITLE);
                if self.host.is_empty() {
                    text(ui, "Este PC está sem rede: a TV não vai encontrar os servidores.", TEXT, AMBER);
                } else {
                    text(ui, format!("A TV e o celular encontram este PC em {}", self.host), TEXT, MUTED);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if can_start && button_ex(ui, "Ligar todos", Tone::Primary, 0., None).clicked() {
                    self.start_all(false);
                }
                if any_running && button_ex(ui, "Desligar todos", Tone::Secondary, 0., None).clicked() {
                    self.stop_all();
                }
            });
        });
        ui.add_space(16.);
        let gap = 12.;
        // Os cartões dividem a altura livre, sem empurrar a última linha para fora da janela.
        let height = ((ui.clip_rect().bottom() - ui.cursor().top() - gap * 2. - 56.) / 3.).clamp(SERVICE_CARD, 126.);
        let (area, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), height * 3. + gap * 2.),
            Sense::hover(),
        );
        let card = vec2((area.width() - gap) / 2., height);
        for (i, (key, folder, port, desc)) in SERVICES.into_iter().enumerate() {
            let cell = vec2((i % 2) as f32 * (card.x + gap), (i / 2) as f32 * (card.y + gap));
            self.service(ui, Rect::from_min_size(area.min + cell, card), key, folder, port, desc);
        }
        ui.add_space(12.);
        let found = PROJECTS.iter().filter(|p| self.root.join(p).is_dir()).count();
        ui.horizontal(|ui| {
            text(ui, format!("{found} de {} projetos baixados", PROJECTS.len()), SMALL, MUTED);
            if ui.link("Gerenciar projetos").on_hover_text(self.root.display().to_string()).clicked() {
                self.page = Page::Settings;
            }
        });
    }
    fn service(&mut self, ui: &mut Ui, rect: Rect, key: &'static str, folder: &str, port: u16, desc: &str) {
        let running = self.is_running(key);
        let present = self.available(folder);
        let cloning = !present && !folder.is_empty() && self.is_running(&format!("clone:{folder}"));
        let failed = !running && self.status(key).0 == "Falhou";
        let online = self.status(key).0 == "Online";
        let kind = match key {
            "Dublantio" => Glyph::Dub,
            "Torrentio" => Glyph::Search,
            "Subgen" => Glyph::Captions,
            "Live TV" => Glyph::Antenna,
            "TV 2008-2016" => Glyph::OldTv,
            _ => Glyph::Play,
        };
        // Uma ação por cartão; aplicada depois de desenhar.
        let (mut toggle, mut clone) = (false, false);
        let page = std::cell::Cell::new(None);
        service_card(
            ui,
            rect,
            (kind, key, desc),
            online,
            |ui| {
                if running || present {
                    toggle = switch(ui, key, running, running && !online).clicked();
                } else if folder.is_empty() {
                    if button_ex(ui, "Preparar", Tone::Secondary, 0., None).clicked() {
                        page.set(Some(Page::Deps));
                    }
                } else if !cloning {
                    let label = if self.git_available { "Clonar" } else { "Baixar" };
                    clone = button_ex(ui, label, Tone::Secondary, 0., None).clicked();
                }
            },
            |ui| {
                let (label, color) = match (online, running, failed) {
                    (true, ..) => ("Ligado", GREEN),
                    (_, true, _) => ("Ligando…", PURPLE),
                    (.., true) => ("Falhou", RED),
                    _ if cloning => ("Baixando…", PURPLE),
                    _ if !present => ("Não instalado", AMBER),
                    _ => ("Desligado", MUTED),
                };
                badge(ui, label, color);
                if failed && ui.link(RichText::new("Ver o motivo").size(SMALL).color(RED)).clicked() {
                    page.set(Some(Page::Activity));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text(ui, format!("porta {port}"), SMALL, if online { BODY } else { MUTED });
                });
            },
        );
        if toggle && running {
            self.stop(key);
        } else if toggle {
            self.start(key);
        }
        if clone {
            self.start(&format!("clone:{folder}"));
        }
        if let Some(page) = page.get() {
            if page == Page::Activity {
                self.log_filter = key.to_owned();
            }
            self.page = page;
        }
    }
    /// Motivo para não instalar ainda, ou `None` quando o formulário está pronto.
    fn tv_blocker(&self) -> Option<&'static str> {
        if !valid_ipv4(&self.ip) {
            Some("Informe o IPv4 da TV")
        } else if self.lg && !self.code.is_empty() && !valid_lg_code(&self.code) {
            Some("Corrija o código do Developer Mode")
        } else if !self.lg && !valid_profile(&self.profile) {
            Some("Corrija o nome do perfil de assinatura")
        } else {
            None
        }
    }
    fn tv_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Instalar na TV", "A TV e o PC precisam estar na mesma rede.");
        let busy = self.is_running("tv");
        card(ui, |ui| {
            text(ui, "1 · Plataforma", H2, INK);
            text(ui, "Selecione o sistema operacional da sua TV.", SMALL, MUTED);
            ui.add_space(14.);
            ui.add_enabled_ui(!busy, |ui| {
                ui.columns(2, |cols| {
                    if option_tile(&mut cols[0], "LG webOS", "Pacote IPK", self.lg).clicked() {
                        self.lg = true;
                    }
                    if option_tile(&mut cols[1], "Samsung Tizen", "Pacote WGT", !self.lg).clicked() {
                        self.lg = false;
                    }
                });
            });
        });
        ui.add_space(14.);
        card(ui, |ui| {
            text(ui, "2 · Conexão", H2, INK);
            ui.add_space(12.);
            field_label(ui, "Endereço IPv4 da TV");
            input(ui, &mut self.ip, "192.168.1.100", false);
            if !self.ip.trim().is_empty() && !valid_ipv4(&self.ip) {
                field_note(ui, "Use um IPv4 da rede local, como 192.168.1.50.", RED);
            }
            ui.add_space(12.);
            if self.lg {
                field_label(ui, "Código do Developer Mode");
                input(ui, &mut self.code, "6 letras ou números", true);
                if !self.code.is_empty() && !valid_lg_code(&self.code) {
                    field_note(ui, "O código tem exatamente 6 letras ou números.", RED);
                } else {
                    field_note(ui, "Só é pedido no primeiro pareamento com esta TV.", MUTED);
                }
            } else {
                field_label(ui, "Perfil de assinatura Tizen (opcional)");
                input(ui, &mut self.profile, "default", false);
                if !valid_profile(&self.profile) {
                    field_note(ui, "Use apenas letras, números, espaço, ponto, hífen ou _.", RED);
                }
            }
            ui.add_space(14.);
            callout(
                ui,
                "Antes de instalar",
                if self.lg {
                    "Ative o Developer Mode e o Key Server na televisão."
                } else {
                    "Ative o modo desenvolvedor, autorize o IP deste PC e configure um certificado no Tizen Studio."
                },
                BLUE,
            );
        });
        ui.add_space(14.);
        let blocker = self.tv_blocker();
        card(ui, |ui| {
            text(ui, "3 · Instalar", H2, INK);
            ui.add_space(12.);
            ui.horizontal(|ui| {
                self.controls(ui, "tv", blocker);
                let (s, c) = self.status("tv");
                badge(ui, s, c);
                if busy {
                    ui.spinner();
                }
            });
            ui.add_space(6.);
            if busy || self.states.get("tv").is_some_and(|s| s == "Falhou") {
                ui.horizontal(|ui| {
                    text(ui, "O progresso completo aparece em", SMALL, MUTED);
                    if ui.link(RichText::new("Atividade").size(SMALL).color(PURPLE)).clicked() {
                        self.page = Page::Activity;
                    }
                });
            } else if let Some(reason) = blocker {
                field_note(ui, &format!("{reason} para continuar."), MUTED);
            }
        });
    }
    fn packages_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Gerar pacotes", "Gere um APK para Android ou um ZIP para Windows.");
        for (k, title, desc, folder, out) in [
            ("apk", "Android", "APK release por arquitetura", "stremio-mobile", "stremio-mobile/android/app/build/outputs/apk/release"),
            ("zip", "Windows", "ZIP portátil, app nativo", "stremio-native", "stremio-native/dist"),
        ] {
            let present = self.root.join(folder).is_dir();
            let out_dir = self.root.join(out);
            card(ui, |ui| {
                let (s, c) = self.status(k);
                card_title(ui, title, Some((s, c)));
                text(ui, desc, TEXT, MUTED);
                ui.add_space(6.);
                text_truncated(ui, &format!("Saída: {out}"), CAPTION, PLACEHOLDER);
                ui.add_space(14.);
                ui.horizontal(|ui| {
                    let missing = format!("Projeto {folder} não encontrado no workspace");
                    self.controls(ui, k, (!present).then_some(missing.as_str()));
                    let no_output = (!out_dir.is_dir())
                        .then_some("A pasta de saída aparece depois da primeira compilação");
                    if button_ex(ui, "Abrir pasta", Tone::Secondary, 0., no_output).clicked() {
                        let _ = Command::new("explorer").arg(&out_dir).spawn();
                    }
                    if self.is_running(k) {
                        ui.spinner();
                    }
                });
            });
            ui.add_space(14.);
        }
    }
    fn account_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Conta Stremio", "Conecte sua conta e instale os addons locais nela.");
        let (state, color) = if self.auth_key.is_some() {
            ("Conectada", GREEN)
        } else if self.login_pending {
            ("Conectando…", PURPLE)
        } else {
            ("Desconectada", MUTED)
        };
        card(ui, |ui| {
            card_title(ui, "Conta", Some((state, color)));
            ui.add_space(8.);
            if self.auth_key.is_some() {
                text(ui, "A sessão fica guardada no Gerenciador de Credenciais do Windows.", SMALL, MUTED);
                ui.add_space(10.);
                let wait = (!self.sync_pending.is_empty()).then_some("Aguarde a sincronização terminar");
                if button_ex(ui, "Desconectar", Tone::Secondary, 0., wait).clicked() {
                    match stremio_account::logout() {
                        Ok(()) => {
                            self.auth_key = None;
                            self.account_status = "Desconectado".into();
                            self.addon_states.clear();
                        }
                        Err(e) => self.account_status = e,
                    }
                }
            } else {
                let quiet = ["Não conectado", "Desconectado", "Conectando..."];
                if !quiet.contains(&self.account_status.as_str()) {
                    field_note(ui, &self.account_status, RED);
                    ui.add_space(6.);
                }
                field_label(ui, "E-mail");
                input(ui, &mut self.email, "voce@exemplo.com", false);
                ui.add_space(8.);
                field_label(ui, "Senha");
                let pw = input(ui, &mut self.password, "Senha da conta Stremio", true);
                let enter = pw.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    if self.login_pending {
                        ui.spinner();
                        text(ui, "Conectando…", SMALL, PURPLE);
                    } else if button_ex(ui, "Conectar conta", Tone::Primary, 160., None).clicked() || enter {
                        self.login_account();
                    }
                });
            }
        });
        ui.add_space(14.);
        card(ui, |ui| {
            text(ui, "Addons na conta", H2, INK);
            text(ui, "O Stremio acessa os servidores deste PC pelo IPv4 na rede local.", SMALL, MUTED);
            ui.add_space(12.);
            field_label(ui, "IPv4 deste PC");
            ui.horizontal(|ui| {
                let w = ui.available_width() - 120.;
                input_w(ui, &mut self.host, "192.168.1.100", false, w);
                if button_ex(ui, "Detectar", Tone::Secondary, 110., None).clicked() {
                    match stremio_account::local_ip() {
                        Ok(ip) => self.host = ip,
                        Err(e) => self.account_status = e,
                    }
                }
            });
            if !valid_ipv4(&self.host) {
                field_note(ui, "Informe o IPv4 deste PC na rede, como 192.168.1.50.", RED);
            }
            ui.add_space(8.);
            ui.checkbox(
                &mut self.auto_install,
                RichText::new("Instalar addons automaticamente quando ficarem online").size(SMALL),
            );
            ui.add_space(12.);
            Grid::new("addons")
                .num_columns(4)
                .min_col_width(110.)
                .spacing(vec2(16., 10.))
                .show(ui, |ui| {
                    text(ui, "ADDON", CAPTION, MUTED);
                    text(ui, "SERVIDOR", CAPTION, MUTED);
                    text(ui, "NA CONTA", CAPTION, MUTED);
                    ui.label("");
                    ui.end_row();
                    for addon in stremio_account::ADDONS {
                        let name = addon.name;
                        ui.horizontal(|ui| {
                            text(ui, name, TEXT, INK);
                            text(ui, addon.port.to_string(), CAPTION, MUTED);
                        });
                        let (s, c) = self.status(addon.service);
                        badge(ui, s, c);
                        let state = self
                            .addon_states
                            .get(name)
                            .map(String::as_str)
                            .unwrap_or("Não verificado");
                        let c = match state {
                            "Instalado" => GREEN,
                            "Sincronizando..." | "Aguardando servidor" | "Removendo..." => PURPLE,
                            "Não verificado" | "Não instalado" | "Sem chave RD" => MUTED,
                            _ => RED,
                        };
                        badge(ui, state, c);
                        ui.horizontal(|ui| {
                            let busy = if self.auth_key.is_none() {
                                Some("Conecte a conta")
                            } else if self.sync_pending.contains(name) {
                                Some("Aguarde")
                            } else {
                                None
                            };
                            let install_blocked = busy.or_else(|| {
                                if addon.debrid && self.debrid_key.is_empty() {
                                    Some("Informe a chave do Real-Debrid em Configurações")
                                } else if !self.jobs.contains_key(addon.service) {
                                    Some("Inicie o servidor")
                                } else {
                                    None
                                }
                            });
                            if button_ex(ui, "Instalar", Tone::Secondary, 0., install_blocked).clicked() {
                                self.sync_when_online(name);
                            }
                            if button_ex(ui, "Remover", Tone::Secondary, 0., busy).clicked() {
                                self.remove_addon(name);
                            }
                        });
                        ui.end_row();
                    }
                });
            ui.add_space(14.);
            if self.auth_key.is_some() {
                ui.horizontal(|ui| {
                    if button(ui, "Iniciar e instalar todos", Tone::Primary).clicked() {
                        self.start_all(true);
                    }
                    let none = (!stremio_account::ADDONS.iter().any(|addon|
                        self.states.get(addon.service).map(String::as_str) == Some("Online")
                    )).then_some("Nenhum addon online");
                    if button_ex(ui, "Sincronizar os online", Tone::Secondary, 0., none).clicked() {
                        self.sync_all();
                    }
                });
            } else {
                field_note(ui, "Conecte a conta acima para instalar os addons.", MUTED);
            }
        });
    }
    /// Calcula o tamanho em disco da dependência em segundo plano.
    fn measure(&mut self, id: &'static str) {
        let Some(dep) = deps::DEPS.iter().find(|d| d.id == id) else { return };
        if !self.dep_sizing.insert(id) { return; }
        let path = deps::dir(&self.root, dep);
        let tx = self.dep_tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(DepEvent::Size(id, deps::size(&path)));
        });
    }
    fn dep_events(&mut self) {
        while let Ok(event) = self.dep_rx.try_recv() {
            match event {
                DepEvent::Size(id, size) => {
                    self.dep_sizing.remove(id);
                    self.dep_sizes.insert(id, size);
                }
                DepEvent::Removed(id, result) => {
                    self.dep_removing.remove(id);
                    let key = format!("dep:{id}");
                    match result {
                        Ok(()) => {
                            self.states.remove(&key);
                            self.logs.push(format!("[{key}] Dependência removida."));
                        }
                        Err(e) => {
                            self.states.insert(key.clone(), "Falhou".into());
                            self.logs.push(format!("[{key}] {e}"));
                        }
                    }
                    self.measure(id);
                }
            }
        }
    }
    fn dep_downloading(&self, dep: &deps::Dep) -> bool {
        self.is_running(&format!("dep:{}", dep.id))
            || (dep.id == "webos" && self.is_running("clone:stremio-tv-tools"))
    }
    /// Motivo para não baixar nem remover agora: quem usa a dependência está rodando.
    fn dep_in_use(&self, dep: &deps::Dep) -> Option<String> {
        if self.dep_removing.contains(dep.id) {
            Some("Remoção em andamento".into())
        } else if self.dep_downloading(dep) {
            Some("Download em andamento".into())
        } else if SERVICES.iter().any(|s| s.0 == dep.used_by) && self.is_running(dep.used_by) {
            Some(format!("Pare o servidor {} antes", dep.used_by))
        } else if dep.used_by == "Instalar na TV" && self.is_running("tv") {
            Some("Aguarde a instalação na TV terminar".into())
        } else {
            None
        }
    }
    fn deps_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Dependências", "Pare o serviço antes de alterar suas dependências.");
        for dep in &deps::DEPS {
            if !self.dep_sizes.contains_key(dep.id) {
                self.measure(dep.id);
            }
        }
        let installed = deps::DEPS.iter().filter(|d| deps::installed(&self.root, d)).count();
        let total: u64 = self.dep_sizes.values().flatten().sum();
        let pending = !self.dep_sizing.is_empty();
        let disk = if pending { "calculando espaço…".to_owned() } else { format!("{} em disco", deps::human(total)) };
        let summary = format!("{installed} de {} instaladas  ·  {disk}", deps::DEPS.len());
        let mut refresh = false;
        section(ui, "Servidores e ferramentas", &summary, |ui| {
            let wait = pending.then_some("Cálculo em andamento");
            refresh = button_ex(ui, "Atualizar tamanhos", Tone::Secondary, 0., wait).clicked();
        });
        if refresh {
            for dep in &deps::DEPS {
                self.measure(dep.id);
            }
        }
        for dep in &deps::DEPS {
            self.dep_row(ui, dep);
            ui.add_space(8.);
        }
        ui.add_space(6.);
        callout(
            ui,
            "Tizen CLI",
            &format!(
                "Instala o Tizen Studio web-cli em {} (ou na pasta de TIZEN_STUDIO). Remover apaga essa pasta inteira; \
                 certificados ficam em tizen-studio-data e são preservados. Para a TV Samsung, configure o perfil \
                 de assinatura depois da instalação.",
                deps::tizen_dir().display()
            ),
            BLUE,
        );
    }
    fn dep_row(&mut self, ui: &mut Ui, dep: &'static deps::Dep) {
        let key = format!("dep:{}", dep.id);
        let present = deps::installed(&self.root, dep);
        let downloading = self.dep_downloading(dep);
        let removing = self.dep_removing.contains(dep.id);
        let failed = self.states.get(&key).is_some_and(|s| s == "Falhou");
        let (state, color) = if removing {
            ("Removendo…", RED)
        } else if downloading {
            ("Baixando…", PURPLE)
        } else if failed {
            ("Falhou", RED)
        } else if present {
            ("Instalada", GREEN)
        } else {
            ("Não instalada", AMBER)
        };
        let size = if self.dep_sizing.contains(dep.id) {
            "calculando…".to_owned()
        } else {
            match self.dep_sizes.get(dep.id) {
                Some(Some(n)) => deps::human(*n),
                _ => "—".to_owned(),
            }
        };
        let path = deps::dir(&self.root, dep);
        let in_use = self.dep_in_use(dep);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.dep_confirm == Some(dep.id) {
                        if button_ex(ui, "Cancelar", Tone::Secondary, 96., None).clicked() {
                            self.dep_confirm = None;
                        }
                        if button_ex(ui, "Confirmar", Tone::Danger, 96., in_use.as_deref())
                            .on_hover_text(format!("Apaga {}", path.display()))
                            .clicked()
                        {
                            self.dep_confirm = None;
                            self.dep_removing.insert(dep.id);
                            self.states.remove(&key);
                            self.logs.push(format!("[{key}] Removendo {}", path.display()));
                            let root = self.root.clone();
                            let tx = self.dep_tx.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(DepEvent::Removed(dep.id, deps::remove(&root, dep)));
                            });
                        }
                    } else if downloading {
                        if button_ex(ui, "Cancelar", Tone::Danger, 96., None).clicked() {
                            if dep.id == "webos" && self.is_running("clone:stremio-tv-tools") {
                                self.stop("clone:stremio-tv-tools");
                            } else {
                                self.stop(&key);
                            }
                        }
                        ui.spinner();
                    } else {
                        let removable = path.is_dir();
                        let no_remove = in_use.clone().or_else(|| (!removable).then(|| "Nada para remover".into()));
                        if button_ex(ui, "Remover", Tone::Danger, 96., no_remove.as_deref()).clicked() {
                            self.dep_confirm = Some(dep.id);
                        }
                        let missing = dep
                            .project
                            .filter(|p| !self.root.join(p).is_dir())
                            .map(|p| format!("Clone o projeto {p} primeiro"));
                        let no_download = in_use
                            .clone()
                            .or(missing)
                            .or_else(|| present.then(|| "Já instalada".into()));
                        if button_ex(ui, "Baixar", Tone::Primary, 96., no_download.as_deref()).clicked() {
                            self.start(&key);
                        }
                    }
                    text(ui, &size, TEXT, if present { INK } else { MUTED });
                    badge(ui, state, color);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                text(ui, dep.name, 16., INK);
                                text(ui, format!("· {}", dep.used_by), SMALL, PURPLE);
                            });
                            text_truncated(ui, dep.detail, SMALL, MUTED);
                            text_truncated(ui, &path.display().to_string(), CAPTION, PLACEHOLDER);
                        });
                    });
                });
            });
            if self.dep_confirm == Some(dep.id) {
                field_note(ui, "Confirme para apagar a pasta. Dá para baixar de novo depois.", AMBER);
            } else if failed {
                ui.horizontal(|ui| {
                    text(ui, "A operação falhou. Veja os detalhes em", SMALL, RED);
                    if ui.link(RichText::new("Atividade").size(SMALL).color(PURPLE)).clicked() {
                        self.page = Page::Activity;
                    }
                });
            }
        });
    }
    fn settings_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Configurações", "Escolha a pasta dos projetos e configure os serviços locais.");
        card(ui, |ui| {
            text(ui, "Workspace", H2, INK);
            text(ui, "Pasta que contém os 11 checkouts. Também aceita a variável STREMIO_ROOT.", SMALL, MUTED);
            ui.add_space(12.);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 150.;
                Frame::new()
                    .fill(FIELD)
                    .stroke(Stroke::new(1_f32, LINE))
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(12, 11))
                    .show(ui, |ui| {
                        ui.set_width(w - 26.);
                        ui.add(
                            Label::new(RichText::new(self.root.display().to_string()).monospace().size(SMALL).color(INK))
                                .truncate(),
                        );
                    });
                let busy = (!self.jobs.is_empty() || !self.dep_removing.is_empty())
            .then_some("Pare os processos em execução antes de trocar a pasta");
                if button_ex(ui, "Escolher pasta", Tone::Secondary, 140., busy).clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(&self.root).pick_folder() {
                        self.root = p;
                        self.dep_sizes.clear();
                    }
                }
            });
        });
        ui.add_space(14.);
        card(ui, |ui| {
            text(ui, "Torrentio", H2, INK);
            text(ui, "Banco de dados próprio (opcional).", SMALL, MUTED);
            ui.add_space(12.);
            field_label(ui, "DATABASE_URI");
            input(ui, &mut self.db, "Vazio: catálogo público + filtros locais", true);
            field_note(ui, "Sem banco, o painel usa o catálogo público e aplica os filtros do fork no PC.", MUTED);
            ui.add_space(12.);
            field_label(ui, "Chave do Real-Debrid");
            ui.horizontal(|ui| {
                let w = ui.available_width() - 120.;
                input_w(ui, &mut self.debrid_key, "Vazio: sem Torrentio Fork RD", true, w);
                if button_ex(ui, "Salvar", Tone::Secondary, 110., None).clicked() {
                    self.debrid_key.retain(|c| !c.is_whitespace());
                    let message = match stremio_account::save_debrid_key(&self.debrid_key) {
                        Ok(()) if self.debrid_key.is_empty() => "Chave do Real-Debrid apagada".to_owned(),
                        Ok(()) => "Chave do Real-Debrid salva".to_owned(),
                        Err(e) => format!("Falha ao salvar a chave do Real-Debrid: {e}"),
                    };
                    self.logs.push(format!("[Torrentio Fork RD] {message}"));
                }
            });
            field_note(
                ui,
                "Pegue em real-debrid.com/apitoken. Fica no Gerenciador de Credenciais e instala o Torrentio Fork RD, separado do Torrentio Fork, na mesma porta.",
                MUTED,
            );
        });
        ui.add_space(14.);
        let found = PROJECTS.iter().filter(|p| self.root.join(p).is_dir()).count();
        card(ui, |ui| {
            let summary = format!("{found} de 11 encontrados");
            card_title(ui, "Projetos detectados", Some((&summary, if found == 11 { GREEN } else { AMBER })));
            ui.add_space(12.);
            Grid::new("projects")
                .num_columns(3)
                .spacing(vec2(14., 8.))
                .show(ui, |ui| {
                    for p in PROJECTS {
                        let ok = self.root.join(p).is_dir();
                        badge(ui, if ok { "OK" } else { "Ausente" }, if ok { GREEN } else { AMBER });
                        text(ui, p, TEXT, if ok { INK } else { MUTED });
                        if ok {
                            ui.label("");
                        } else {
                            ui.horizontal(|ui| self.clone_control(ui, p));
                        }
                        ui.end_row();
                    }
                });
        });
    }
    fn activity_page(&mut self, ui: &mut Ui) {
        page_header(ui, "Atividade", "Filtre os registros por serviço ou mensagem.");
        let filter = self.log_filter.to_lowercase();
        let shown: Vec<String> = self
            .logs
            .iter()
            .filter(|l| filter.is_empty() || l.to_lowercase().contains(&filter))
            .cloned()
            .collect();
        ui.horizontal(|ui| {
            let w = ui.available_width() - 210.;
            input_w(ui, &mut self.log_filter, "Buscar por serviço ou mensagem…", false, w);
            let empty = shown.is_empty().then_some("Nada para copiar");
            if button_ex(ui, "Copiar", Tone::Secondary, 96., empty)
                .on_hover_text("Copia os registros exibidos")
                .clicked()
            {
                ui.ctx().copy_text(shown.join("\n"));
            }
            let none = self.logs.is_empty().then_some("Nenhum registro");
            if button_ex(ui, "Limpar", Tone::Danger, 96., none).clicked() {
                self.logs.clear();
            }
        });
        ui.add_space(6.);
        let count = if filter.is_empty() {
            format!("{} registros", self.logs.len())
        } else {
            format!("{} de {} registros", shown.len(), self.logs.len())
        };
        text(ui, count, CAPTION, MUTED);
        ui.add_space(8.);
        let height = (ui.available_height() - 42.).max(160.);
        let mono = FontId::monospace(12.5);
        card(ui, |ui| {
            if shown.is_empty() {
                ui.set_min_height(height);
                text(
                    ui,
                    if self.logs.is_empty() { "Nenhuma atividade registrada." } else { "Nenhum registro corresponde à busca." },
                    TEXT,
                    MUTED,
                );
                return;
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(height)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    for line in &shown {
                        let mut job = text::LayoutJob::default();
                        let color = log_color(line);
                        let (tag, rest) = match line.strip_prefix('[').and_then(|r| r.split_once("] ")) {
                            Some((tag, rest)) => (Some(tag), rest),
                            None => (None, line.as_str()),
                        };
                        if let Some(tag) = tag {
                            job.append(&format!("{tag}  "), 0., TextFormat::simple(mono.clone(), PURPLE));
                        }
                        job.append(rest, 0., TextFormat::simple(mono.clone(), color));
                        ui.add(Label::new(job).wrap());
                    }
                });
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok((k, l)) = self.rx.try_recv() {
            self.logs.push(format!("[{k}] {l}"));
        }
        if self.logs.len() > 1000 {
            self.logs.drain(..self.logs.len() - 800);
        }
        self.account_events();
        self.dep_events();
        let mut newly_online = Vec::new();
        let mut finished = vec![];
        for (k, j) in &mut self.jobs {
            if let Ok(Some(s)) = j.child.try_wait() {
                finished.push((k.clone(), s.success()));
            } else if let Some((_, _, p, _)) = SERVICES.iter().find(|x| x.0 == k) {
                if std::net::TcpStream::connect_timeout(
                    &std::net::SocketAddr::from(([127, 0, 0, 1], *p)),
                    Duration::from_millis(12),
                )
                .is_ok()
                {
                    if self.states.get(k).map(String::as_str) != Some("Online") { newly_online.push((k.clone(), *p)); }
                    self.states.insert(k.clone(), "Online".into());
                }
            }
        }
        for (service, _) in newly_online {
            for addon in stremio_account::ADDONS.iter().filter(|a| a.service == service) {
                if self.sync_on_online.remove(addon.name) || (self.auto_install && self.installs_on_its_own(addon)) {
                    self.sync_addon(addon.name);
                }
            }
        }
        for (k, ok) in finished {
            self.jobs.remove(&k);
            self.drop_waiting_syncs(&k);
            if let Some(dep) = deps::DEPS.iter().find(|d| {
                k.strip_prefix("dep:") == Some(d.id) || (d.id == "webos" && k == "clone:stremio-tv-tools")
            }) {
                self.measure(dep.id);
            }
            self.states
                .insert(k, if ok { "Concluído" } else { "Falhou" }.into());
        }
        self.sidebar(ctx);
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(24))
            .show(ctx, |ui| {
                if self.page == Page::Activity {
                    // A própria lista de logs rola; o cabeçalho fica fixo.
                    self.activity_page(ui);
                    return;
                }
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // Folga para a barra de rolagem não cobrir os cartões.
                    ui.set_width(ui.available_width() - 14.);
                    match self.page {
                        Page::Overview => self.overview_page(ui),
                        Page::Tv => self.tv_page(ui),
                        Page::Packages => self.packages_page(ui),
                        Page::Account => self.account_page(ui),
                        Page::Deps => self.deps_page(ui),
                        Page::Settings => self.settings_page(ui),
                        Page::Activity => {}
                    }
                    ui.add_space(8.);
                });
            });
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1100., 660.])
            .with_min_inner_size([880., 650.]),
        ..Default::default()
    };
    eframe::run_native(
        "Stremio Control Center",
        options,
        Box::new(|cc| {
            let mut style = (*cc.egui_ctx.style()).clone();
            cc.egui_ctx.set_theme(ThemePreference::Dark);
            cc.egui_ctx.set_fonts(fonts());
            style.visuals = Visuals::dark();
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(BODY);
            style.spacing.item_spacing = vec2(10., 7.);
            style.visuals.extreme_bg_color = FIELD;
            style.visuals.faint_bg_color = CARD;
            style.visuals.selection.bg_fill = BRAND;
            style.visuals.selection.stroke = Stroke::new(1.5_f32, PURPLE);
            style.visuals.hyperlink_color = PURPLE;
            let w = &mut style.visuals.widgets;
            w.inactive.bg_fill = CARD;
            w.inactive.weak_bg_fill = CARD;
            // Bordas visíveis nos campos de texto e caixas de seleção.
            w.inactive.bg_stroke = Stroke::new(1_f32, LINE);
            w.hovered.bg_stroke = Stroke::new(1_f32, Color32::from_rgb(84, 90, 114));
            for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                state.fg_stroke = Stroke::new(1_f32, INK);
                state.corner_radius = CornerRadius::same(8);
                state.expansion = 0.;
            }
            cc.egui_ctx.set_style_of(Theme::Dark, style);
            Ok(Box::new(App::new()))
        }),
    )
}

#[test]
fn every_service_is_synced_as_an_addon() {
    for &(name, _, port, _) in SERVICES.iter().filter(|service| service.0 != STREAMING) {
        assert!(stremio_account::ADDONS.iter().any(|a| a.service == name && a.port == port && !a.debrid), "{name}");
    }
    for addon in stremio_account::ADDONS {
        assert!(SERVICES.iter().any(|s| s.0 == addon.service && s.2 == addon.port), "{}", addon.name);
    }
}
