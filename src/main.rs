#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]
 
mod config;
mod store;
 
use config::*;
use std::collections::HashMap;
use store::*;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use url::Url;
use wry::{PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};
 
#[derive(Debug)]
enum Ev {
    Title(usize, String),
    Url(usize, String),
    Loading(usize, bool),
    NewTab(String),
    Chrome(String),
    Page(String),
}
 
struct Tab {
    id: usize,
    view: WebView,
    title: String,
    url: String,
    loading: bool,
    zoom: f64,
}
 
struct App {
    cfg: Config,
    store: Store,
    window: Window,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
    ctx: WebContext,
    chrome: WebView,
    tabs: Vec<Tab>,
    active: usize,
    next_id: usize,
    proxy: EventLoopProxy<Ev>,
    /// каноническая комбинация -> действие
    hotkeys: HashMap<String, String>,
}
 
/// Приводит "Ctrl+Shift+T" к виду "ctrl+shift+t" (порядок: ctrl, alt, meta, shift, клавиша)
fn canon(combo: &str) -> String {
    let lower = combo.trim().to_lowercase();
    let (rest, key) = if lower.ends_with("++") {
        (&lower[..lower.len() - 2], "+".to_string())
    } else if let Some((r, k)) = lower.rsplit_once('+') {
        (r, k.to_string())
    } else {
        ("", lower.clone())
    };
    let key = match key.as_str() {
        "esc" => "escape".into(),
        "arrowleft" => "left".into(),
        "arrowright" => "right".into(),
        "arrowup" => "up".into(),
        "arrowdown" => "down".into(),
        k => k.to_string(),
    };
    let (mut ctrl, mut alt, mut meta, mut shift) = (false, false, false, false);
    for m in rest.split('+').filter(|m| !m.is_empty()) {
        match m.trim() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "meta" | "cmd" | "super" | "win" => meta = true,
            "shift" => shift = true,
            _ => {}
        }
    }
    let mut out = vec![];
    if ctrl { out.push("ctrl".to_string()) }
    if alt { out.push("alt".to_string()) }
    if meta { out.push("meta".to_string()) }
    if shift { out.push("shift".to_string()) }
    out.push(key);
    out.join("+")
}
 
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
 
fn data_url(html: &str) -> String {
    use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
    format!("data:text/html;charset=utf-8,{}", utf8_percent_encode(html, NON_ALPHANUMERIC))
}
 
impl App {
    fn chrome_height(&self) -> u32 {
        self.cfg.theme.tab_height + self.cfg.theme.toolbar_height
    }
 
