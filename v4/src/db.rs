//! Time Tracker v4 存储：与 v3 完全相同的 schema，但文件是 time-tracker.db。
//!
//! 差异：应用名从一开始就用 COLLATE NOCASE 唯一，避免大小写分裂。

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, params};

pub const DAY_CAP: i64 = 86_400;
pub const HOUR_CAP: i64 = 3_600;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS app (
    id            INTEGER PRIMARY KEY,
    name          TEXT NOT NULL UNIQUE,
    exe           TEXT NOT NULL DEFAULT '',
    category      TEXT NOT NULL DEFAULT '',
    total_seconds INTEGER NOT NULL DEFAULT 0,
    alias         TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS day (
    app_id  INTEGER NOT NULL,
    date    TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (app_id, date)
);
CREATE TABLE IF NOT EXISTS hour (
    app_id  INTEGER NOT NULL,
    ts      TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (app_id, ts)
);
CREATE INDEX IF NOT EXISTS idx_day_date ON day(date);
CREATE INDEX IF NOT EXISTS idx_hour_ts ON hour(ts);
CREATE UNIQUE INDEX IF NOT EXISTS idx_app_name_nocase ON app(name COLLATE NOCASE);
";

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let conn = Connection::open(path)?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(2000));
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.execute_batch(SCHEMA)?;
    conn.pragma_update(None, "user_version", 3)?;
    Ok(conn)
}

pub fn app_id(conn: &Connection, name: &str, exe: &str) -> rusqlite::Result<i64> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM app WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        if !exe.is_empty() {
            // 旧库/旧采集只存了裸文件名（msedge.exe）：随后台采集拿到完整路径后就地补齐，
            // 这样已有数据库无需重建也能恢复真实应用图标；空值或失效路径都允许刷新。
            let old: Option<String> = conn
                .query_row("SELECT exe FROM app WHERE id = ?1", params![id], |r| r.get(0))
                .ok();
            let needs_upgrade = match old.as_deref() {
                None => true,
                Some(s) if s.is_empty() => true,
                Some(s) if s != exe => !std::path::Path::new(s).is_file(),
                _ => false,
            };
            if needs_upgrade {
                let _ = conn.execute(
                    "UPDATE app SET exe = ?1 WHERE id = ?2",
                    params![exe, id],
                );
            }
        }
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO app(name, exe) VALUES(?1, ?2)",
        params![name, exe],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 把一批 (应用名, 秒数) 写进 day/hour/app 三张表，各自钳制上限。
pub fn add_batch(
    conn: &mut Connection,
    batch: &BTreeMap<String, (String, u64)>,
    now: chrono::DateTime<chrono::Local>,
) -> rusqlite::Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let date = now.format("%Y-%m-%d").to_string();
    let ts = now.format("%Y-%m-%d %H").to_string();
    let tx = conn.transaction()?;
    for (name, (exe, secs)) in batch {
        let secs = *secs as i64;
        if secs <= 0 {
            continue;
        }
        let id = app_id(&tx, name, exe)?;
        tx.execute(
            "INSERT INTO day(app_id, date, seconds) VALUES(?1, ?2, ?3)
             ON CONFLICT(app_id, date) DO UPDATE SET seconds = MIN(?4, seconds + ?3)",
            params![id, date, secs, DAY_CAP],
        )?;
        tx.execute(
            "INSERT INTO hour(app_id, ts, seconds) VALUES(?1, ?2, ?3)
             ON CONFLICT(app_id, ts) DO UPDATE SET seconds = MIN(?4, seconds + ?3)",
            params![id, ts, secs, HOUR_CAP],
        )?;
        tx.execute(
            "UPDATE app SET total_seconds = total_seconds + ?1 WHERE id = ?2",
            params![secs, id],
        )?;
    }
    tx.commit()
}

#[derive(Debug, Clone)]
pub struct Row {
    pub name: String,
    pub display: String,
    pub seconds: u64,
    pub category: String,
}

