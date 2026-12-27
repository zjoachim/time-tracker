//! Data migration / legacy v2 import.
//!
//! Port of v3's `migrate.py` (data-dir stats / cleanup / migration) and
//! `import_v2.py` (one-shot v2 JSON -> SQLite import). Public API mirrors the
//! v4 stub.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::params;
use serde_json::Value;

use crate::db;

#[derive(Debug, Clone, Default)]
pub struct MigrateReport {
    pub ok: bool,
    pub files: usize,
    pub bytes: u64,
    pub error: String,
}

#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub ok: bool,
    pub days: usize,
    pub apps: usize,
    pub sessions: usize,
    pub hours: usize,
    pub error: String,
}

const OWN_FILES: &[&str] = &[
    "数据.json",
    "累计数据.json",
    "分类标签.json",
    "使用目标.json",
    "设置.json",
    "v3.db",
    "v3.db-wal",
    "v3.db-shm",
    "time-tracker.db",
    "time-tracker.db-wal",
    "time-tracker.db-shm",
];

fn is_day_dir_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[8..10].iter().all(|c| c.is_ascii_digit())
}

fn is_own_file_name(name: &str) -> bool {
    OWN_FILES.contains(&name)
        || name.starts_with("周报_")
        || name.starts_with("累计导出_")
        || name.ends_with(".json.bak")
        || (name.starts_with("报告_") && name.to_ascii_lowercase().ends_with(".pdf"))
}

/// Time Tracker's own top-level entries in `root` (sorted by name).
fn own_entries(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Ok(md) = fs::metadata(&p) else {
            continue;
        };
        if md.is_dir() {
            if is_day_dir_name(name) {
                out.push(p);
            }
        } else if md.is_file() && is_own_file_name(name) {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Recursively collect all regular files under `dir` (Python's `rglob("*")`).
fn collect_files(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_dir() {
            collect_files(&p, out);
        } else if ft.is_file() {
            if let Ok(m) = e.metadata() {
                out.push((p, m.len()));
            }
        } else if let Ok(m) = fs::metadata(&p) {
            if m.is_dir() {
                collect_files(&p, out);
            } else if m.is_file() {
                out.push((p, m.len()));
            }
        }
    }
}

fn dir_size(dir: &Path) -> u64 {
    let mut files = Vec::new();
    collect_files(dir, &mut files);
    files.iter().map(|(_, s)| *s).sum()
}

/// relative path -> file size, counting only Time Tracker's own entries.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, u64> {
    let mut out = BTreeMap::new();
    if !root.is_dir() {
        return out;
    }
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Ok(md) = fs::metadata(&p) else {
            continue;
        };
        if md.is_dir() {
            if is_day_dir_name(name) {
                let mut files = Vec::new();
                collect_files(&p, &mut files);
                for (fp, sz) in files {
                    if let Ok(rel) = fp.strip_prefix(root) {
                        out.insert(rel.to_path_buf(), sz);
                    }
                }
            }
        } else if md.is_file() && is_own_file_name(name) {
            if let Ok(rel) = p.strip_prefix(root) {
                out.insert(rel.to_path_buf(), md.len());
            }
        }
    }
    out
}

/// Count own files (recursively inside date dirs) and their total bytes.
pub fn stats(root: &Path) -> (usize, u64) {
    let snap = snapshot(root);
    (snap.len(), snap.values().sum())
}

fn absolute_lexical(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|c| c.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if let Some(last) = out.components().next_back() {
                    if matches!(last, Component::Normal(_)) {
                        out.pop();
                    }
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `Path::resolve()` equivalent that also works for a not-yet-existing dst.
fn resolve_path(p: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(p) {
        return c;
    }
    let abs = absolute_lexical(p);
    let mut cur = abs.as_path();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = fs::canonicalize(cur) {
            let mut out = c;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => return abs,
        }
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        let target = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&p, &target)?;
        } else {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Copy Time Tracker's own data from `src` to an empty `dst` and verify size
/// parity; the source is retained.
pub fn migrate(src: &Path, dst: &Path) -> MigrateReport {
    let fail = |msg: String| MigrateReport {
        ok: false,
        error: msg,
        ..Default::default()
    };

    if !src.is_dir() {
        return fail(format!("源目录不存在：{}", src.display()));
    }
    let rsrc = resolve_path(src);
    let rdst = resolve_path(dst);
    if rsrc == rdst {
        return fail("目标与当前是同一个目录".into());
    }
    if rdst.starts_with(&rsrc) || rsrc.starts_with(&rdst) {
        return fail("目标目录不能与当前目录互相嵌套".into());
    }
    let moves = own_entries(src);
    if moves.is_empty() {
        return fail("源目录里没有 Time Tracker 数据".into());
    }
    if let Err(e) = fs::create_dir_all(dst) {
        return fail(format!("无法创建目标目录：{e}"));
    }
    match fs::read_dir(dst) {
        Ok(mut rd) => {
            if rd.next().is_some() {
                return fail("目标目录不是空目录，请换一个空文件夹".into());
            }
        }
        Err(e) => return fail(format!("无法读取目标目录：{e}")),
    }

    for item in &moves {
        let Some(name) = item.file_name() else {
            continue;
        };
        let target = dst.join(name);
        let res = if item.is_dir() {
            copy_dir_all(item, &target)
        } else {
            fs::copy(item, &target).map(|_| ())
        };
        if let Err(e) = res {
            return fail(format!("复制失败：{e}"));
        }
    }

    let before = snapshot(src);
    let after = snapshot(dst);
    for (k, v) in &before {
        if after.get(k) != Some(v) {
            return fail(format!("校验失败，文件不一致（首个：{}）", k.display()));
        }
    }

    let files = after.len();
    let bytes = after.values().sum();
    MigrateReport {
        ok: true,
        files,
        bytes,
        error: String::new(),
    }
}

/// Delete only Time Tracker's own entries under `root`; returns
/// (removed entries, freed bytes, whether the root directory was removed).
pub fn purge(root: &Path) -> (usize, u64, bool) {
    if !root.is_dir() {
        return (0, 0, false);
    }
    let mut removed = 0usize;
    let mut freed = 0u64;
    for item in own_entries(root) {
        let Ok(md) = fs::metadata(&item) else {
            continue;
        };
        let size = if md.is_dir() {
            dir_size(&item)
        } else {
            md.len()
        };
        let res = if md.is_dir() {
            fs::remove_dir_all(&item)
        } else {
            fs::remove_file(&item)
        };
        if res.is_ok() {
            removed += 1;
            freed += size;
        }
    }

    let mut dir_removed = false;
    if root.is_dir() {
        if let Ok(mut rd) = fs::read_dir(root) {
            if rd.next().is_none() && fs::remove_dir(root).is_ok() {
                dir_removed = true;
            }
        }
    }
    (removed, freed, dir_removed)
}

// ---------------------------------------------------------------- v2 import

fn sql_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// Round to nearest integer (half away from zero), clamped to the i64 range.
fn round_secs(v: f64) -> i64 {
    if v.is_nan() {
        return 0;
    }
    if v == f64::INFINITY || v >= i64::MAX as f64 {
        return i64::MAX;
    }
    if v == f64::NEG_INFINITY || v <= i64::MIN as f64 {
        return i64::MIN;
    }
    v.round() as i64
}

fn parse_datetime(s: &str) -> Option<NaiveDateTime> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.naive_utc());
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%d %H:%M:%S%.f%z"] {
        if let Ok(dt) = DateTime::parse_from_str(s, fmt) {
            return Some(dt.naive_utc());
        }
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt);
        }
    }
    None
}

