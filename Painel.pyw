import json
import os
from pathlib import Path
import queue
import socket
import threading
import tkinter as tk
from tkinter import filedialog, messagebox, simpledialog, ttk
from tkinter.scrolledtext import ScrolledText

from jobs import Task
from tasks import PROJECTS, SERVICES, discover

SETTINGS = Path(os.environ["LOCALAPPDATA"]) / "StremioPainel" / "workspace.json"
BG, CARD, TEXT, MUTED, ACCENT = "#141520", "#202232", "#f0f1fa", "#b4b7ce", "#a998ff"


class Panel:
    def __init__(self, win):
        self.win = win
        win.title("Stremio • Painel desktop")
        win.geometry("850x740")
        win.minsize(720, 610)
        win.configure(bg=BG)
        style = ttk.Style(win)
        style.theme_use("clam")
        style.configure(".", font=("Segoe UI", 10), background=BG, foreground=TEXT)
        style.configure("TFrame", background=BG)
        style.configure("TLabel", background=BG)
        style.configure("TButton", background=CARD, foreground=TEXT, padding=(12, 5), borderwidth=0)
        style.map("TButton", background=[("active", "#44415d")], foreground=[("disabled", "#818398")])
        style.configure("TNotebook.Tab", padding=(18, 8), background=CARD, foreground=MUTED)
        style.map("TNotebook.Tab", background=[("selected", "#39344e")], foreground=[("selected", "white")])
        style.configure("TEntry", fieldbackground="#faf9ff", foreground="#202030")
        style.map("TCombobox", fieldbackground=[("readonly", "#faf9ff")], foreground=[("readonly", "#202030")])
        self.tasks, self.rows = {}, {}
        self.events = queue.Queue()
        self.root = Path(__file__).resolve().parent.parent
        try:
            saved = Path(json.loads(SETTINGS.read_text(encoding="utf8"))["root"])
            if saved.is_dir():
                self.root = saved
        except (OSError, ValueError, KeyError, TypeError):
            pass
        body = ttk.Frame(win, padding=(24, 16))
        body.pack(fill="both", expand=True)
        ttk.Label(body, text="Painel Stremio", font=("Segoe UI", 22, "bold")).pack(anchor="w")
        bar = ttk.Frame(body)
        bar.pack(fill="x", pady=(5, 14))
        self.workspace = ttk.Button(bar, command=self.choose)
        self.workspace.pack(side="left")
        self.count = ttk.Label(bar, foreground=MUTED)
        self.count.pack(side="left", padx=10)
        ttk.Button(bar, text="Ver projetos", command=self.inventory).pack(side="right")
        tabs = ttk.Notebook(body)
        tabs.pack(fill="x")
        services, builds, tv = [ttk.Frame(tabs, padding=16) for _ in range(3)]
        for page, title in ((services, "Servidores"), (tv, "Instalar na TV"), (builds, "Gerar pacotes")):
            tabs.add(page, text=title)
        for name, (_, port) in SERVICES.items():
            self.row(services, name, name, f"Porta {port}", "Iniciar")
        self.row(builds, "apk", "Android", "APK por arquitetura", "Gerar APK")
        self.row(builds, "zip", "Windows", "ZIP portátil com executável", "Gerar ZIP")
        for label, path in (("Abrir pasta dos APKs", "stremio-mobile/android/app/build/outputs/apk/release"),
                            ("Abrir pasta do ZIP", "stremio-shell-ng/dist")):
            ttk.Button(builds, text=label, command=lambda p=path: self.open_folder(p)).pack(anchor="w", pady=3)
        self.platform = tk.StringVar(value="LG webOS")
        self.ip, self.code, self.profile = tk.StringVar(), tk.StringVar(), tk.StringVar()
        form = ttk.Frame(tv)
        form.pack(fill="x")
        ttk.Label(form, text="Sistema da TV").grid(row=0, column=0, sticky="w")
        selector = ttk.Combobox(form, state="readonly", values=["LG webOS", "Samsung Tizen"], textvariable=self.platform, width=18)
        selector.grid(row=1, column=0, padx=(0, 12))
        ttk.Label(form, text="Endereço IPv4").grid(row=0, column=1, sticky="w")
        ttk.Entry(form, textvariable=self.ip, width=19).grid(row=1, column=1, padx=(0, 12))
        field = ttk.Label(form)
        field.grid(row=0, column=2, sticky="w")
        entry = ttk.Entry(form, width=23)
        entry.grid(row=1, column=2)
        hint = ttk.Label(tv, foreground=MUTED, wraplength=620)
        hint.pack(anchor="w", pady=12)
        def system_changed(*_):
            lg = self.platform.get() == "LG webOS"
            field.configure(text="Código da LG" if lg else "Perfil Tizen (opcional)")
            entry.configure(textvariable=self.code if lg else self.profile, show="•" if lg else "")
            hint.configure(text="Na TV, abra Developer Mode e ative Developer Mode e Key Server." if lg else
                           "Ative o modo desenvolvedor na TV, autorize o IP do PC e configure o certificado Samsung no Tizen Studio.")
        selector.bind("<<ComboboxSelected>>", system_changed)
        system_changed()
        self.row(tv, "tv", "Stremio TV", "Compilar e enviar pela rede local", "Instalar")
        ttk.Label(body, text="Atividade", font=("Segoe UI", 12, "bold")).pack(anchor="w", pady=(15, 5))
        self.log = ScrolledText(body, height=7, wrap="word", bg="#101119", fg="#e6e5f2",
                                font=("Consolas", 9), relief="flat", padx=8, pady=7, state="disabled")
        self.log.pack(fill="both", expand=True)
        self.refresh()
        win.protocol("WM_DELETE_WINDOW", self.close)
        win.after(150, self.tick)

    def row(self, parent, key, title, detail, action):
        row = ttk.Frame(parent)
        row.pack(fill="x", pady=5)
        ttk.Label(row, text=title, font=("Segoe UI", 11, "bold"), width=15).pack(side="left")
        ttk.Label(row, text=detail, foreground=MUTED).pack(side="left")
        stop = ttk.Button(row, text="Parar", command=lambda: self.tasks[key].stop(), state="disabled")
        stop.pack(side="right")
        start = ttk.Button(row, text=action, command=lambda: self.start(key))
        start.pack(side="right", padx=5)
        status = ttk.Label(row, text="Parado" if key in SERVICES else "Disponível", foreground=ACCENT)
        status.pack(side="right", padx=5)
        self.rows[key] = start, stop, status

    def refresh(self):
        self.projects = discover(self.root)
        self.workspace.configure(text=f"Escolher pasta · {self.root}")
        self.count.configure(text=f"{len(self.projects)} de {len(PROJECTS)} projetos")
        for key, (start, _, _) in self.rows.items():
            required = [SERVICES[key][0]] if key in SERVICES else {
                "apk": ["stremio-mobile"], "zip": ["stremio-web", "stremio-shell-ng"], "tv": ["stremio-tv"]
            }[key]
            start.configure(state="normal" if key not in self.tasks and all(x in self.projects for x in required) else "disabled")
        self.workspace.configure(state="disabled" if self.tasks else "normal")

    def inventory(self):
        messagebox.showinfo("Projetos detectados", "\n".join(f"{'✓' if n in self.projects else '—'}  {n}" for n in PROJECTS))

    def choose(self):
        path = filedialog.askdirectory(initialdir=self.root)
        if path:
            self.root = Path(path)
            SETTINGS.parent.mkdir(parents=True, exist_ok=True)
            SETTINGS.write_text(json.dumps({"root": path}), encoding="utf8")
            self.refresh()

    def open_folder(self, path):
        target = self.root / path
        if target.is_dir():
            os.startfile(target)
        else:
            messagebox.showinfo("Saída do build", "Gere o pacote para criar esta pasta.")

    def start(self, key):
        if key in self.tasks:
            return
        data = dict(root=str(self.root), action=key)
        if key == "Torrentio" and not os.getenv("DATABASE_URI"):
            uri = simpledialog.askstring("Torrentio", "DATABASE_URI do PostgreSQL com o catálogo do fork", show="•")
            if not uri:
                return
            data["database"] = uri
        if key == "tv":
            data.update(platform=self.platform.get(), ip=self.ip.get(), code=self.code.get(), profile=self.profile.get())
        try:
            job = Task(data)
        except OSError as exc:
            messagebox.showerror("Falha ao iniciar", str(exc))
            return
        self.tasks[key] = job
        self.rows[key][1].configure(state="normal")
        self.rows[key][2].configure(text="Iniciando" if key in SERVICES else "Executando")
        self.refresh()
        def read_output():
            with job.process.stdout as stdout:
                for raw in stdout:
                    line = raw.decode("utf8", errors="replace").rstrip()
                    if line and "[webpack.Progress]" not in line:
                        for secret in (data.get("code"), data.get("database") or os.getenv("DATABASE_URI")):
                            if secret:
                                line = line.replace(secret, "••••")
                        self.events.put((key, line))
            self.events.put((key, job.process.wait()))
        threading.Thread(target=read_output, daemon=True).start()

    def tick(self):
        lines = []
        for _ in range(150):
            try:
                key, item = self.events.get_nowait()
            except queue.Empty:
                break
            if isinstance(item, int):
                job = self.tasks.pop(key)
                job.release()
                state = "Parado" if job.stopping else ("Concluído" if not item else "Falhou")
                self.rows[key][1].configure(state="disabled")
                self.rows[key][2].configure(text=state)
                self.refresh()
                item = state
            lines.append(f"[{key}] {item}\n")
        if lines:
            self.log.configure(state="normal")
            self.log.insert("end", "".join(lines))
            count = int(self.log.index("end-1c").split(".")[0])
            if count > 700:
                self.log.delete("1.0", f"{count-600}.0")
            self.log.see("end")
            self.log.configure(state="disabled")
        for key, job in self.tasks.items():
            if job.stopping:
                self.rows[key][2].configure(text="Parando")
            elif key in SERVICES and self.rows[key][2].cget("text") != "Online":
                with socket.socket() as sock:
                    sock.settimeout(.01)
                    ready = sock.connect_ex(("127.0.0.1", SERVICES[key][1])) == 0
                self.rows[key][2].configure(text="Online" if ready else "Iniciando")
        self.win.after(650, self.tick)

    def close(self):
        if self.tasks and not messagebox.askyesno("Fechar painel", "Encerrar as tarefas e servidores iniciados por este painel?"):
            return
        for job in self.tasks.values():
            job.stop()
        self.win.destroy()


if __name__ == "__main__":
    window = tk.Tk()
    Panel(window)
    window.mainloop()