pub fn today(conn: &Connection, date: &str) -> rusqlite::Result<Vec<Row>> {
    let mut stmt = conn.prepare(
        "SELECT a.name, a.alias, d.seconds, a.category
         FROM day d JOIN app a ON a.id = d.app_id
         WHERE d.date = ?1 AND d.seconds > 0
         ORDER BY d.seconds DESC",
    )?;
    let rows = stmt
        .query_map(params![date], |r| {
            let name: String = r.get(0)?;
            let alias: String = r.get(1)?;
            let seconds: i64 = r.get(2)?;
            let category: String = r.get(3)?;
            let display = if alias.trim().is_empty() {
                display_name(&name)
            } else {
                alias
            };
            Ok(Row {
                name,
                display,
                seconds: seconds.max(0) as u64,
                category,
            })
        })?
        .filter_map(Result::ok)
        .collect();
    Ok(rows)
}

/// chrome.exe -> Chrome
pub fn display_name(exe_name: &str) -> String {
    let stem = exe_name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(exe_name);
    if stem.is_empty() {
        return exe_name.to_owned();
    }
    let mut chars = stem.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase()).unwrap_or(' ');
    format!("{}{}", first, chars.as_str())
}
// ---------------------------------------------------------------- 各页面需要的聚合查询

/// 全部时间累计（按应用）
pub fn cumulative(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<Row>> {
    let mut stmt = conn.prepare(
        "SELECT name, alias, total_seconds, category FROM app
         WHERE total_seconds > 0 ORDER BY total_seconds DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            let name: String = r.get(0)?;
            let alias: String = r.get(1)?;
            let seconds: i64 = r.get(2)?;
            let category: String = r.get(3)?;
            Ok(Row {
                display: if alias.trim().is_empty() {
                    display_name(&name)
                } else {
                    alias
                },
                name,
                seconds: seconds.max(0) as u64,
                category,
            })
        })?
        .filter_map(Result::ok)
        .collect();
    Ok(rows)
}

pub fn grand_total(conn: &Connection) -> u64 {
    conn.query_row("SELECT COALESCE(SUM(total_seconds),0) FROM app", [], |r| {
        r.get::<_, i64>(0)
    })
    .map(|v| v.max(0) as u64)
    .unwrap_or(0)
}

/// 今日每小时总时长（0..23）
pub fn hourly_today(conn: &Connection, date: &str) -> [u64; 24] {
    let mut out = [0u64; 24];
    let prefix = format!("{date} ");
    let mut stmt = match conn.prepare(
        "SELECT ts, SUM(seconds) FROM hour WHERE ts LIKE ?1 GROUP BY ts",
    ) {
        Ok(s) => s,
        Err(_) => return out,
    };
    let rows = stmt.query_map(params![format!("{prefix}%")], |r| {
        let ts: String = r.get(0)?;
        let secs: i64 = r.get(1)?;
        Ok((ts, secs))
    });
    if let Ok(iter) = rows {
        for (ts, secs) in iter.filter_map(Result::ok) {
            if let Some(hh) = ts.rsplit(' ').next().and_then(|h| h.parse::<usize>().ok()) {
                if hh < 24 {
                    out[hh] = secs.max(0) as u64;
                }
            }
        }
    }
    out
}

/// 最近 N 天，每天 24 小时的合计（时段热力图）
pub fn heat(conn: &Connection, dates: &[String]) -> Vec<([u64; 24], u64)> {
    let mut out = Vec::with_capacity(dates.len());
    for date in dates {
        let mut slots = [0u64; 24];
        let mut total = 0u64;
        if let Ok(mut stmt) =
            conn.prepare("SELECT ts, SUM(seconds) FROM hour WHERE ts LIKE ?1 GROUP BY ts")
        {
            if let Ok(rows) = stmt.query_map(params![format!("{date}%")], |r| {
                let ts: String = r.get(0)?;
                let secs: i64 = r.get(1)?;
                Ok((ts, secs))
            }) {
                for (ts, secs) in rows.filter_map(Result::ok) {
                    let secs = secs.max(0) as u64;
                    total += secs;
                    if let Some(hh) = ts.rsplit(' ').next().and_then(|h| h.parse::<usize>().ok()) {
                        if hh < 24 {
                            slots[hh] = secs;
                        }
                    }
                }
            }
        }
        out.push((slots, total));
    }
    out
}

