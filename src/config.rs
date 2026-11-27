use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Theme {
    pub bg: String,
    pub fg: String,
    pub fg_dim: String,
    pub accent: String,
    pub tab_bg: String,
    pub tab_active_bg: String,
    pub toolbar_bg: String,
    pub input_bg: String,
    pub border: String,
    pub radius: u32,
    pub font: String,
    pub font_size: u32,
    pub tab_height: u32,
    pub toolbar_height: u32,
    pub tab_max_width: u32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: "#11111b".into(),
            fg: "#cdd6f4".into(),
            fg_dim: "#7f849c".into(),
            accent: "#89b4fa".into(),
            tab_bg: "#181825".into(),
            tab_active_bg: "#313244".into(),
            toolbar_bg: "#1e1e2e".into(),
            input_bg: "#11111b".into(),
            border: "#313244".into(),
            radius: 8,
            font: "system-ui, 'Segoe UI', sans-serif".into(),
            font_size: 13,
            tab_height: 36,
            toolbar_height: 42,
            tab_max_width: 220,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub homepage: String,
    /// Поисковик по умолчанию (ключ из [search_engines])
    pub search_engine: String,
    pub search_engines: BTreeMap<String, String>,
    pub window_title: String,
    pub window_width: u32,
    pub window_height: u32,
    pub user_agent: Option<String>,
    pub default_zoom: f64,
    pub devtools: bool,
    pub incognito: bool,
    pub javascript_hotkeys_in_pages: bool,
    /// Файл с пользовательским CSS для всех сайтов
    pub user_css: Option<String>,
    /// Файл с пользовательским JS для всех сайтов
    pub user_js: Option<String>,
    /// Дополнительный CSS для интерфейса браузера
    pub chrome_css: Option<String>,
    /// Домены, которые блокируются (включая поддомены)
    pub blocked_domains: Vec<String>,
    pub download_dir: Option<String>,
    pub theme: Theme,
    pub keybindings: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut engines = BTreeMap::new();
        engines.insert("duckduckgo".into(), "https://duckduckgo.com/?q={}".into());
        engines.insert("google".into(), "https://www.google.com/search?q={}".into());
        engines.insert("brave".into(), "https://search.brave.com/search?q={}".into());
        engines.insert("bing".into(), "https://www.bing.com/search?q={}".into());
        engines.insert("yandex".into(), "https://yandex.ru/search/?text={}".into());

        let mut keys = BTreeMap::new();
        for (action, combo) in [
            ("new_tab", "Ctrl+T"),
            ("close_tab", "Ctrl+W"),
            ("next_tab", "Ctrl+Tab"),
            ("prev_tab", "Ctrl+Shift+Tab"),
            ("focus_url", "Ctrl+L"),
            ("reload", "Ctrl+R"),
            ("reload_alt", "F5"),
            ("back", "Alt+Left"),
            ("forward", "Alt+Right"),
            ("home", "Alt+Home"),
            ("bookmark", "Ctrl+D"),
            ("bookmarks", "Ctrl+B"),
            ("history", "Ctrl+H"),
            ("zoom_in", "Ctrl+="),
            ("zoom_in_alt", "Ctrl++"),
            ("zoom_out", "Ctrl+-"),
            ("zoom_reset", "Ctrl+0"),
            ("devtools", "F12"),
            ("print", "Ctrl+P"),
            ("quit", "Ctrl+Q"),
        ] {
            keys.insert(action.to_string(), combo.to_string());
        }

        Self {
            homepage: "https://duckduckgo.com".into(),
            search_engine: "duckduckgo".into(),
            search_engines: engines,
            window_title: "kbrowser".into(),
            window_width: 1280,
            window_height: 800,
            user_agent: None,
            default_zoom: 1.0,
            devtools: true,
            incognito: false,
            javascript_hotkeys_in_pages: true,
            user_css: None,
            user_js: None,
            chrome_css: None,
            blocked_domains: vec![],
            download_dir: None,
            theme: Theme::default(),
            keybindings: keys,
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("kbrowser")
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("kbrowser")
}

impl Config {
    pub fn load() -> Self {
        let dir = config_dir();
        let path = dir.join("config.toml");
        if let Ok(text) = std::fs::read_to_string(&path) {
            match toml::from_str::<Config>(&text) {
                Ok(mut c) => {
                    // Недостающие хоткеи добиваем значениями по умолчанию
                    for (k, v) in Config::default().keybindings {
                        c.keybindings.entry(k).or_insert(v);
                    }
                    return c;
                }
                Err(e) => eprintln!("[kbrowser] ошибка в {}: {e}\nИспользую настройки по умолчанию", path.display()),
            }
        } else {
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(text) = toml::to_string_pretty(&Config::default()) {
                let _ = std::fs::write(&path, text);
            }
        }
        Config::default()
    }

    pub fn read_file(&self, p: &Option<String>) -> String {
        p.as_ref()
            .map(|p| {
                let path = if p.starts_with("~/") {
                    dirs::home_dir().unwrap_or_default().join(&p[2..])
                } else if std::path::Path::new(p).is_absolute() {
                    PathBuf::from(p)
                } else {
                    config_dir().join(p)
                };
                std::fs::read_to_string(path).unwrap_or_default()
            })
            .unwrap_or_default()
    }
}
