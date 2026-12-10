#![windows_subsystem = "windows"]
use eframe::egui::*;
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
const BG: Color32 = Color32::from_rgb(14, 16, 25);
const CARD: Color32 = Color32::from_rgb(25, 29, 43);
const MUTED: Color32 = Color32::from_rgb(150, 160, 183);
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
struct App {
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
}
fn label(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(s.into()).size(size).color(color));
}
fn heading(ui: &mut Ui, title: &str, sub: &str) {
    label(ui, title, 30., Color32::WHITE);
    label(ui, sub, 15., MUTED);
    ui.add_space(20.);
}
fn card(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(CARD)
        .corner_radius(14)
        .inner_margin(18)
        .stroke(Stroke::new(1_f32, Color32::from_rgb(42, 48, 65)))
        .show(ui, f);
}
fn button(ui: &mut Ui, t: &str, color: Color32) -> bool {
    ui.add(
        Button::new(RichText::new(t).size(14.).strong().color(Color32::WHITE))
            .fill(color)
            .corner_radius(8)
            .min_size(vec2(104., 36.)),
    )
    .clicked()
}
impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let root = std::env::var_os("STREMIO_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"A:\Projetos"));
        Self {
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
        if key == "Torrentio" && self.db.is_empty() {
            return Err("Informe DATABASE_URI nas configurações.".into());
        }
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
                    for line in r.lines().map_while(Result::ok) {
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
    fn controls(&mut self, ui: &mut Ui, key: &str) {
        let active = self.jobs.contains_key(key);
        if active {
            if button(ui, "■  Parar", Color32::from_rgb(111, 48, 73)) {
                self.stop(key)
            }
        } else if button(
            ui,
            if key == "tv" {
                "Instalar"
            } else if key == "apk" || key == "zip" {
                "Compilar"
            } else {
                "▶  Iniciar"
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
                    self.states.insert(k.clone(), "Online".into());
                }
            }
        }
        for (k, ok) in finished {
            self.jobs.remove(&k);
            self.states
                .insert(k, if ok { "Concluído" } else { "Falhou" }.into());
        }
        SidePanel::left("nav")
            .exact_width(220.)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(19, 22, 34))
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.add_space(12.);
                label(ui, "◆  STREMIO", 23., PURPLE);
                label(ui, "CONTROL CENTER  /  V2", 11., MUTED);
                ui.add_space(34.);
                for (i, t) in [
                    "◉   Visão geral",
                    "▣   Instalar na TV",
                    "▱   Gerar pacotes",
                    "⚙   Configurações",
                    "≡   Atividade",
                ]
                .iter()
                .enumerate()
                {
                    if ui
                        .add_sized(
                            [180., 44.],
                            Button::new(RichText::new(*t).size(15.))
                                .fill(if self.page == i {
                                    Color32::from_rgb(65, 52, 115)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(10),
                        )
                        .clicked()
                    {
                        self.page = i
                    };
                    ui.add_space(7.);
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    label(ui, "WINDOWS  •  RUST", 11., MUTED);
                    label(ui, "●  Ambiente local", 14., GREEN);
                });
            });
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(28)).show(ctx,|ui|{
   ScrollArea::vertical().show(ui,|ui|{match self.page {
    0=>{heading(ui,"Visão geral","Controle seus serviços e projetos em um só lugar.");
     ui.horizontal(|ui|{for (title,value,col) in [("PROJETOS",format!("{}/11",PROJECTS.iter().filter(|p|self.root.join(p).is_dir()).count()),PURPLE),("SERVIÇOS",format!("{}/5",SERVICES.iter().filter(|s|self.jobs.contains_key(s.0)).count()),GREEN),("TAREFAS",self.jobs.len().to_string(),Color32::LIGHT_BLUE)]{card(ui,|ui|{ui.set_min_width(140.);label(ui,title,11.,MUTED);label(ui,value,31.,col);});}});
     ui.add_space(24.);label(ui,"Servidores locais",21.,Color32::WHITE);ui.add_space(8.);
     for(k,folder,port,desc)in SERVICES {card(ui,|ui|{ui.horizontal(|ui|{ui.vertical(|ui|{label(ui,k,18.,Color32::WHITE);label(ui,format!("{desc}  ·  :{port}"),13.,MUTED);});ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if self.root.join(folder).is_dir(){self.controls(ui,k)}else{label(ui,"Não encontrado",13.,MUTED)}let(s,c)=self.status(k);label(ui,format!("● {s}"),13.,c);});});});ui.add_space(8.);}
    },
    1=>{heading(ui,"Instalar na TV","Compile e instale seu fork pela rede local.");card(ui,|ui|{ui.label("PLATAFORMA");ui.horizontal(|ui|{ui.selectable_value(&mut self.lg,true,"LG webOS");ui.selectable_value(&mut self.lg,false,"Samsung Tizen");});ui.add_space(20.);ui.label("Endereço IPv4");ui.add(TextEdit::singleline(&mut self.ip).hint_text("192.168.1.100").desired_width(300.));ui.add_space(12.);if self.lg{ui.label("Código do Developer Mode");ui.add(TextEdit::singleline(&mut self.code).password(true).desired_width(300.));label(ui,"Ative Developer Mode e Key Server na TV.",13.,MUTED);}else{ui.label("Perfil de assinatura Tizen (opcional)");ui.text_edit_singleline(&mut self.profile);label(ui,"Autorize o IP do PC na TV e configure o certificado no Tizen Studio.",13.,MUTED);}ui.add_space(20.);self.controls(ui,"tv");let(s,c)=self.status("tv");label(ui,s,14.,c);});},
    2=>{heading(ui,"Gerar pacotes","Distribua seu fork para Android e Windows.");for(k,t,d,out) in [("apk","Android","APK release por arquitetura","stremio-mobile/android/app/build/outputs/apk/release"),("zip","Windows","ZIP portátil com executável","stremio-shell-ng/dist")]{card(ui,|ui|{label(ui,t,23.,PURPLE);label(ui,d,15.,MUTED);ui.add_space(14.);ui.horizontal(|ui|{self.controls(ui,k);if ui.button("Abrir saída").clicked(){let _=Command::new("explorer").arg(self.root.join(out)).spawn();}let(s,c)=self.status(k);label(ui,s,14.,c);});});ui.add_space(12.);}},
    3=>{heading(ui,"Configurações","Configure os checkouts e serviços do seu ambiente.");card(ui,|ui|{label(ui,"Pasta dos projetos",18.,Color32::WHITE);label(ui,self.root.display().to_string(),14.,MUTED);if self.jobs.is_empty()&&ui.button("Escolher pasta…").clicked(){if let Some(p)=rfd::FileDialog::new().set_directory(&self.root).pick_folder(){self.root=p;}}ui.add_space(12.);ui.label("Torrentio · DATABASE_URI");ui.add(TextEdit::singleline(&mut self.db).password(true).desired_width(440.));});ui.add_space(16.);card(ui,|ui|{for p in PROJECTS{label(ui,format!("{}  {p}",if self.root.join(p).is_dir(){"●"}else{"○"}),14.,if self.root.join(p).is_dir(){GREEN}else{MUTED});}});},
    _=>{heading(ui,"Atividade","Logs de compilação, instalação e serviços.");if ui.button("Limpar logs").clicked(){self.logs.clear();}card(ui,|ui|{for l in &self.logs{ui.label(RichText::new(l).monospace().size(12.).color(MUTED));}});}
   }});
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
            style.visuals = Visuals::dark();
            style.visuals.panel_fill = BG;
            style.visuals.override_text_color = Some(Color32::from_rgb(230, 232, 245));
            style.spacing.item_spacing = vec2(10., 7.);
            cc.egui_ctx.set_style(style);
            Ok(Box::new(App::new()))
        }),
    )
}