/// 某个应用的日序列（趋势）
pub fn trend(conn: &Connection, name: &str, limit: usize) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let sql = "SELECT d.date, d.seconds FROM day d
               JOIN app a ON a.id = d.app_id
               WHERE a.name = ?1 COLLATE NOCASE
               ORDER BY d.date DESC LIMIT ?2";
    if let Ok(mut stmt) = conn.prepare(sql) {
        if let Ok(rows) = stmt.query_map(params![name, limit as i64], |r| {
            let date: String = r.get(0)?;
            let secs: i64 = r.get(1)?;
            Ok((date, secs.max(0) as u64))
        }) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out.reverse();
    out
}

/// 分类合计
pub fn categories(conn: &Connection) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT CASE WHEN category='' THEN '未分类' ELSE category END AS cat,
                SUM(total_seconds)
         FROM app GROUP BY cat HAVING SUM(total_seconds) > 0
         ORDER BY SUM(total_seconds) DESC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            let cat: String = r.get(0)?;
            let secs: i64 = r.get(1)?;
            Ok((cat, secs.max(0) as u64))
        }) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out
}

/// 删掉 N 天之前的 day/hour 记录，返回清理掉的天数（days<=0 不清理）。
pub fn purge_older_than(conn: &Connection, days: u32) -> rusqlite::Result<usize> {
    if days == 0 {
        return Ok(0);
    }
    let cutoff = (chrono::Local::now() - chrono::Duration::days(days as i64))
        .format("%Y-%m-%d")
        .to_string();
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT date) FROM day WHERE date < ?1",
            params![cutoff],
            |r| r.get(0),
        )
        .unwrap_or(0);
    conn.execute("DELETE FROM day WHERE date < ?1", params![cutoff])?;
    conn.execute(
        "DELETE FROM hour WHERE substr(ts, 1, 10) < ?1",
        params![cutoff],
    )?;
    Ok(old.max(0) as usize)
}

/// 历史：日期 -> (当天总秒, 应用数)，按日期倒序
pub fn history(conn: &Connection, limit: usize) -> Vec<(String, u64, u32)> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT date, SUM(seconds) AS s, COUNT(*) AS n
         FROM day WHERE seconds > 0 GROUP BY date ORDER BY date DESC LIMIT ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
            let date: String = r.get(0)?;
            let secs: i64 = r.get(1)?;
            let n: i64 = r.get(2)?;
            Ok((date, secs.max(0) as u64, n.max(0) as u32))
        }) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out
}

// ---------------------------------------------------------------- v3 parity additions
/// 全部应用（按累计时长降序）；分类页/趋势选择用。
pub fn all_apps(conn: &Connection) -> Vec<Row> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT name, alias, total_seconds, category FROM app
         WHERE total_seconds > 0 ORDER BY total_seconds DESC, name ASC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            let name: String = r.get(0)?;
            let alias: String = r.get(1)?;
            let secs: i64 = r.get(2)?;
            let category: String = r.get(3)?;
            Ok(Row {
                display: if alias.trim().is_empty() { display_name(&name) } else { alias },
                name,
                seconds: secs.max(0) as u64,
                category,
            })
        }) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out
}