    fn normalize(&self, input: &str) -> String {
        let s = input.trim();
        if s.is_empty() {
            return self.cfg.homepage.clone();
        }
        if let Ok(u) = Url::parse(s) {
            if matches!(u.scheme(), "http" | "https" | "file" | "about" | "data") {
                return s.to_string();
            }
        }
        if !s.contains(' ') && (s.contains('.') || s.starts_with("localhost")) {
            let scheme = if s.starts_with("localhost") || s.starts_with("127.") { "http" } else { "https" };
            let candidate = format!("{scheme}://{s}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }
        // Префикс-поисковик: "google rust lifetimes"
        let mut engine = self.cfg.search_engine.clone();
        let mut query = s;
        if let Some((first, rest)) = s.split_once(' ') {
            if self.cfg.search_engines.contains_key(first) {
                engine = first.to_string();
                query = rest;
            }
        }
        let template = self
            .cfg
            .search_engines
            .get(&engine)
            .cloned()
            .unwrap_or_else(|| "https://duckduckgo.com/?q={}".into());
        use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
        template.replace("{}", &utf8_percent_encode(query, NON_ALPHANUMERIC).to_string())
    }
 
    fn internal_page(&self, kind: &str) -> String {
        let t = &self.cfg.theme;
        let (title, entries): (&str, Vec<&Entry>) = match kind {
            "bookmarks" => ("Закладки", self.store.bookmarks.iter().rev().collect()),
            _ => ("История", self.store.history.iter().rev().take(500).collect()),
        };
        let mut rows = String::new();
        for e in entries {
            let name = if e.title.is_empty() { &e.url } else { &e.title };
            rows += &format!(
                "<li><a href=\"{}\">{}</a><small>{}</small></li>",
                html_escape(&e.url),
                html_escape(name),
                html_escape(&e.url)
            );
        }
        if rows.is_empty() {
            rows = "<li><small>Пока пусто</small></li>".into();
        }
        format!(
            "<!doctype html><meta charset=utf-8><title>{title}</title><style>\
            body{{background:{bg};color:{fg};font:16px {font};max-width:860px;margin:40px auto;padding:0 20px}}\
            h1{{font-weight:600}}ul{{list-style:none;padding:0}}li{{padding:10px 12px;border-radius:{r}px;display:flex;flex-direction:column}}\
            li:hover{{background:{hover}}}a{{color:{accent};text-decoration:none}}small{{color:{dim};overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}\
            </style><h1>{title}</h1><ul>{rows}</ul>",
            bg = t.bg, fg = t.fg, font = t.font, r = t.radius, hover = t.tab_active_bg, accent = t.accent, dim = t.fg_dim,
        )
    }
 
    fn content_script(&self) -> String {
        let hk: HashMap<&String, &String> = if self.cfg.javascript_hotkeys_in_pages {
            self.hotkeys.iter().filter(|(_, a)| !matches!(a.as_str(), "quit" | "devtools")).collect()
        } else {
            HashMap::new()
        };
        let css = self.cfg.read_file(&self.cfg.user_css);
        let js = self.cfg.read_file(&self.cfg.user_js);
        format!(
            r#"(function(){{
if(window.top!==window)return;
const HK={hk};
addEventListener('keydown',function(e){{
  let k=e.key; if(k==='Shift'||k==='Control'||k==='Alt'||k==='Meta')return;
  const m=[]; if(e.ctrlKey)m.push('ctrl'); if(e.altKey)m.push('alt'); if(e.metaKey)m.push('meta');
  const letter=/^[a-z]$/i.test(k); if(e.shiftKey&&(k.length>1||letter))m.push('shift');
  k={{ArrowLeft:'left',ArrowRight:'right',ArrowUp:'up',ArrowDown:'down',Escape:'escape'}}[k]||k.toLowerCase();
  m.push(k); const a=HK[m.join('+')];
  if(a){{e.preventDefault();e.stopPropagation();window.ipc.postMessage(a);}}
}},true);
const css={css};
if(css){{const add=()=>{{const s=document.createElement('style');s.textContent=css;(document.head||document.documentElement).appendChild(s);}};
  if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',add);else add();}}
const js={js};
if(js){{try{{(0,eval)(js)}}catch(err){{console.error('[kbrowser user.js]',err)}}}}
}})();"#,
            hk = serde_json::to_string(&hk).unwrap(),
            css = serde_json::to_string(&css).unwrap(),
            js = serde_json::to_string(&js).unwrap(),
        )
    }
 
    fn open_tab(&mut self, url: &str) {
        let id = self.next_id;
        self.next_id += 1;
        let size = self.window.inner_size().to_logical::<u32>(self.window.scale_factor());
        let ch = self.chrome_height();
        let bounds = Rect { x: 0, y: ch as i32, width: size.width, height: size.height.saturating_sub(ch) };
 
        let script = self.content_script();
        let blocked = self.cfg.blocked_domains.clone();
        let dl_dir = self
            .cfg
            .download_dir
            .as_ref()
            .map(std::path::PathBuf::from)
            .or_else(dirs::download_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let (p_nav, p_title, p_load, p_new, p_ipc) =
            (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
 
        #[cfg(target_os = "linux")]
        let mut builder = {
            use wry::WebViewBuilderExtUnix;
            WebViewBuilder::new_gtk(&self.fixed)
        };
        #[cfg(not(target_os = "linux"))]
        let mut builder = WebViewBuilder::new_as_child(&self.window);
 
        builder = builder
            .with_url(url)
            .with_bounds(bounds)
            .with_devtools(self.cfg.devtools)
            .with_initialization_script(&script)
            .with_ipc_handler(move |m| {
                let _ = p_ipc.send_event(Ev::Page(m));
            })
            .with_navigation_handler(move |u| {
                if let Ok(parsed) = Url::parse(&u) {
                    if let Some(host) = parsed.host_str() {
                        if blocked.iter().any(|d| host == d || host.ends_with(&format!(".{d}"))) {
                            return false;
                        }
                    }
                }
                let _ = p_nav.send_event(Ev::Url(id, u));
                true
            })
            .with_new_window_req_handler(move |u| {
                let _ = p_new.send_event(Ev::NewTab(u));
                false
            })
            .with_document_title_changed_handler(move |t| {
                let _ = p_title.send_event(Ev::Title(id, t));
            })
            .with_on_page_load_handler(move |e, u| {
                let _ = p_load.send_event(Ev::Url(id, u));
                let _ = p_load.send_event(Ev::Loading(id, matches!(e, PageLoadEvent::Started)));
            })
            .with_download_started_handler(move |u, path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_owned())
                    .or_else(|| u.rsplit('/').next().map(std::ffi::OsString::from))
                    .unwrap_or_else(|| "download".into());
                *path = dl_dir.join(name);
                true
            });
        if let Some(ua) = &self.cfg.user_agent {
            builder = builder.with_user_agent(ua);
        }
        if self.cfg.incognito {
            builder = builder.with_incognito(true);
        } else {
            builder = builder.with_web_context(&mut self.ctx);
        }
 
        match builder.build() {
            Ok(view) => {
                if (self.cfg.default_zoom - 1.0).abs() > f64::EPSILON {
                    view.zoom(self.cfg.default_zoom);
                }
                self.tabs.push(Tab {
                    id,
                    view,
                    title: String::new(),
                    url: url.to_string(),
                    loading: true,
                    zoom: self.cfg.default_zoom,
                });
                self.switch(id);
            }
            Err(e) => eprintln!("[kbrowser] не удалось создать вкладку: {e}"),
        }
    }
 
    fn tab_index(&self, id: usize) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
 
    fn active_tab(&self) -> Option<&Tab> {
        self.tab_index(self.active).map(|i| &self.tabs[i])
    }
 
    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let i = self.tab_index(self.active)?;
        Some(&mut self.tabs[i])
    }
 