/// Split one session across hour boundaries -> {"YYYY-MM-DD HH:00": seconds}.
fn split_session(start: &str, end: &str, seconds: f64) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    if start.is_empty() || end.is_empty() {
        return out;
    }
    let (Some(t0), Some(mut t1)) = (parse_datetime(start), parse_datetime(end)) else {
        return out;
    };
    if t1 <= t0 {
        return out;
    }
    let dur_secs = (t1 - t0).num_microseconds().unwrap_or(0) as f64 / 1_000_000.0;
    if seconds > 0.0 && (dur_secs - seconds).abs() > 2.0 {
        let micros = (seconds * 1_000_000.0).round();
        if micros >= i64::MAX as f64 {
            t1 = t0 + ChronoDuration::microseconds(i64::MAX);
        } else {
            t1 = t0 + ChronoDuration::microseconds(micros as i64);
        }
    }
    let mut cur = t0;
    while cur < t1 {
        let boundary = cur
            .date()
            .and_hms_opt(cur.hour(), 0, 0)
            .expect("valid hour")
            + ChronoDuration::hours(1);
        let seg_end = if t1 < boundary { t1 } else { boundary };
        let key = cur.format("%Y-%m-%d %H:00").to_string();
        let seg = (seg_end - cur).num_microseconds().unwrap_or(0) as f64 / 1_000_000.0;
        *out.entry(key).or_insert(0.0) += seg;
        cur = seg_end;
    }
    out
}

/// Import v2 JSON data into the v4 SQLite database (idempotent, transactional).
pub fn import_v2(src: &Path, conn: &rusqlite::Connection) -> ImportReport {
    if !src.is_dir() {
        return ImportReport {
            ok: false,
            error: format!("目录不存在：{}", src.display()),
            ..Default::default()
        };
    }
    match import_inner(src, conn) {
        Ok(rep) => rep,
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            ImportReport {
                ok: false,
                error,
                ..Default::default()
            }
        }
    }
}

