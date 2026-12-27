//! Time Tracker v4 配置：只记录「数据位置」，配置本身写在 %LOCALAPPDATA%\\TimeTracker\\time-tracker-settings.json
//!
//! 与 v3 完全隔离：文件名带 time-tracker 前缀，两者可共存于同一目录。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "time-tracker-settings.json";
pub const DATA_SUBDIR: &str = "程序使用记录";
pub const APP_DIR: &str = "TimeTracker";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 数据位置（其下固定放「程序使用记录」）
    pub location: Option<String>,
    pub daily_goal: u64,
    pub goal_enabled: bool,
    pub goal_remind: bool,
    /// 上次预算提醒的日期（同一天只提醒一次）
    pub goal_alert_date: String,
    pub theme: String,
    pub idle_threshold: u32,
    pub save_interval: u32,
    pub brand: Option<[u8; 3]>,
    /// 数据保留天数，0 = 永久
    pub retention_days: u32,
    /// 番茄钟时长（分钟）
    pub pomo_work: u32,
    pub pomo_break: u32,
    pub pomo_long: u32,
    pub pomo_notify_work: bool,
    pub pomo_notify_break: bool,
    /// 迁移后残留的旧数据目录（供「打开旧目录 / 清理旧数据」用）
    pub previous_data_dir: Option<String>,
    /// 已合并的 v3 数据库指纹（路径|字节|mtime）；相同则启动不重复导入
    #[serde(default)]
    pub v3_import_signature: Option<String>,
    /// 已合并的 v2 JSON 归档指纹；相同则不重复导入
    #[serde(default)]
    pub v2_archive_signature: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            location: None,
            daily_goal: 0,
            goal_enabled: true,
            goal_remind: true,
            goal_alert_date: String::new(),
            theme: "dark".to_owned(),
            brand: None,
            idle_threshold: 120,
            save_interval: 5,
            retention_days: 0,
            pomo_work: 25,
            pomo_break: 5,
            pomo_long: 15,
            pomo_notify_work: true,
            pomo_notify_break: true,
            previous_data_dir: None,
            v3_import_signature: None,
            v2_archive_signature: None,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = read_best(&config_candidates()).unwrap_or_default();
        if cfg.theme.is_empty() {
            cfg.theme = "dark".to_owned();
        }
        if cfg.idle_threshold == 0 {
            cfg.idle_threshold = 120;
        }
        if cfg.save_interval == 0 {
            cfg.save_interval = 5;
        }
        if cfg.pomo_work == 0 {
            cfg.pomo_work = 25;
        }
        if cfg.pomo_break == 0 {
            cfg.pomo_break = 5;
        }
        if cfg.pomo_long == 0 {
            cfg.pomo_long = 15;
        }
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        write_first(&config_candidates(), &text).map(|_| ())
    }
}

/// 配置文件候选（按优先级）：%LOCALAPPDATA%\TimeTracker → exe 同目录（便携）
/// → TEMP\TimeTracker。数据目录已有回退，但此前配置保存只写 AppData；
/// 未签名程序被安全软件/受限账户拒绝写 AppData 时，数据能落盘而主题、预算等
/// 所有设置保存都会失败。现在读取取候选中最新可解析的一份，保存逐个尝试直到成功。
fn config_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(base) = local_app_data() {
        out.push(base.join(APP_DIR).join(FILE_NAME));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join(FILE_NAME);
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    if let Some(tmp) = std::env::var_os("TEMP") {
        let p = PathBuf::from(tmp).join(APP_DIR).join(FILE_NAME);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    if out.is_empty() {
        out.push(PathBuf::from(FILE_NAME));
    }
    out
}

fn read_best(candidates: &[PathBuf]) -> Option<Config> {
    let mut best: Option<(std::time::SystemTime, Config)> = None;
    for path in candidates {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let cfg = match serde_json::from_str::<Config>(&text) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let mt = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
            best = Some((mt, cfg));
        }
    }
    best.map(|(_, c)| c)
}

fn write_first(candidates: &[PathBuf], text: &str) -> std::io::Result<PathBuf> {
    let mut last_err = None;
    for path in candidates {
        let attempt = (|| -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, text)
        })();
        match attempt {
            Ok(()) => return Ok(path.clone()),
            Err(e) => last_err = Some((path.clone(), e)),
        }
    }
    match last_err {
        Some((path, e)) => Err(std::io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
        None => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "没有可用的配置保存路径")),
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub db: PathBuf,
    pub log: PathBuf,
    pub pid: PathBuf,
}