    fn switch(&mut self, id: usize) {
        if self.tab_index(id).is_none() {
            return;
        }
        self.active = id;
        for t in &self.tabs {
            t.view.set_visible(t.id == id);
        }
        self.layout();
        if let Some(t) = self.active_tab() {
            let _ = t.view.focus();
        }
        self.push_state();
    }
 
    /// true => закрыть приложение
    fn close_tab(&mut self, id: usize) -> bool {
        let Some(i) = self.tab_index(id) else { return false };
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            return true;
        }
        if self.active == id {
            let next = self.tabs[i.min(self.tabs.len() - 1)].id;
            self.switch(next);
        } else {
            self.push_state();
        }
        false
    }
 
    fn layout(&self) {
        let size = self.window.inner_size().to_logical::<u32>(self.window.scale_factor());
        let ch = self.chrome_height();
        let _ = self.chrome.set_bounds(Rect { x: 0, y: 0, width: size.width, height: ch });
        for t in &self.tabs {
            let _ = t.view.set_bounds(Rect {
                x: 0,
                y: ch as i32,
                width: size.width,
                height: size.height.saturating_sub(ch),
            });
        }
    }
 
    fn display_url(url: &str) -> String {
        if url.starts_with("data:") || url == "about:blank" { String::new() } else { url.to_string() }
    }
 
    fn push_state(&mut self) {
        let bookmarked = self.active_tab().map(|t| self.store.is_bookmarked(&t.url)).unwrap_or(false);
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|t| serde_json::json!({"id": t.id, "title": t.title, "url": Self::display_url(&t.url), "loading": t.loading}))
            .collect();
        let state = serde_json::json!({"tabs": tabs, "active": self.active, "bookmarked": bookmarked});
        let _ = self.chrome.evaluate_script(&format!("kb.setState({state})"));
        if let Some(t) = self.active_tab() {
            let title = if t.title.is_empty() { self.cfg.window_title.clone() } else { format!("{} — {}", t.title, self.cfg.window_title) };
            self.window.set_title(&title);
        }
    }
 
    fn navigate(&mut self, input: &str) {
        let s = input.trim();
        match s {
            "kb:bookmarks" | "kb:history" => {
                let page = data_url(&self.internal_page(&s[3..]));
                self.load(&page);
                return;
            }
            "kb:clear-history" => {
                self.store.clear_history();
                return;
            }
            _ => {}
            "new_tab" => {
                let home = self.cfg.homepage.clone();
                self.open_tab(&home);
                self.action("focus_url");
            }
            "close_tab" => return self.close_tab(self.active),
            "next_tab" | "prev_tab" => {
                if let Some(i) = self.tab_index(self.active) {
                    let n = self.tabs.len();
                    let j = if name == "next_tab" { (i + 1) % n } else { (i + n - 1) % n };
                    let id = self.tabs[j].id;
                    self.switch(id);
                }
            }
            "focus_url" => {
                self.chrome.focus();
                let _ = self.chrome.evaluate_script("kb.focusUrl()");
            }
            "reload" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.evaluate_script("location.reload()");
                }
            }
            "back" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.evaluate_script("history.back()");
                }
            }
            "forward" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.evaluate_script("history.forward()");
                }
            }
            "home" => {
                let h = self.cfg.homepage.clone();
                self.load(&h);
            }
            "bookmark" => {
                if let Some(t) = self.active_tab() {
                    if t.url.starts_with("http") {
                        let (u, ti) = (t.url.clone(), t.title.clone());
                        self.store.toggle_bookmark(&u, &ti);
                        self.push_state();
                    }
                }
            }
            "bookmarks" => self.navigate("kb:bookmarks"),
            "history" => self.navigate("kb:history"),
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                if let Some(t) = self.active_tab_mut() {
                    t.zoom = match name {
                        "zoom_in" => (t.zoom + 0.1).min(5.0),
                        "zoom_out" => (t.zoom - 0.1).max(0.3),
                        _ => 1.0,
                    };
                    t.view.zoom(t.zoom);
                }
            }
            "devtools" => {
                if let Some(t) = self.active_tab() {
                    t.view.open_devtools();
                }
            }
            "print" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.view.print();
                }
            }
            "quit" => return true,
            _ => {}
        }
        false
    }
 
    /// true => выйти
    fn handle(&mut self, ev: Ev) -> bool {
        match ev {
            Ev::Url(id, u) => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].url = u;
                    self.push_state();
                }
            }
            Ev::Title(id, title) => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].title = title;
                    self.push_state();
                }
            }
            Ev::Loading(id, loading) => {
                if let Some(i) = self.tab_index(id) {
                    self.tabs[i].loading = loading;
                    if !loading {
                        let (u, t) = (self.tabs[i].url.clone(), self.tabs[i].title.clone());
                        if u.starts_with("http") {
                            self.store.add_history(&u, &t);
                        }
                    }
                    self.push_state();
                }
            }
            Ev::NewTab(u) => self.open_tab(&u),
            // Сообщения от веб-страниц: принимаем только известные безопасные горячие клавиши
            Ev::Page(a) => {
                if self.hotkeys.values().any(|v| *v == a) && !matches!(a.as_str(), "quit" | "devtools") {
                    return self.action(&a);
                }
            }
            Ev::Chrome(m) => {
                let v: serde_json::Value = serde_json::from_str(&m).unwrap_or_default();
                match v["cmd"].as_str() {
                    Some("ready") => self.push_state(),
                    Some("action") => return self.action(v["name"].as_str().unwrap_or("")),
                    Some("navigate") => self.navigate(v["url"].as_str().unwrap_or("")),
                    Some("switch") => self.switch(v["id"].as_u64().unwrap_or(0) as usize),
                    Some("close") => return self.close_tab(v["id"].as_u64().unwrap_or(0) as usize),
                    Some("focus_page") => {
                        if let Some(t) = self.active_tab() {
                            let _ = t.view.focus();
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    }
}
 
fn log_error(msg: &str) {
    let _ = std::fs::create_dir_all(config_dir());
    let _ = std::fs::write(config_dir().join("error.log"), msg);
}
 
#[cfg(windows)]
fn ps(script: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
 
/// Показывает окно с сообщением. Возвращает true, если нажали «Да» (при yes_no).
fn show_message(title: &str, text: &str, yes_no: bool) -> bool {
    #[cfg(windows)]
    {
        let esc = |s: &str| s.replace('\'', "''");
        let buttons = if yes_no { "YesNo" } else { "OK" };
        let script = format!(
            "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('{}','{}','{}')",
            esc(text),
            esc(title),
            buttons
        );
        return ps(&script).map(|r| r == "Yes").unwrap_or(false);
    }
    #[cfg(not(windows))]
    {
        let _ = yes_no;
        eprintln!("{title}: {text}");
        false
    }
}
 
/// На Windows проверяет наличие WebView2 и при отсутствии предлагает скачать и поставить его.
#[cfg(windows)]
fn ensure_webview2() {
    if wry::webview_version().is_ok() {
        return;
    }
    if !show_message(
        "kbrowser",
        "Для работы нужен компонент Microsoft WebView2.\nСкачать и установить его сейчас? (около 2 МБ, права администратора не нужны)",
        true,
    ) {
        std::process::exit(1);
    }
    ps("$p = Join-Path $env:TEMP 'MicrosoftEdgeWebview2Setup.exe'; Invoke-WebRequest -UseBasicParsing -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $p; Start-Process $p -ArgumentList '/silent','/install' -Wait");
    if wry::webview_version().is_err() {
        show_message(
            "kbrowser",
            "Не удалось установить WebView2. Скачайте вручную:\nhttps://developer.microsoft.com/microsoft-edge/webview2/",
            false,
        );
        std::process::exit(1);
    }
}
 
fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("Критическая ошибка:\n{info}");
        log_error(&msg);
        show_message("kbrowser — ошибка", &format!("{msg}\n\nЛог: {}", config_dir().join("error.log").display()), false);
    }));
    #[cfg(windows)]
    ensure_webview2();
    if let Err(e) = run() {
        let msg = format!("Не удалось запустить браузер:\n{e}");
        log_error(&msg);
        show_message("kbrowser — ошибка", &format!("{msg}\n\nЛог: {}", config_dir().join("error.log").display()), false);
        std::process::exit(1);
    }
}
 