/// 某个日期有使用记录的应用（按当天秒数降序）。
pub fn day_apps(conn: &Connection, date: &str) -> Vec<Row> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT a.name, a.alias, d.seconds, a.category
         FROM day d JOIN app a ON a.id = d.app_id
         WHERE d.date = ?1 AND d.seconds > 0
         ORDER BY d.seconds DESC, a.name ASC",
    ) {
        if let Ok(rows) = stmt.query_map(params![date], |r| {
            let name: String = r.get(0)?;
            let alias: String = r.get(1)?;
            let secs: i64 = r.get(2)?;
            let category: String = r.get(3)?;
            Ok(Row {
                display: if alias.trim().is_empty() { display_name(&name) } else { alias },
                name,
                seconds: secs.max(0) as u64,
                category,
            })
        }) {
            out = rows.filter_map(Result::ok).collect();
        }
    }
    out
}

/// app.name -> exe 完整路径（图标提取用）。
pub fn exes(conn: &Connection) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT name, exe FROM app WHERE exe <> ''") {
        if let Ok(rows) = stmt.query_map([], |r| {
            let name: String = r.get(0)?;
            let exe: String = r.get(1)?;
            Ok((name, exe))
        }) {
            for (n, e) in rows.filter_map(Result::ok) {
                out.insert(n, e);
            }
        }
    }
    out
}

/// 设置分类（未分类写空串）。
pub fn set_category(conn: &Connection, name: &str, category: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE app SET category = ?1 WHERE name = ?2 COLLATE NOCASE",
        params![category, name],
    )?;
    Ok(())
}

/// 供顶栏“当前应用”等实时显示使用：查数据库别名（用户改名优先），空别名/未入库时回退默认显示名。
/// 与 Row.display / 排行、累计、图表等页面保持同一命名规则。
pub fn display_with_alias(conn: &Connection, exe_name: &str) -> String {
    let alias = conn
        .query_row(
            "SELECT alias FROM app WHERE name = ?1 COLLATE NOCASE LIMIT 1",
            params![exe_name],
            |r| r.get::<_, String>(0),
        )
        .ok();
    match alias {
        Some(a) if !a.trim().is_empty() => a,
        _ => display_name(exe_name),
    }
}

/// 设置显示别名（空串 = 恢复原名）。
pub fn set_alias(conn: &Connection, name: &str, alias: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE app SET alias = ?1 WHERE name = ?2 COLLATE NOCASE",
        params![alias, name],
    )?;
    Ok(())
}

/// 某应用最近 days 天的连续日序列（旧→新，无记录补 0），日期为 YYYY-MM-DD。
pub fn app_daily(conn: &Connection, name: &str, days: usize, today: &str) -> Vec<(String, u64)> {
    let end = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let mut dates: Vec<String> = Vec::with_capacity(days);
    for i in (0..days).rev() {
        dates.push((end - chrono::Duration::days(i as i64)).format("%Y-%m-%d").to_string());
    }
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    let since = dates.first().cloned().unwrap_or_default();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.date, d.seconds FROM day d JOIN app a ON a.id = d.app_id
         WHERE a.name = ?1 COLLATE NOCASE AND d.date >= ?2 ORDER BY d.date",
    ) {
        if let Ok(rows) = stmt.query_map(params![name, since], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (d, s) in rows.filter_map(Result::ok) {
                map.insert(d, s.max(0) as u64);
            }
        }
    }
    dates.into_iter().map(|d| { let s = map.get(&d).copied().unwrap_or(0); (d, s) }).collect()
}

/// 有分类且分类非空的应用数（PDF 汇总用）。
pub fn categorized_count(conn: &Connection) -> usize {
    conn.query_row("SELECT COUNT(*) FROM app WHERE category <> ''", [], |r| r.get::<_, i64>(0))
        .map(|v| v.max(0) as usize)
        .unwrap_or(0)
}