fn import_inner(src: &Path, conn: &rusqlite::Connection) -> Result<ImportReport, String> {
    let categories: BTreeMap<String, String> = read_json(&src.join("分类标签.json"))
        .and_then(|v| v.get("categories").and_then(|c| c.as_object()).cloned())
        .map(|m| {
            m.into_iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let cumulative: BTreeMap<String, f64> = read_json(&src.join("累计数据.json"))
        .and_then(|v| v.get("cumulative").and_then(|c| c.as_object()).cloned())
        .map(|m| m.into_iter().map(|(k, v)| (k, num(&v))).collect())
        .unwrap_or_default();

    conn.execute_batch("BEGIN IMMEDIATE").map_err(sql_err)?;

    let mut day_dirs: Vec<(String, PathBuf)> = Vec::new();
    let rd = fs::read_dir(src).map_err(sql_err)?;
    for e in rd.flatten() {
        let path = e.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if NaiveDate::parse_from_str(name, "%Y-%m-%d").is_ok() {
            day_dirs.push((name.to_string(), path));
        }
    }
    day_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    let mut days = 0usize;
    let mut sessions_count = 0usize;
    let mut hours = 0usize;
    let mut seen: HashSet<String> = HashSet::new();

    for (day, dir) in &day_dirs {
        let data = read_json(&dir.join("数据.json")).unwrap_or(Value::Null);
        let usage: Vec<(String, f64)> = data
            .get("usage")
            .and_then(|v| v.as_object())
            .map(|m| m.iter().map(|(k, v)| (k.clone(), num(v))).collect())
            .unwrap_or_default();
        let sess: Vec<&Value> = data
            .get("sessions")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        if usage.is_empty() && sess.is_empty() {
            continue;
        }

        conn.execute("DELETE FROM day WHERE date = ?1", params![day])
            .map_err(sql_err)?;
        conn.execute(
            "DELETE FROM hour WHERE ts LIKE ?1",
            params![format!("{day}%")],
        )
        .map_err(sql_err)?;

        for (name, sec) in &usage {
            let id = db::app_id(conn, name, "").map_err(sql_err)?;
            seen.insert(name.clone());
            let v = round_secs(*sec).min(db::DAY_CAP);
            conn.execute(
                "INSERT INTO day(app_id, date, seconds) VALUES(?1, ?2, ?3)
                 ON CONFLICT(app_id, date) DO UPDATE SET seconds = excluded.seconds",
                params![id, day, v],
            )
            .map_err(sql_err)?;
        }
        days += 1;

        let mut per_app: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
        for s in &sess {
            sessions_count += 1;
            let Some(obj) = s.as_object() else {
                continue;
            };
            let Some(name) = obj
                .get("app")
                .and_then(|v| v.as_str())
                .filter(|n| !n.is_empty())
            else {
                continue;
            };
            seen.insert(name.to_string());
            let start = obj.get("start").and_then(|v| v.as_str()).unwrap_or("");
            let end = obj.get("end").and_then(|v| v.as_str()).unwrap_or("");
            let dur = obj.get("duration_seconds").map(num).unwrap_or(0.0);
            let parts = split_session(start, end, dur);
            if parts.is_empty() {
                continue;
            }
            let slot = per_app.entry(name.to_string()).or_default();
            for (k, sec) in parts {
                *slot.entry(k).or_insert(0.0) += sec;
            }
        }
        for (name, kv) in &per_app {
            let id = db::app_id(conn, name, "").map_err(sql_err)?;
            for (ts, sec) in kv {
                let v = round_secs(*sec).min(db::HOUR_CAP);
                conn.execute(
                    "INSERT INTO hour(app_id, ts, seconds) VALUES(?1, ?2, ?3)
                     ON CONFLICT(app_id, ts) DO UPDATE SET seconds = excluded.seconds",
                    params![id, ts, v],
                )
                .map_err(sql_err)?;
                hours += 1;
            }
        }
    }

    for (name, cat) in &categories {
        if cat.is_empty() {
            continue;
        }
        conn.execute(
            "UPDATE app SET category = ?1
             WHERE name = ?2 COLLATE NOCASE AND (category IS NULL OR category = '')",
            params![cat, name],
        )
        .map_err(sql_err)?;
    }
    for (name, total) in &cumulative {
        let id = db::app_id(conn, name, "").map_err(sql_err)?;
        seen.insert(name.clone());
        let v = round_secs(*total);
        conn.execute(
            "UPDATE app SET total_seconds = MAX(total_seconds, ?1) WHERE id = ?2",
            params![v, id],
        )
        .map_err(sql_err)?;
    }

    conn.execute_batch("COMMIT").map_err(sql_err)?;

    Ok(ImportReport {
        ok: true,
        days,
        apps: seen.len(),
        sessions: sessions_count,
        hours,
        error: String::new(),
    })
}


// ---------------------------------------------------------------- v3 SQLite import

/// v3 SQLite 合并报告。导入是幂等的：同一来源重复导入不会再增加总时长。
#[derive(Debug, Clone, Default)]
pub struct V3ImportReport {
    pub ok: bool,
    pub apps: usize,
    pub days: usize,
    pub day_rows: usize,
    pub hour_rows: usize,
    pub error: String,
}

/// 把 v3 的 SQLite（app/day/hour）合并进 v4 数据库。
/// - 同名应用按 COLLATE NOCASE 合并；只补空分类/别名/失效 exe，不覆盖 v4 已有设置；
/// - day/hour 同一主键取 MAX（v4 并行期间多计的部分不丢，v3 已统计的整天也不被覆盖）；
/// - app.total_seconds = v3 的累计历史 + v4 在 v3 之外多出的日明细（不把重叠时段重复相加）。
pub fn import_v3(src_db: &Path, dst: &rusqlite::Connection) -> V3ImportReport {
    if !src_db.is_file() {
        return V3ImportReport { error: format!("v3 数据库不存在：{}", src_db.display()), ..Default::default() };
    }
    let src = match rusqlite::Connection::open_with_flags(
        src_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(c) => c,
        Err(e) => return V3ImportReport { error: format!("打开 v3 数据库失败：{e}"), ..Default::default() },
    };
    let _ = src.busy_timeout(std::time::Duration::from_millis(2000));
    match import_v3_inner(&src, dst) {
        Ok(rep) => rep,
        Err(error) => V3ImportReport { error, ..Default::default() },
    }
}

fn import_v3_inner(src: &rusqlite::Connection, dst: &rusqlite::Connection) -> Result<V3ImportReport, String> {
    let has_alias = {
        let mut found = false;
        if let Ok(mut st) = src.prepare("PRAGMA table_info(app)") {
            if let Ok(mut rows) = st.query([]) {
                while let Ok(Some(r)) = rows.next() {
                    if r.get::<_, String>(1).map(|s| s == "alias").unwrap_or(false) {
                        found = true;
                    }
                }
            }
        }
        found
    };
    let alias_sel = if has_alias { "COALESCE(alias,'')" } else { "''" };
    let app_sql = format!(
        "SELECT id, COALESCE(name,''), COALESCE(exe,''), COALESCE(category,''), COALESCE(total_seconds,0), {alias_sel} FROM app"
    );
    let mut src_apps: Vec<(i64, String, String, String, i64, String)> = Vec::new();
    {
        let mut st = src.prepare(&app_sql).map_err(sql_err)?;
        let mut rows = st.query([]).map_err(sql_err)?;
        while let Some(r) = rows.next().map_err(sql_err)? {
            src_apps.push((
                r.get(0).map_err(sql_err)?,
                r.get(1).map_err(sql_err)?,
                r.get(2).map_err(sql_err)?,
                r.get(3).map_err(sql_err)?,
                r.get(4).map_err(sql_err)?,
                r.get(5).map_err(sql_err)?,
            ));
        }
    }
    let mut src_days: Vec<(i64, String, i64)> = Vec::new();
    {
        let mut st = src
            .prepare("SELECT COALESCE(app_id,0), COALESCE(date,''), COALESCE(seconds,0) FROM day")
            .map_err(sql_err)?;
        let mut rows = st.query([]).map_err(sql_err)?;
        while let Some(r) = rows.next().map_err(sql_err)? {
            src_days.push((r.get(0).map_err(sql_err)?, r.get(1).map_err(sql_err)?, r.get(2).map_err(sql_err)?));
        }
    }
    let mut src_hours: Vec<(i64, String, i64)> = Vec::new();
    {
        let mut st = src
            .prepare("SELECT COALESCE(app_id,0), COALESCE(ts,''), COALESCE(seconds,0) FROM hour")
            .map_err(sql_err)?;
        let mut rows = st.query([]).map_err(sql_err)?;
        while let Some(r) = rows.next().map_err(sql_err)? {
            src_hours.push((r.get(0).map_err(sql_err)?, r.get(1).map_err(sql_err)?, r.get(2).map_err(sql_err)?));
        }
    }

    dst.execute_batch("BEGIN IMMEDIATE").map_err(sql_err)?;
    let result = (|| -> Result<V3ImportReport, String> {
        let mut map: HashMap<i64, i64> = HashMap::new();
        for (sid, name, exe, category, _total, alias) in &src_apps {
            if name.is_empty() {
                continue;
            }
            let did = db::app_id(dst, name, exe).map_err(sql_err)?;
            map.insert(*sid, did);
            let (d_exe, d_cat, d_alias): (String, String, String) = dst
                .query_row(
                    "SELECT COALESCE(exe,''), COALESCE(category,''), COALESCE(alias,'') FROM app WHERE id=?1",
                    params![did],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(sql_err)?;
            if d_cat.trim().is_empty() && !category.trim().is_empty() {
                dst.execute("UPDATE app SET category=?1 WHERE id=?2", params![category.trim(), did]).map_err(sql_err)?;
            }
            if d_alias.trim().is_empty() && !alias.trim().is_empty() {
                dst.execute("UPDATE app SET alias=?1 WHERE id=?2", params![alias.trim(), did]).map_err(sql_err)?;
            }
            if d_exe.trim().is_empty() && !exe.trim().is_empty() {
                dst.execute("UPDATE app SET exe=?1 WHERE id=?2", params![exe.trim(), did]).map_err(sql_err)?;
            }
        }
        let mut src_day_by_app: HashMap<i64, HashMap<String, i64>> = HashMap::new();
        let mut dates: HashSet<String> = HashSet::new();
        for (sid, date, secs) in &src_days {
            let Some(&did) = map.get(sid) else { continue; };
            if date.is_empty() {
                continue;
            }
            let v = (*secs).clamp(0, db::DAY_CAP);
            dst.execute(
                "INSERT INTO day(app_id, date, seconds) VALUES(?1, ?2, ?3)
                 ON CONFLICT(app_id, date) DO UPDATE SET seconds = MAX(seconds, excluded.seconds)",
                params![did, date, v],
            )
            .map_err(sql_err)?;
            src_day_by_app.entry(*sid).or_default().insert(date.clone(), v);
            dates.insert(date.clone());
        }
        for (sid, ts, secs) in &src_hours {
            let Some(&did) = map.get(sid) else { continue; };
            if ts.is_empty() {
                continue;
            }
            let v = (*secs).clamp(0, db::HOUR_CAP);
            dst.execute(
                "INSERT INTO hour(app_id, ts, seconds) VALUES(?1, ?2, ?3)
                 ON CONFLICT(app_id, ts) DO UPDATE SET seconds = MAX(seconds, excluded.seconds)",
                params![did, ts, v],
            )
            .map_err(sql_err)?;
        }
        for (sid, _name, _exe, _cat, total, _alias) in &src_apps {
            let Some(&did) = map.get(sid) else { continue; };
            let mut extra: i64 = 0;
            {
                let empty = HashMap::new();
                let smap = src_day_by_app.get(sid).unwrap_or(&empty);
                let mut st = dst.prepare("SELECT date, seconds FROM day WHERE app_id=?1").map_err(sql_err)?;
                let mut rows = st.query(params![did]).map_err(sql_err)?;
                while let Some(r) = rows.next().map_err(sql_err)? {
                    let date: String = r.get(0).map_err(sql_err)?;
                    let dsec: i64 = r.get(1).map_err(sql_err)?;
                    let s = *smap.get(&date).unwrap_or(&0);
                    if dsec > s {
                        extra = extra.saturating_add(dsec - s);
                    }
                }
            }
            let merged = (*total).max(0).saturating_add(extra);
            dst.execute("UPDATE app SET total_seconds=?1 WHERE id=?2", params![merged, did]).map_err(sql_err)?;
        }
        Ok(V3ImportReport {
            ok: true,
            apps: src_apps.len(),
            days: dates.len(),
            day_rows: src_days.len(),
            hour_rows: src_hours.len(),
            error: String::new(),
        })
    })();
    match result {
        Ok(rep) => {
            dst.execute_batch("COMMIT").map_err(sql_err)?;
            Ok(rep)
        }
        Err(e) => {
            let _ = dst.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

fn backup_db_before_import(db_path: &Path, label: &str, log: &Path) {
    if !db_path.is_file() {
        return;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let bak = db_path.with_file_name(format!("time-tracker.{label}-{stamp}.bak"));
    if fs::copy(db_path, &bak).is_ok() {
        for suffix in ["-wal", "-shm"] {
            let mut src = db_path.as_os_str().to_os_string();
            src.push(suffix);
            let src = PathBuf::from(src);
            if src.is_file() {
                let mut dst = bak.as_os_str().to_os_string();
                dst.push(suffix);
                let _ = fs::copy(&src, PathBuf::from(dst));
            }
        }
        crate::config::log(log, &format!("迁移前备份：{}", bak.display()));
    }
}

fn local_app_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

/// 按 v3 自己记录的 location 找活动 v3 数据库；找不到再退回 v3 默认数据目录。
pub fn find_v3_db() -> Option<PathBuf> {
    let base = local_app_data_dir()?;
    let apptimer = base.join("AppTimer");
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(v) = read_json(&apptimer.join("v3-settings.json")) {
        if let Some(loc) = v.get("location").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            cands.push(PathBuf::from(loc).join("程序使用记录").join("v3.db"));
        }
    }
    cands.push(apptimer.join("程序使用记录").join("v3.db"));
    cands.into_iter().find(|p| fs::metadata(p).map(|m| m.is_file() && m.len() > 0).unwrap_or(false))
}

pub fn v3_signature(path: &Path) -> Option<String> {
    let m = fs::metadata(path).ok()?;
    let mt = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{}", path.display(), m.len(), mt))
}

/// 启动时自动把 v3 数据合并进 v4（有指纹去重；导入前备份；失败不影响 v4 继续启动）。
pub fn auto_import_v3(db_path: &Path, cfg: &mut crate::config::Config, log: &Path) -> Option<V3ImportReport> {
    let src = match find_v3_db() {
        Some(p) => p,
        None => return None,
    };
    let sig = v3_signature(&src)?;
    if cfg.v3_import_signature.as_deref() == Some(sig.as_str()) {
        return None;
    }
    backup_db_before_import(db_path, "pre-v3", log);
    let conn = match crate::db::open(db_path) {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("V3导入失败：打开 v4 数据库失败 {e}");
            crate::config::log(log, &msg);
            return Some(V3ImportReport { error: msg, ..Default::default() });
        }
    };
    let rep = import_v3(&src, &conn);
    drop(conn);
    if rep.ok {
        let msg = format!(
            "V3导入成功：来源={} 应用={} 日期={} day行={} hour行={}",
            src.display(), rep.apps, rep.days, rep.day_rows, rep.hour_rows
        );
        crate::config::log(log, &msg);
        cfg.v3_import_signature = Some(sig);
        if let Err(e) = cfg.save() {
            crate::config::log(log, &format!("V3导入：保存迁移指纹失败 {e}"));
        }
    } else {
        crate::config::log(log, &format!("V3导入失败：来源={} {}", src.display(), rep.error));
    }
    Some(rep)
}

/// 桌面旧 v2/v1 JSON 归档（数据.json 目录 + 累计数据.json）。
pub fn find_v2_archive() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    let d = home.join("Desktop").join("程序使用记录");
    if d.is_dir() && d.join("累计数据.json").is_file() { Some(d) } else { None }
}

pub fn v2_signature(dir: &Path) -> Option<String> {
    let (files, bytes) = stats(dir);
    let m = fs::metadata(dir.join("累计数据.json")).ok()?;
    let mt = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{}|{}|{}", dir.display(), files, bytes, m.len(), mt))
}

/// 启动时自动导入旧 v2 JSON 归档；与现有库日期有重叠时跳过（避免覆盖 v3/v4 的日明细）。
pub fn auto_import_v2(db_path: &Path, cfg: &mut crate::config::Config, log: &Path) -> Option<ImportReport> {
    let dir = find_v2_archive()?;
    let sig = v2_signature(&dir)?;
    if cfg.v2_archive_signature.as_deref() == Some(sig.as_str()) {
        return None;
    }
    let conn = match crate::db::open(db_path) {
        Ok(c) => c,
        Err(e) => {
            crate::config::log(log, &format!("V2归档导入失败：打开 v4 数据库失败 {e}"));
            return Some(ImportReport { error: e.to_string(), ..Default::default() });
        }
    };
    let mut overlap: Option<String> = None;
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue; };
            if NaiveDate::parse_from_str(&name, "%Y-%m-%d").is_err() {
                continue;
            }
            let exists: i64 = conn
                .query_row("SELECT EXISTS(SELECT 1 FROM day WHERE date=?1)", params![name], |r| r.get(0))
                .unwrap_or(0);
            if exists > 0 {
                overlap = Some(name);
                break;
            }
        }
    }
    if let Some(date) = overlap {
        crate::config::log(log, &format!("V2归档跳过：{} 的日期 {date} 已在库中（不覆盖 v3/v4 日明细）", dir.display()));
        return None;
    }
    backup_db_before_import(db_path, "pre-v2", log);
    let rep = import_v2(&dir, &conn);
    drop(conn);
    if rep.ok {
        crate::config::log(
            log,
            &format!(
                "V2归档导入成功：来源={} 目录天数={} 应用={} 会话={} 小时={}",
                dir.display(), rep.days, rep.apps, rep.sessions, rep.hours
            ),
        );
        cfg.v2_archive_signature = Some(sig);
        if let Err(e) = cfg.save() {
            crate::config::log(log, &format!("V2归档导入：保存指纹失败 {e}"));
        }
    } else {
        crate::config::log(log, &format!("V2归档导入失败：来源={} {}", dir.display(), rep.error));
    }
    Some(rep)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_base(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!(
            "tt-legacy-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn migrate_copies_own_entries_and_verifies() {
        let base = temp_base("migrate");
        let _cleanup = Cleanup(base.clone());
        let src = base.join("src");
        let dst = base.join("dst");
        fs::create_dir_all(src.join("2026-05-30")).unwrap();
        fs::write(src.join("2026-05-30").join("数据.json"), b"{\"usage\":{}}").unwrap();
        fs::write(src.join("time-tracker.db"), vec![1u8, 2, 3, 4, 5]).unwrap();
        fs::write(src.join("报告_x.pdf"), b"%PDF-1.4 test").unwrap();
        fs::write(src.join("unrelated.txt"), b"keep out").unwrap();
        fs::write(src.join("2026-05-30").join("notes.txt"), b"inside day dir").unwrap();

        let before = snapshot(&src);
        assert_eq!(before.len(), 4);
        let (count, bytes) = stats(&src);
        assert_eq!(count, 4);
        assert_eq!(bytes, before.values().sum::<u64>());

        let rep = migrate(&src, &dst);
        assert!(rep.ok, "error: {}", rep.error);
        assert_eq!(rep.error, "");
        assert_eq!(rep.files, 4);
        assert_eq!(rep.bytes, bytes);

        assert_eq!(fs::read(dst.join("time-tracker.db")).unwrap(), vec![1u8, 2, 3, 4, 5]);
        assert!(dst.join("2026-05-30").join("数据.json").is_file());
        assert!(dst.join("2026-05-30").join("notes.txt").is_file());
        assert!(dst.join("报告_x.pdf").is_file());
        assert!(!dst.join("unrelated.txt").exists());
        // 源目录保留
        assert!(src.join("time-tracker.db").is_file());
        assert!(src.join("2026-05-30").join("数据.json").is_file());
        assert!(src.join("unrelated.txt").is_file());

        // 非空目标被拒绝
        let dst2 = base.join("dst2");
        fs::create_dir_all(&dst2).unwrap();
        fs::write(dst2.join("other.txt"), b"x").unwrap();
        let rep2 = migrate(&src, &dst2);
        assert!(!rep2.ok);
        assert_eq!(rep2.error, "目标目录不是空目录，请换一个空文件夹");
        assert!(dst2.join("other.txt").is_file());
        assert!(!dst2.join("time-tracker.db").exists());

        // 同一目录与嵌套目标被拒绝
        let same = migrate(&src, &src);
        assert!(!same.ok);
        assert_eq!(same.error, "目标与当前是同一个目录");
        let nested = migrate(&src, &src.join("nested"));
        assert!(!nested.ok);
        assert!(nested.error.contains("嵌套"));
        assert!(!src.join("nested").exists());
    }

    #[test]
    fn purge_removes_only_own_entries() {
        let base = temp_base("purge");
        let _cleanup = Cleanup(base.clone());
        let root = base.join("root");
        fs::create_dir_all(root.join("2026-05-30")).unwrap();
        fs::create_dir_all(root.join("other")).unwrap();
        fs::write(root.join("2026-05-30").join("数据.json"), b"aaaa").unwrap();
        fs::write(root.join("time-tracker.db"), b"12345678").unwrap();
        fs::write(root.join("报告_a.pdf"), b"pdfdata").unwrap();
        fs::write(root.join("周报_1.pdf"), b"week").unwrap();
        fs::write(root.join("累计导出_1.csv"), b"csv").unwrap();
        fs::write(root.join("x.json.bak"), b"bak").unwrap();
        fs::write(root.join("unrelated.txt"), b"keep").unwrap();
        fs::write(root.join("other").join("data.txt"), b"keep2").unwrap();

        let (n, bytes) = stats(&root);
        assert_eq!(n, 6);
        let expected: u64 = 4 + 8 + 7 + 4 + 3 + 3;
        assert_eq!(bytes, expected);

        let (removed, freed, dir_gone) = purge(&root);
        assert_eq!(removed, 6);
        assert_eq!(freed, expected);
        assert!(!dir_gone);
        assert!(root.is_dir());
        assert!(root.join("unrelated.txt").is_file());
        assert!(root.join("other").join("data.txt").is_file());
        assert!(!root.join("2026-05-30").exists());
        assert!(!root.join("time-tracker.db").exists());
        assert!(!root.join("报告_a.pdf").exists());
        assert!(!root.join("周报_1.pdf").exists());
        assert!(!root.join("累计导出_1.csv").exists());
        assert!(!root.join("x.json.bak").exists());

        // 移除剩余无关文件后，再清一次：目录本身也删除
        fs::remove_dir_all(root.join("other")).unwrap();
        fs::remove_file(root.join("unrelated.txt")).unwrap();
        let (r2, f2, gone2) = purge(&root);
        assert_eq!((r2, f2, gone2), (0, 0, true));
        assert!(!root.exists());

        // 不存在的目录
        assert_eq!(purge(&root), (0, 0, false));
    }

    #[test]
    fn import_v2_imports_and_is_idempotent() {
        let base = temp_base("import");
        let _cleanup = Cleanup(base.clone());
        let src = base.join("v2");
        let day_dir = src.join("2026-05-30");
        fs::create_dir_all(&day_dir).unwrap();
        fs::write(
            day_dir.join("数据.json"),
            r#"{
                "usage": {"chrome.exe": 3600, "code.exe": 90000},
                "sessions": [
                    {"app": "chrome.exe", "start": "2026-05-30T10:50:00", "end": "2026-05-30T11:10:00", "duration_seconds": 1200},
                    {"app": "code.exe", "start": "2026-05-30T11:30:00", "end": "2026-05-30T11:50:00", "duration_seconds": 1200},
                    {"app": "cap.exe", "start": "2026-05-30 15:00:00", "end": "2026-05-30 16:00:00", "duration_seconds": 3600},
                    {"app": "cap.exe", "start": "2026-05-30 15:00:00", "end": "2026-05-30 16:00:00", "duration_seconds": 3600}
                ]
            }"#,
        )
        .unwrap();
        // 非法日期目录应被忽略
        fs::create_dir_all(src.join("not-a-date")).unwrap();
        fs::write(
            src.join("not-a-date").join("数据.json"),
            r#"{"usage":{"x.exe":1}}"#,
        )
        .unwrap();
        // 空日目录应被跳过
        fs::create_dir_all(src.join("2026-05-31")).unwrap();
        fs::write(src.join("2026-05-31").join("数据.json"), "{}").unwrap();
        fs::write(
            src.join("分类标签.json"),
            r#"{"categories":{"chrome.exe":"浏览器","code.exe":"开发"}}"#,
        )
        .unwrap();
        fs::write(
            src.join("累计数据.json"),
            r#"{"cumulative":{"chrome.exe":7000.4,"code.exe":123456,"newapp.exe":500}}"#,
        )
        .unwrap();

        let db_path = base.join("tt.db");
        let conn = db::open(&db_path).unwrap();
        // 预置同一日期旧数据，导入应清掉
        let stale = db::app_id(&conn, "stale.exe", "").unwrap();
        conn.execute(
            "INSERT INTO day(app_id, date, seconds) VALUES(?1,'2026-05-30',55)",
            params![stale],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO hour(app_id, ts, seconds) VALUES(?1,'2026-05-30 23:00',55)",
            params![stale],
        )
        .unwrap();

        let rep = import_v2(&src, &conn);
        assert!(rep.ok, "error: {}", rep.error);
        assert_eq!(rep.error, "");
        assert_eq!(rep.days, 1);
        assert_eq!(rep.apps, 4);
        assert_eq!(rep.sessions, 4);
        assert_eq!(rep.hours, 4);

        let app_id = |name: &str| -> i64 {
            conn.query_row(
                "SELECT id FROM app WHERE name = ?1 COLLATE NOCASE",
                params![name],
                |r| r.get(0),
            )
            .unwrap()
        };
        let day_secs = |name: &str| -> i64 {
            conn.query_row(
                "SELECT COALESCE((SELECT seconds FROM day WHERE app_id = ?1 AND date = '2026-05-30'), -1)",
                params![app_id(name)],
                |r| r.get(0),
            )
            .unwrap()
        };
        let hour_secs = |name: &str, ts: &str| -> i64 {
            conn.query_row(
                "SELECT COALESCE((SELECT seconds FROM hour WHERE app_id = ?1 AND ts = ?2), -1)",
                params![app_id(name), ts],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(day_secs("chrome.exe"), 3600);
        assert_eq!(day_secs("code.exe"), 86400);
        assert_eq!(hour_secs("chrome.exe", "2026-05-30 10:00"), 600);
        assert_eq!(hour_secs("chrome.exe", "2026-05-30 11:00"), 600);
        assert_eq!(hour_secs("code.exe", "2026-05-30 11:00"), 1200);
        assert_eq!(hour_secs("cap.exe", "2026-05-30 15:00"), 3600);

        // 旧数据已清除
        let stale_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM day WHERE app_id = ?1", params![stale], |r| r.get(0))
            .unwrap();
        assert_eq!(stale_rows, 0);
        let stale_hours: i64 = conn
            .query_row("SELECT COUNT(*) FROM hour WHERE app_id = ?1", params![stale], |r| r.get(0))
            .unwrap();
        assert_eq!(stale_hours, 0);

        let category = |name: &str| -> String {
            conn.query_row("SELECT category FROM app WHERE id = ?1", params![app_id(name)], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(category("chrome.exe"), "浏览器");
        assert_eq!(category("code.exe"), "开发");
        assert_eq!(category("cap.exe"), "");
        let total = |name: &str| -> i64 {
            conn.query_row(
                "SELECT total_seconds FROM app WHERE id = ?1",
                params![app_id(name)],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(total("chrome.exe"), 7000);
        assert_eq!(total("code.exe"), 123456);
        assert_eq!(total("newapp.exe"), 500);

        // 二次导入幂等
        let rep2 = import_v2(&src, &conn);
        assert!(rep2.ok, "error: {}", rep2.error);
        assert_eq!((rep2.days, rep2.apps, rep2.sessions, rep2.hours), (1, 4, 4, 4));
        assert_eq!(day_secs("chrome.exe"), 3600);
        assert_eq!(day_secs("code.exe"), 86400);
        assert_eq!(hour_secs("chrome.exe", "2026-05-30 10:00"), 600);
        assert_eq!(hour_secs("cap.exe", "2026-05-30 15:00"), 3600);
        assert_eq!(total("chrome.exe"), 7000);
        assert_eq!(total("newapp.exe"), 500);
        let day_rows: i64 = conn.query_row("SELECT COUNT(*) FROM day", [], |r| r.get(0)).unwrap();
        let hour_rows: i64 = conn.query_row("SELECT COUNT(*) FROM hour", [], |r| r.get(0)).unwrap();
        assert_eq!(day_rows, 2);
        assert_eq!(hour_rows, 4);
        drop(conn);
    }

    #[test]
    fn import_v3_merges_history_preserves_v4_and_is_idempotent() {
        let base = temp_base("v3import");
        let src_path = base.join("v3.db");
        {
            let src = rusqlite::Connection::open(&src_path).unwrap();
            src.execute_batch(
                "CREATE TABLE app (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, exe TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '', total_seconds INTEGER NOT NULL DEFAULT 0, alias TEXT NOT NULL DEFAULT '');
                 CREATE TABLE day (app_id INTEGER NOT NULL, date TEXT NOT NULL, seconds INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (app_id, date));
                 CREATE TABLE hour (app_id INTEGER NOT NULL, ts TEXT NOT NULL, seconds INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (app_id, ts));",
            )
            .unwrap();
            src.execute_batch(
                "INSERT INTO app VALUES(1,'chrome.exe','C:\\Chrome.exe','工作',100000,'浏览器');
                 INSERT INTO app VALUES(2,'code.exe','','学习',50000,'');
                 INSERT INTO app VALUES(3,'OnlyV3.exe','C:\\x.exe','',2000,'v3only');
                 INSERT INTO app VALUES(4,'OLD.exe','','',0,'');
                 INSERT INTO day VALUES(1,'2026-11-20',3600);
                 INSERT INTO day VALUES(1,'2026-12-26',1000);
                 INSERT INTO day VALUES(2,'2026-11-20',1800);
                 INSERT INTO day VALUES(3,'2026-11-21',2000);
                 INSERT INTO day VALUES(4,'2026-11-22',50);
                 INSERT INTO hour VALUES(1,'2026-11-20 10:00',600);
                 INSERT INTO hour VALUES(2,'2026-11-20 11:00',300);
                 INSERT INTO hour VALUES(3,'2026-11-21 12:00',900);",
            )
            .unwrap();
        }
        let dst_path = base.join("time-tracker.db");
        let conn = db::open(&dst_path).unwrap();
        // v4 已有当天并行数据与用户自定义分类/别名
        let _chrome = db::app_id(&conn, "chrome.exe", "").unwrap();
        let code = db::app_id(&conn, "code.exe", "C:\\NewCode.exe").unwrap();
        let new4 = db::app_id(&conn, "new4.exe", "C:\\new4.exe").unwrap();
        conn.execute_batch(
            "UPDATE app SET category='自定', alias='我的代码', total_seconds=800 WHERE name='code.exe';
             UPDATE app SET total_seconds=1500 WHERE name='chrome.exe';
             UPDATE app SET total_seconds=400 WHERE name='new4.exe';
             INSERT INTO day VALUES(1, '2026-12-26', 1500);",
        )
        .unwrap();
        conn.execute("INSERT INTO day VALUES(?1, '2026-12-26', 700)", params![code]).unwrap();
        conn.execute("INSERT INTO day VALUES(?1, '2026-12-26', 400)", params![new4]).unwrap();

        let rep = import_v3(&src_path, &conn);
        assert!(rep.ok, "error: {}", rep.error);
        assert_eq!((rep.apps, rep.days, rep.day_rows, rep.hour_rows), (4, 4, 5, 3));

        let s = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        let txt = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        // 应用合并：新应用带入，同名不区分大小写；v4 自定义分类/别名不被覆盖，空分类由 v3 补齐
        assert_eq!(s("SELECT COUNT(*) FROM app"), 5);
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='OnlyV3.exe'"), 2000);
        assert_eq!(txt("SELECT category FROM app WHERE name='chrome.exe'"), "工作");
        assert_eq!(txt("SELECT alias FROM app WHERE name='chrome.exe'"), "浏览器");
        assert_eq!(txt("SELECT category FROM app WHERE name='code.exe'"), "自定");
        assert_eq!(txt("SELECT alias FROM app WHERE name='code.exe'"), "我的代码");
        // 日/小时同键取 MAX：v4 当天 1500 > v3 1000 保留 1500；v3 历史新增
        assert_eq!(s("SELECT seconds FROM day WHERE app_id=1 AND date='2026-12-26'"), 1500);
        assert_eq!(s("SELECT seconds FROM day WHERE app_id=1 AND date='2026-11-20'"), 3600);
        assert_eq!(s("SELECT seconds FROM day WHERE app_id=2 AND date='2026-12-26'"), 700);
        assert_eq!(s("SELECT seconds FROM hour WHERE app_id=1 AND ts='2026-11-20 10:00'"), 600);
        // total = v3 累计历史 + v4 多出的日明细（chrome 当天多 500；code 当天 700 不在 v3 日表）
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='chrome.exe'"), 100500);
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='code.exe'"), 50700);
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='new4.exe'"), 400);

        // 二次导入完全幂等：不重复累计、不新增行
        let rep2 = import_v3(&src_path, &conn);
        assert!(rep2.ok, "error: {}", rep2.error);
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='chrome.exe'"), 100500);
        assert_eq!(s("SELECT total_seconds FROM app WHERE name='code.exe'"), 50700);
        assert_eq!(s("SELECT COUNT(*) FROM day"), 7);
        assert_eq!(s("SELECT COUNT(*) FROM hour"), 3);
        drop(conn);

        // 不存在/非 SQLite 来源给出错误而不是 panic
        let bad = import_v3(&base.join("missing.db"), &db::open(&dst_path).unwrap());
        assert!(!bad.ok && !bad.error.is_empty());
    }
}