fn run() -> wry::Result<()> {
    let mut cfg = Config::load();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--incognito") {
        cfg.incognito = true;
    }
    let start_urls: Vec<String> = args.into_iter().filter(|a| !a.starts_with("--")).collect();
 
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(&cfg.window_title)
        .with_inner_size(LogicalSize::new(cfg.window_width, cfg.window_height))
        .build(&event_loop)
        .expect("не удалось создать окно");
 
    #[cfg(target_os = "linux")]
    let fixed = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = gtk::Fixed::new();
        window.default_vbox().expect("нет vbox").pack_start(&fixed, true, true, 0);
        fixed.show_all();
        fixed
    };
 
    // --- горячие клавиши ---
    let hotkeys: HashMap<String, String> = cfg
        .keybindings
        .iter()
        .map(|(action, combo)| (canon(combo), action.clone()))
        .collect();
 
    // --- интерфейс браузера ---
    let t = &cfg.theme;
    let vars = format!(
        "--bg:{};--fg:{};--fg-dim:{};--accent:{};--tab-bg:{};--tab-active-bg:{};--toolbar-bg:{};--input-bg:{};--border:{};--radius:{}px;--font:{};--font-size:{}px;--tab-h:{}px;--bar-h:{}px;--tab-max:{}px",
        t.bg, t.fg, t.fg_dim, t.accent, t.tab_bg, t.tab_active_bg, t.toolbar_bg, t.input_bg, t.border,
        t.radius, t.font, t.font_size, t.tab_height, t.toolbar_height, t.tab_max_width
    );
    let ui = include_str!("ui.html")
        .replace("/*THEME_VARS*/", &vars)
        .replace("/*CHROME_CSS*/", &cfg.read_file(&cfg.chrome_css))
        .replace("__HOTKEYS__", &serde_json::to_string(&hotkeys).unwrap());
 
    let _ = std::fs::create_dir_all(data_dir());
    let mut ctx = WebContext::new(Some(data_dir().join("webdata")));
 
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());
    let chrome_h = t.tab_height + t.toolbar_height;
    let p = proxy.clone();
 
    #[cfg(target_os = "linux")]
    let chrome_builder = {
        use wry::WebViewBuilderExtUnix;
        WebViewBuilder::new_gtk(&fixed)
    };
    #[cfg(not(target_os = "linux"))]
    let chrome_builder = WebViewBuilder::new_as_child(&window);
 
    let chrome = chrome_builder
        .with_web_context(&mut ctx)
        .with_bounds(Rect { x: 0, y: 0, width: size.width, height: chrome_h })
        .with_html(ui)
        .with_ipc_handler(move |m| {
            let _ = p.send_event(Ev::Chrome(m));
        })
        .build()?;
 
    let mut app = App {
        cfg,
        store: Store::load(),
        window,
        #[cfg(target_os = "linux")]
        fixed,
        ctx,
        chrome,
        tabs: vec![],
        active: 0,
        next_id: 1,
        proxy,
        hotkeys,
    };
 
    if start_urls.is_empty() {
        let home = app.cfg.homepage.clone();
        app.open_tab(&home);
    } else {
        for u in start_urls {
            let n = app.normalize(&u);
            app.open_tab(&n);
        }
    }
 
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => app.layout(),
            Event::UserEvent(ev) => {
                if app.handle(ev) {
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
 