impl Paths {
    /// 按优先级挑第一个真正可写的数据目录。
    ///
    /// 顺序：配置指定的位置 → %LOCALAPPDATA%\TimeTracker → exe 同目录（便携）→ %TEMP%。
    /// 之所以要多个候选：新编译的未签名 exe 常被安全软件拒绝写 AppData，
    /// 单一路径会让程序静默地存不下数据。
    pub fn resolve(cfg: &Config) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(loc) = cfg.location.as_ref() {
            roots.push(PathBuf::from(loc).join(DATA_SUBDIR));
        }
        if let Some(base) = local_app_data() {
            roots.push(base.join(APP_DIR).join(DATA_SUBDIR));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                roots.push(dir.join(DATA_SUBDIR));
            }
        }
        if let Some(tmp) = std::env::var_os("TEMP") {
            roots.push(PathBuf::from(tmp).join(APP_DIR).join(DATA_SUBDIR));
        }

        for root in roots {
            if std::fs::create_dir_all(&root).is_ok() && probe(&root) {
                return Self::at(root);
            }
        }
        // 全都不可写：仍然返回第一个，让上层按"存不下数据"处理而不是崩溃
        Self::at(
            cfg.location
                .as_ref()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(DATA_SUBDIR),
        )
    }

    pub fn at(root: PathBuf) -> Self {
        Self {
            db: root.join("time-tracker.db"),
            log: root.join("time-tracker.log"),
            pid: root.join("time-tracker.pid"),
            root,
        }
    }
}

fn probe(dir: &Path) -> bool {
    let p = dir.join(".tt_write_probe");
    match std::fs::write(&p, b"x") {
        Ok(_) => {
            let _ = std::fs::remove_file(p);
            true
        }
        Err(_) => false,
    }
}

fn fallback_root() -> PathBuf {
    config_path()
        .parent()
        .map(|p| p.join(DATA_SUBDIR))
        .unwrap_or_else(|| PathBuf::from(DATA_SUBDIR))
}

pub fn config_path() -> PathBuf {
    local_app_data()
        .map(|p| p.join(APP_DIR).join(FILE_NAME))
        .unwrap_or_else(|| PathBuf::from(FILE_NAME))
}

fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// 极简日志：超过 256KB 截半，绝不因为日志失败影响主流程。
pub fn log(path: &Path, text: &str) {
    use std::io::Write;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > 256 * 1024 {
            if let Ok(body) = std::fs::read(path) {
                let half = body.len() / 2;
                let _ = std::fs::write(path, &body[half..]);
            }
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] {}", stamp, text);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tt-config-{}-{}-{}", tag, std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_falls_back_when_preferred_dir_is_unwritable() {
        let root = temp_root("fallback");
        // 用一个普通文件占住首选候选的父目录，create_dir_all 必定失败（模拟 AppData 拒写）
        let blocked = root.join("blocked");
        std::fs::write(&blocked, b"not a directory").unwrap();
        let first = blocked.join(FILE_NAME);
        let second = root.join("portable").join(FILE_NAME);
        let mut cfg = Config::default();
        cfg.theme = "light".to_owned();
        cfg.daily_goal = 3 * 3600;
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let saved = write_first(&[first, second.clone()], &text).expect("fallback path must accept save");
        assert_eq!(saved, second);
        let loaded = read_best(&[root.join("blocked").join(FILE_NAME), second]).expect("load fallback config");
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.daily_goal, 3 * 3600);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn load_prefers_newest_valid_candidate_and_ignores_corrupt() {
        let root = temp_root("newest");
        let a = root.join("a").join(FILE_NAME);
        let b = root.join("b").join(FILE_NAME);
        std::fs::create_dir_all(a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        let mut old = Config::default(); old.theme = "dark".into(); old.daily_goal = 100;
        let mut new = Config::default(); new.theme = "light".into(); new.daily_goal = 200;
        std::fs::write(&a, serde_json::to_string_pretty(&old).unwrap()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&b, serde_json::to_string_pretty(&new).unwrap()).unwrap();
        let got = read_best(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(got.theme, "light"); assert_eq!(got.daily_goal, 200);
        // 破坏较新的文件：应回退到仍可解析的旧配置而不是默认值
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&b, b"{broken").unwrap();
        let got2 = read_best(&[a, b]).unwrap();
        assert_eq!(got2.theme, "dark"); assert_eq!(got2.daily_goal, 100);
        let _ = std::fs::remove_dir_all(root);
    }
}