/// 一次 GROUP BY 查询最近 days 天所有应用的日序列（旧→新，缺日补 0）。
///
/// 结果覆盖 names 中的每个应用：窗口内无任何 day 记录的应用返回全 0 序列；
/// 与逐个调用 app_daily 等价，但只做一次聚合查询（趋势候选全量场景用）。
pub fn app_daily_all(
    conn: &Connection,
    names: &[String],
    days: usize,
    today: &str,
) -> BTreeMap<String, Vec<(String, u64)>> {
    if names.is_empty() {
        return BTreeMap::new();
    }
    let end = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let mut dates: Vec<String> = Vec::with_capacity(days);
    for i in (0..days).rev() {
        dates.push((end - chrono::Duration::days(i as i64)).format("%Y-%m-%d").to_string());
    }
    let since = dates.first().cloned().unwrap_or_default();
    // app 名按 SQLite NOCASE 的语义做 ASCII 小写索引；返回的键仍用调用方传入的原名。
    let mut raw: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT a.name, d.date, SUM(d.seconds)
         FROM day d JOIN app a ON a.id = d.app_id
         WHERE d.date >= ?1
         GROUP BY a.name, d.date",
    ) {
        if let Ok(rows) = stmt.query_map(params![since], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        }) {
            for (name, date, secs) in rows.filter_map(Result::ok) {
                raw.entry(name.to_ascii_lowercase())
                    .or_default()
                    .insert(date, secs.max(0) as u64);
            }
        }
    }
    names
        .iter()
        .map(|name| {
            let day_map = raw.get(&name.to_ascii_lowercase());
            let series = dates
                .iter()
                .map(|d| {
                    let secs = day_map.and_then(|m| m.get(d)).copied().unwrap_or(0);
                    (d.clone(), secs)
                })
                .collect();
            (name.clone(), series)
        })
        .collect()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn
    }

    #[test]
    fn app_id_upgrades_bare_exe_name_to_full_path_for_icons() {
        let conn = mem();
        let id = app_id(&conn, "msedge.exe", "msedge.exe").unwrap();
        let full = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        // 首次旧格式入库：exe 只是裸文件名
        assert_eq!(app_id(&conn, "msedge.exe", "msedge.exe").unwrap(), id);
        // 新采集拿到完整路径后必须就地升级，而不是因 exe 非空被永久忽略
        assert_eq!(app_id(&conn, "msedge.exe", full).unwrap(), id);
        let stored: String = conn.query_row("SELECT exe FROM app WHERE id=?1", params![id], |r| r.get(0)).unwrap();
        assert_eq!(stored, full);
        // 同一路径再次入库保持稳定（不重复插行）
        assert_eq!(app_id(&conn, "msedge.exe", full).unwrap(), id);
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM app WHERE name='msedge.exe'", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn app_id_fills_empty_exe_path() {
        let conn = mem();
        let id = app_id(&conn, "bambu-studio.exe", "").unwrap();
        let full = r"D:\Program Files\Bambu Studio\bambu-studio.exe";
        assert_eq!(app_id(&conn, "bambu-studio.exe", full).unwrap(), id);
        let stored: String = conn.query_row("SELECT exe FROM app WHERE id=?1", params![id], |r| r.get(0)).unwrap();
        assert_eq!(stored, full);
    }

    #[test]
    fn current_app_display_prefers_alias_and_falls_back_to_default() {
        let conn = mem();
        app_id(&conn, "msedge.exe", "").unwrap();
        set_alias(&conn, "msedge.exe", "edge").unwrap();
        assert_eq!(display_with_alias(&conn, "msedge.exe"), "edge");
        assert_eq!(display_with_alias(&conn, "MSEDGE.EXE"), "edge");
        assert_eq!(display_with_alias(&conn, "notepad.exe"), "Notepad");
        set_alias(&conn, "msedge.exe", "   ").unwrap();
        assert_eq!(display_with_alias(&conn, "msedge.exe"), "Msedge");
        set_alias(&conn, "msedge.exe", "").unwrap();
        assert_eq!(display_with_alias(&conn, "msedge.exe"), "Msedge");
    }
}
