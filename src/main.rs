#![windows_subsystem = "windows"]
use eframe::egui::*;
mod process_logs;
mod stremio_account;
use std::collections::HashSet;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use winapi::um::{handleapi::CloseHandle, jobapi2::*, winnt::*};
const SERVICES: [(&str, &str, u16, &str); 5] = [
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
        "Fork local · catálogo e streams",
    ),
    ("Subgen", "stremio-subgen", 7861, "Geração de legendas"),
    ("Live TV", "stremio-livetv", 7862, "Canais ao vivo"),
    (
        "TV 2008-2016",
        "tv-2008-2016",
        8008,
        "Programação nostálgica",
    ),
];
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
    "stremio-shell-ng",
];
const BG: Color32 = Color32::from_rgb(15, 17, 24);
const CARD: Color32 = Color32::from_rgb(24, 27, 37);
const MUTED: Color32 = Color32::from_rgb(166, 173, 190);
const PURPLE: Color32 = Color32::from_rgb(155, 130, 255);
const GREEN: Color32 = Color32::from_rgb(76, 221, 166);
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
enum AccountEvent {
    Login(Result<String, String>),
    Addon(String, Result<String, String>),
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
    addon_states: HashMap<String, String>,
    account_tx: mpsc::Sender<AccountEvent>,
    account_rx: mpsc::Receiver<AccountEvent>,
    root: PathBuf,
    page: usize,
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
}
fn label(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(s.into()).size(size).color(color));
}
const LINE: Color32 = Color32::from_rgb(45, 49, 64);
const FIELD: Color32 = Color32::from_rgb(15, 18, 28);
const INK: Color32 = Color32::from_rgb(241, 243, 250);
const BRAND: Color32 = Color32::from_rgb(112, 88, 230);
fn heading(ui: &mut Ui, title: &str, sub: &str) {
    label(ui, title, 32., INK);
    label(ui, sub, 15., MUTED);
    ui.add_space(24.);
}
fn card(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    Frame::new()
        .fill(CARD)
        .corner_radius(16)
        .inner_margin(20)
        .stroke(Stroke::new(1_f32, LINE))
        .show(ui, |ui| {
            ui.set_width((w - 42.).max(100.));
            f(ui);
        });
}
fn action(ui: &mut Ui, t: &str, color: Color32, w: f32) -> bool {
    ui.add_sized(
        [w, 40.],
        Button::new(RichText::new(t).size(14.).strong().color(INK))
            .fill(color)
            .stroke(Stroke::NONE)
            .corner_radius(9),
    )
    .clicked()
}
fn button(ui: &mut Ui, t: &str, color: Color32) -> bool {
    action(ui, t, color, 112.)
}
fn small(ui: &mut Ui, t: &str) -> bool {
    action(ui, t, Color32::from_rgb(42, 46, 62), 126.)
}
fn input(ui: &mut Ui, value: &mut String, hint: &str, password: bool) {
    ui.add_sized(
        [ui.available_width(), 42.],
        TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(MUTED))
            .password(password)
            .text_color(INK)
            .background_color(FIELD)
            .margin(vec2(12., 10.)),
    );
}
fn status_badge(ui: &mut Ui, s: &str, c: Color32) {
    Frame::new()
        .fill(c.gamma_multiply(0.13))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, c);
                label(ui, s, 12., c);
            });
        });
}
fn icon(ui: &mut Ui, index: usize, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
    let p = ui.painter();
    let x = r.min.x;
    let y = r.min.y;
    let st = Stroke::new(1.7_f32, color);
    let pt = |a: f32, b: f32| pos2(x + a, y + b);
    match index {
        0 => {
            for (a, b) in [(2., 2.), (12., 2.), (2., 12.), (12., 12.)] {
                p.rect_stroke(
                    Rect::from_min_size(pt(a, b), vec2(7., 7.)),
                    2,
                    st,
                    StrokeKind::Inside,
                );
            }
        }
        1 => {
            p.rect_stroke(
                Rect::from_min_size(pt(2., 3.), vec2(18., 13.)),
                3,
                st,
                StrokeKind::Inside,
            );
            p.line_segment([pt(7., 20.), pt(15., 20.)], st);
            p.line_segment([pt(11., 16.), pt(11., 20.)], st);
        }
        2 => {
            p.rect_stroke(
                Rect::from_min_size(pt(3., 4.), vec2(16., 15.)),
                2,
                st,
                StrokeKind::Inside,
            );
            p.line_segment([pt(3., 8.), pt(19., 8.)], st);
            p.line_segment([pt(11., 9.), pt(11., 15.)], st);
            p.line_segment([pt(8., 12.), pt(11., 15.)], st);
            p.line_segment([pt(14., 12.), pt(11., 15.)], st);
        }
        3 => {
            p.circle_stroke(pt(11., 11.), 7., st);
            p.circle_stroke(pt(11., 11.), 3., st);
            for a in 0..8 {
                let t = a as f32 * std::f32::consts::TAU / 8.;
                let d = vec2(t.cos(), t.sin());
                p.line_segment([pt(11., 11.) + d * 7., pt(11., 11.) + d * 10.], st);
            }
        }
        _ => {
            for i in 0..3 {
                let a = 5. + i as f32 * 6.;
                p.line_segment([pt(7., a), pt(20., a)], st);
                p.circle_filled(pt(3., a), 1.5, color);
            }
        }
    }
}
fn nav_item(ui: &mut Ui, index: usize, title: &str, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
    let bg = if selected {
        Color32::from_rgb(54, 44, 96)
    } else if response.hovered() {
        Color32::from_rgb(35, 39, 52)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 9, bg);
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(r.min + vec2(0., 9.), vec2(3., 28.)),
            2,
            PURPLE,
        );
    }
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(r.shrink2(vec2(13., 0.)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            icon(ui, index, if selected { PURPLE } else { MUTED });
            ui.add_space(6.);
            ui.label(
                RichText::new(title)
                    .size(15.)
                    .color(if selected { INK } else { MUTED })
                    .strong(),
            );
        },
    );
    // The outer hit target keeps both the text and vector icon clickable.
    response.clicked()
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
    fn sync_addon(&mut self, name: &str, port: u16) {
        let Some(key) = self.auth_key.clone() else { return; };
        if self.sync_pending.contains(name) { return; }
        let host = self.host.trim().to_owned();
        if !host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| !ip.is_loopback() && !ip.is_unspecified()) {
            self.addon_states.insert(name.into(), "IPv4 inválido".into()); return;
        }
        self.sync_pending.insert(name.into());
        self.addon_states.insert(name.into(), "Sincronizando...".into());
        let name = name.to_owned();
        let tx = self.account_tx.clone();
        std::thread::spawn(move || {
            let result = stremio_account::install_addon(&key, &host, port);
            let _ = tx.send(AccountEvent::Addon(name, result));
        });
    }
    fn sync_all(&mut self) {
        for (name, _, port, _) in SERVICES {
            if self.states.get(name).map(String::as_str) == Some("Online") { self.sync_addon(name, port); }
        }
    }
    fn start_all(&mut self, install: bool) {
        for (name, _, port, _) in SERVICES {
            self.start(name);
            if install && self.jobs.contains_key(name) { self.sync_addon(name, port); }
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
            }
        }
    }
    fn account_ui(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            label(ui, "Conta Stremio", 22., INK);
            label(ui, &self.account_status, 14., MUTED);
            if self.auth_key.is_none() {
                label(ui, "E-mail", 14., INK);
                input(ui, &mut self.email, "E-mail", false);
                label(ui, "Senha", 14., INK);
                input(ui, &mut self.password, "Senha", true);
                if self.login_pending { ui.spinner(); }
                else if action(ui, "Conectar conta", BRAND, 180.) { self.login_account(); }
            } else if self.sync_pending.is_empty() && small(ui, "Desconectar") {
                match stremio_account::logout() {
                    Ok(()) => { self.auth_key = None; self.account_status = "Desconectado".into(); self.addon_states.clear(); }
                    Err(e) => self.account_status = e,
                }
            }
            ui.separator();
            label(ui, "IPv4 do servidor", 14., INK);
            input(ui, &mut self.host, "192.168.1.100", false);
            if small(ui, "Detectar IP") {
                match stremio_account::local_ip() { Ok(ip) => self.host = ip, Err(e) => self.account_status = e }
            }
            ui.checkbox(&mut self.auto_install, "Instalar addons automaticamente ao iniciar");
            for (name, _, port, _) in SERVICES {
                ui.horizontal(|ui| {
                    label(ui, format!("{name} · {port}"), 14., INK);
                    let state = self.addon_states.get(name).map(String::as_str).unwrap_or("Não verificado");
                    status_badge(ui, state, if state == "Instalado" { GREEN } else { MUTED });
                });
            }
            if self.auth_key.is_some() {
                if action(ui, "Iniciar e instalar todos", BRAND, ui.available_width()) { self.start_all(true); }
                if action(ui, "Sincronizar servidores online", BRAND, ui.available_width()) { self.sync_all(); }
            }
        });
    }
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (account_tx, account_rx) = mpsc::channel();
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
            addon_states: HashMap::new(),
            account_tx,
            account_rx,
            root,
            page: 0,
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
                return Err(format!("Porta {port} já ocupada."));
            }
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
        self.states.insert(key.into(), "Parado".into());
        self.logs.push(format!("[{key}] Encerrado."));
    }
    fn clone_control(&mut self, ui: &mut Ui, folder: &str) {
        let key = format!("clone:{folder}");
        if self.jobs.contains_key(&key) {
            label(ui, "Preparando...", 13., PURPLE);
        } else {
            if small(
                ui,
                if folder == "stremio-tv-tools" {
                    "Preparar"
                } else if !self.git_available {
                    "Baixar"
                } else {
                    "Clonar"
                },
            ) {
                self.start(&key);
            }
            if self.states.get(&key).is_some_and(|s| s == "Falhou") {
                label(ui, "Falhou: veja Atividade", 12., Color32::LIGHT_RED);
            }
        }
    }
    fn controls(&mut self, ui: &mut Ui, key: &str) {
        let active = self.jobs.contains_key(key);
        if active {
            if button(ui, "Parar", Color32::from_rgb(111, 48, 73)) {
                self.stop(key)
            }
        } else if button(
            ui,
            if key == "tv" {
                "Instalar"
            } else if key == "apk" || key == "zip" {
                "Compilar"
            } else {
                "Iniciar"
            },
            Color32::from_rgb(100, 76, 206),
        ) {
            self.start(key)
        }
    }
    fn status(&self, key: &str) -> (&str, Color32) {
        let s = self.states.get(key).map(String::as_str).unwrap_or("Parado");
        (
            s,
            if s == "Online" || s == "Concluído" {
                GREEN
            } else if s == "Executando" {
                PURPLE
            } else if s == "Falhou" {
                Color32::LIGHT_RED
            } else {
                MUTED
            },
        )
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
        if self.auto_install { for (name, port) in newly_online { self.sync_addon(&name, port); } }
        for (k, ok) in finished {
            self.jobs.remove(&k);
            self.states
                .insert(k, if ok { "Concluído" } else { "Falhou" }.into());
        }
        SidePanel::left("nav")
            .exact_width(240.)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(20, 23, 32))
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.add_space(14.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(42., 42.), Sense::hover());
                    ui.painter().rect_filled(r, 12, BRAND);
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
                        label(ui, "Stremio", 22., INK);
                        label(ui, "CONTROL CENTER", 10., MUTED);
                    });
                });
                ui.add_space(36.);
                label(ui, "  WORKSPACE", 11., MUTED);
                ui.add_space(8.);
                for (i, t) in [
                    "Visão geral",
                    "Instalar na TV",
                    "Gerar pacotes",
                    "Configurações",
                    "Atividade",
                ]
                .iter()
                .enumerate()
                {
                    if nav_item(ui, i, t, self.page == i) {
                        self.page = i;
                    }
                    ui.add_space(5.);
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    label(
                        ui,
                        concat!("  v", env!("CARGO_PKG_VERSION"), "  /  WINDOWS"),
                        11.,
                        MUTED,
                    );
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10., 10.), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4., GREEN);
                        label(ui, "Ambiente local", 14., GREEN);
                    });
                    ui.separator();
                });
            });
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(32)).show(ctx,|ui|{
            ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                ui.set_width(ui.available_width());
                match self.page {
                    0=>{
                        heading(ui,"Visão geral","Gerencie seu ecossistema Stremio em um só lugar.");
                        let found=PROJECTS.iter().filter(|p|self.root.join(p).is_dir()).count();
                        let online=SERVICES.iter().filter(|s|self.states.get(s.0).map(String::as_str)==Some("Online")).count();
                        ui.columns(3,|cols|{
                            for(i,(t,v,c))in [("PROJETOS",format!("{found}/11"),PURPLE),("ONLINE",format!("{online}/5"),GREEN),("EM EXECUÇÃO",self.jobs.len().to_string(),Color32::LIGHT_BLUE)].into_iter().enumerate(){
                                card(&mut cols[i],|ui|{label(ui,t,11.,MUTED);ui.add_space(8.);label(ui,v,32.,c);});
                            }
                        });
                        if found < PROJECTS.len(){
                            ui.add_space(14.);
                            card(ui,|ui|{label(ui,"Seu workspace está incompleto",17.,INK);label(ui,"Selecione a pasta dos checkouts em Configurações para habilitar os serviços ausentes.",13.,MUTED);ui.add_space(8.);if small(ui,"Configurações"){self.page=3;}});
                        }
                        ui.add_space(26.);label(ui,"Servidores",22.,INK);label(ui,"Inicie e pare os addons de forma independente.",13.,MUTED);ui.add_space(10.);
                        ui.horizontal(|ui| {
                            if action(ui, "Iniciar todos", BRAND, 160.) { self.start_all(false); }
                            if action(ui, "Parar todos", Color32::from_rgb(111,48,73), 160.) { for (name, _, _, _) in SERVICES { self.stop(name); } }
                        });
                        for(k,folder,port,desc)in SERVICES{
                            card(ui,|ui|{ui.horizontal(|ui|{
                                Frame::new().fill(Color32::from_rgb(48,40,77)).corner_radius(10).inner_margin(10).show(ui,|ui|{label(ui,&k[..1],20.,PURPLE);});
                                ui.vertical(|ui|{label(ui,k,17.,INK);label(ui,format!("Porta {port}"),12.,MUTED);});
                                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                    if self.root.join(folder).is_dir(){self.controls(ui,k)}else{self.clone_control(ui,folder);}
                                    let(s,c)=self.status(k);status_badge(ui,s,c);
                                });
                            });ui.add_space(6.);label(ui,desc,13.,MUTED);});ui.add_space(9.);
                        }
                    },
                    1=>{
                        heading(ui,"Instalar na TV","Envie o seu fork para a televisão pela rede local.");
                        card(ui,|ui|{
                            label(ui,"01  /  Plataforma",19.,INK);label(ui,"Selecione o sistema operacional da sua TV.",13.,MUTED);ui.add_space(14.);
                            ui.columns(2,|cols|{for(i,(lg,title,sub))in [(true,"LG webOS","Pacote IPK"),(false,"Samsung Tizen","Pacote WGT")].into_iter().enumerate(){
                                let selected=self.lg==lg;
                                if cols[i].add_sized([cols[i].available_width(),72.],Button::new(RichText::new(format!("{title}\n{sub}")).size(16.).color(INK)).fill(if selected{Color32::from_rgb(58,47,99)}else{FIELD}).stroke(Stroke::new(1.5_f32,if selected{PURPLE}else{LINE})).corner_radius(12)).clicked(){self.lg=lg;}
                            }});
                        });
                        ui.add_space(14.);
                        card(ui,|ui|{
                            label(ui,"02  /  Conexão",19.,INK);ui.add_space(14.);
                            label(ui,"Endereço IPv4",14.,INK);input(ui,&mut self.ip,"192.168.1.100",false);ui.add_space(14.);
                            if self.lg{label(ui,"Código do Developer Mode",14.,INK);input(ui,&mut self.code,"6 caracteres",true);}else{label(ui,"Perfil de assinatura Tizen (opcional)",14.,INK);input(ui,&mut self.profile,"default",false);}
                            ui.add_space(10.);
                            Frame::new().fill(Color32::from_rgb(32,38,56)).corner_radius(9).inner_margin(12).show(ui,|ui|{
                                label(ui,"Antes de instalar",13.,Color32::LIGHT_BLUE);
                                label(ui,if self.lg{"Ative Developer Mode e Key Server na televisão."}else{"Ative o modo desenvolvedor, autorize o IP deste PC e configure um certificado no Tizen Studio."},13.,MUTED);
                            });
                            ui.add_space(18.);
                            ui.horizontal(|ui|{self.controls(ui,"tv");let(s,c)=self.status("tv");status_badge(ui,s,c);});
                        });
                    },
                    2=>{
                        heading(ui,"Gerar pacotes","Compile o seu fork para outras plataformas.");
                        for(k,t,d,out)in [("apk","Android","APK release por arquitetura","stremio-mobile/android/app/build/outputs/apk/release"),("zip","Windows","ZIP portátil com executável","stremio-shell-ng/dist")]{
                            card(ui,|ui|{label(ui,t,24.,INK);label(ui,d,14.,MUTED);ui.add_space(18.);ui.horizontal(|ui|{self.controls(ui,k);if small(ui,"Abrir saída"){let _=Command::new("explorer").arg(self.root.join(out)).spawn();}let(s,c)=self.status(k);status_badge(ui,s,c);});});ui.add_space(14.);
                        }
                    },
                    3=>{
                        heading(ui,"Configurações","Mantenha os checkouts e serviços organizados.");
                        self.account_ui(ui); ui.add_space(14.);
                        card(ui,|ui|{label(ui,"Workspace",20.,INK);label(ui,self.root.display().to_string(),14.,MUTED);ui.add_space(10.);if self.jobs.is_empty()&&small(ui,"Escolher pasta"){if let Some(p)=rfd::FileDialog::new().set_directory(&self.root).pick_folder(){self.root=p;}}ui.add_space(20.);label(ui,"Torrentio / banco próprio (opcional)",14.,INK);input(ui,&mut self.db,"Vazio: catálogo público + filtros locais",true);});
                        ui.add_space(14.);card(ui,|ui|{label(ui,"Projetos detectados",20.,INK);ui.add_space(12.);for p in PROJECTS{ui.horizontal(|ui|{let ok=self.root.join(p).is_dir();status_badge(ui,if ok{"OK"}else{"Ausente"},if ok{GREEN}else{MUTED});label(ui,p,14.,INK);if !ok{self.clone_control(ui,p);}});}});
                    },
                    _=>{
                        heading(ui,"Atividade","Acompanhe os logs de todos os serviços e operações.");
                        ui.horizontal(|ui|{
                            if small(ui,"Limpar logs"){self.logs.clear();}
                            if small(ui,"Copiar logs"){ui.ctx().copy_text(self.logs.join("\n"));}
                            label(ui,format!("{} registros",self.logs.len()),13.,MUTED);
                        });
                        ui.add_space(12.);
                        input(ui,&mut self.log_filter,"Buscar por serviço ou mensagem…",false);
                        ui.add_space(12.);
                        let filter=self.log_filter.to_lowercase();
                        card(ui,|ui|{
                            let mut found=false;
                            for l in self.logs.iter().filter(|l|l.to_lowercase().contains(&filter)){
                                found=true;
                                ui.add(Label::new(RichText::new(l).monospace().size(12.).color(MUTED)).wrap());
                            }
                            if !found{label(ui,if self.logs.is_empty(){"Nenhuma atividade registrada."}else{"Nenhum registro corresponde à busca."},14.,MUTED);}
                        });
                    }
                }
            });
        });
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1100., 780.])
            .with_min_inner_size([850., 650.]),
        ..Default::default()
    };
    eframe::run_native(
        "Stremio Control Center",
        options,
        Box::new(|cc| {
            let mut style = (*cc.egui_ctx.style()).clone();
            cc.egui_ctx.set_theme(ThemePreference::Dark);
            style.visuals = Visuals::dark();
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(Color32::from_rgb(230, 232, 245));
            style.spacing.item_spacing = vec2(10., 7.);
            style.visuals.extreme_bg_color = FIELD;
            style.visuals.faint_bg_color = CARD;
            style.visuals.widgets.inactive.bg_fill = CARD;
            style.visuals.widgets.inactive.weak_bg_fill = CARD;
            style.visuals.widgets.inactive.fg_stroke = Stroke::new(1_f32, INK);
            style.visuals.widgets.hovered.fg_stroke = Stroke::new(1_f32, INK);
            style.visuals.widgets.active.fg_stroke = Stroke::new(1_f32, INK);
            style.visuals.selection.bg_fill = BRAND;
            cc.egui_ctx.set_style_of(Theme::Dark, style);
            Ok(Box::new(App::new()))
        }),
    )
}
