//! 设置页“该数据目录内容”的统计与格式化。
//!
//! 计数口径完全复用 [`crate::legacy::stats`]：只认 Time Tracker 自己的顶层条目，
//! 日期目录内的普通文件递归计数；无关文件/目录不计。
//!
//! 设置页每帧都会重绘，因此这里只在最近一个目录的缓存缺失、目录变化、
//! 超过 `max_age`（或 `max_age == 0`）时才访问文件系统；失败结果同样缓存。
//! 缓存只保存统计值，不持有目录句柄，不会阻止目录删除或迁移。
//! 缓存槽是线程本地的（每个线程各自一个 `Mutex`）：界面固定在主线程调用，
//! 并行测试线程也不会互相覆盖。

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 当前（或最近查询的）数据目录的统计结果。
///
/// `ok == false` 表示目录不存在、不是目录或无法读取；此时 `files == 0`、
/// `bytes == 0` 只是占位，调用方不应把它当作“空目录”。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirStats {
    /// 计入统计的普通文件数（日期目录内递归）。
    pub files: usize,
    /// 上述文件的字节数之和（逻辑大小，不是磁盘占用）。
    pub bytes: u64,
    /// 目录存在、为目录且成功读取；空目录同样是 `true`。
    pub ok: bool,
}

struct CachedDir {
    dir: PathBuf,
    at: Instant,
    stats: DirStats,
}

// 每个线程最近一个目录的单槽缓存。仅缓存统计值，不缓存目录句柄。
thread_local! {
    static LAST: Mutex<Option<CachedDir>> = const { Mutex::new(None) };
}

fn failed() -> DirStats {
    DirStats {
        files: 0,
        bytes: 0,
        ok: false,
    }
}

fn measure(dir: &Path) -> DirStats {
    // legacy::stats 把不存在/不可读也折叠成 (0, 0)，所以先独立判断目录是否真实可读。
    let Ok(meta) = std::fs::metadata(dir) else {
        return failed();
    };
    if !meta.is_dir() || std::fs::read_dir(dir).is_err() {
        return failed();
    }
    let (files, bytes) = crate::legacy::stats(dir);
    DirStats {
        files,
        bytes,
        ok: true,
    }
}

/// 取目录统计的缓存值；必要时重新访问文件系统。
///
/// - 仅缓存**调用线程**最近查询的一个目录；传入另一个目录立即重算并替换旧缓存。
/// - 同一目录且 `0 < age < max_age` 时直接返回缓存，不做文件 IO。
/// - `max_age == Duration::ZERO` 强制重算（调用方可在迁移/清理/导入后刷新）。
/// - 在 `max_age` 内目录内容变化不会自动发现，这是避免每帧 IO 的预期代价。
/// - 不同线程各有独立缓存槽：界面在主线程调用不受后台线程影响，并行测试也不会串槽。
/// - 目录不存在、不是目录或读取失败时返回 `ok = false`，不 panic。
pub fn cached(dir: &Path, max_age: Duration) -> DirStats {
    LAST.with(|slot| {
        // 统计过程没有用户代码回调；即使锁曾被 panic 污染，也不让 UI 跟着 panic。
        let mut last = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !max_age.is_zero() {
            if let Some(entry) = last.as_ref() {
                if entry.dir == dir && entry.at.elapsed() < max_age {
                    return entry.stats;
                }
            }
        }
        let stats = measure(dir);
        *last = Some(CachedDir {
            dir: dir.to_path_buf(),
            // 从统计完成时开始计龄：耗时统计本身不挤占调用方的缓存有效期。
            at: Instant::now(),
            stats,
        });
        stats
    })
}

/// 按 v3 的 1024 进制与一位小数风格显示逻辑字节数。
///
/// 不足 1 KiB 显示精确字节（`B`），其余依次用 `KB`、`MB`；超过 1 GiB 仍以 MB 表示，
/// 不引入 v3 没有的 GB/TB 单位。
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    let n = bytes as f64;
    if n >= MIB {
        format!("{:.1} MB", n / MIB)
    } else if n >= KIB {
        format!("{:.1} KB", n / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// 每个测试独立临时目录，Drop 时清理；不依赖任何外部测试框架。
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "tt-dirstats-{}-{}-{}",
                std::process::id(),
                tag,
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("创建测试临时目录");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(root: &Path, rel: &str, size: usize) {
        let p = root.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("创建测试子目录");
        }
        fs::write(&p, vec![0x5Au8; size]).expect("写入测试文件");
    }

    #[test]
    fn format_bytes_uses_v3_style_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(5 * 1024 * 1024 + 512 * 1024), "5.5 MB");
        // 与 v3 一样不引入 GB：大目录仍以 MB 显示。
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3072.0 MB");
    }

    #[test]
    fn counts_like_legacy_stats_only_own_entries() {
        let tmp = TempDir::new("count");
        // 日期目录及其嵌套普通文件：计入。
        write_file(&tmp.path, "2026-05-30/数据.json", 100);
        write_file(&tmp.path, "2026-05-30/sub/附件.bin", 23);
        // 顶层白名单：数据库与周报计入。
        write_file(&tmp.path, "time-tracker.db", 300);
        write_file(&tmp.path, "周报_2026-W22.txt", 17);
        // 不在白名单的顶层文件、目录及其内容：不计。
        write_file(&tmp.path, "unrelated.txt", 999);
        write_file(&tmp.path, "notes/keep.txt", 888);

        let stats = cached(&tmp.path, Duration::ZERO);
        assert_eq!(
            stats,
            DirStats {
                files: 4,
                bytes: 440,
                ok: true,
            }
        );
        // 空目录是成功的 0，不是失败。
        let empty = TempDir::new("empty");
        assert_eq!(
            cached(&empty.path, Duration::ZERO),
            DirStats {
                files: 0,
                bytes: 0,
                ok: true,
            }
        );
    }

    #[test]
    fn caches_one_directory_and_refreshes_on_switch_force_or_age() {
        let first = TempDir::new("cache-first");
        let second = TempDir::new("cache-second");
        write_file(&first.path, "time-tracker.db", 100);
        write_file(&second.path, "time-tracker.db", 200);
        write_file(&second.path, "报告_2026-05-30.pdf", 300);

        let hour = Duration::from_secs(3600);
        let a1 = cached(&first.path, hour);
        assert_eq!(a1, DirStats { files: 1, bytes: 100, ok: true });

        // 同一目录、有效期内：新增文件也不会触发 IO，仍返回缓存值。
        write_file(&first.path, "time-tracker.db-wal", 50);
        let a_cached = cached(&first.path, hour);
        assert_eq!(a_cached, a1, "有效期内不应重扫目录");

        // 换目录：立即重算第二个目录，并成为新的唯一缓存槽。
        let b = cached(&second.path, hour);
        assert_eq!(b, DirStats { files: 2, bytes: 500, ok: true });

        // 再切回第一个目录：缓存里只有第二个，所以立即重算并看到刚才的 WAL。
        let a2 = cached(&first.path, hour);
        assert_eq!(a2, DirStats { files: 2, bytes: 150, ok: true });

        // max_age == 0：即使同一目录、刚刚统计过，也强制刷新。
        write_file(&first.path, "累计导出_2026.csv", 25);
        let a3 = cached(&first.path, Duration::ZERO);
        assert_eq!(a3, DirStats { files: 3, bytes: 175, ok: true });

        // 超过 max_age：到期自动重算。
        write_file(&first.path, "time-tracker.db-shm", 7);
        let ttl = Duration::from_millis(25);
        std::thread::sleep(Duration::from_millis(60));
        let a4 = cached(&first.path, ttl);
        assert_eq!(a4, DirStats { files: 4, bytes: 182, ok: true });
    }

    #[test]
    fn cache_slot_is_thread_local_and_does_not_leak_between_threads() {
        let tmp = TempDir::new("thread-local");
        write_file(&tmp.path, "time-tracker.db", 100);
        let hour = Duration::from_secs(3600);

        // 当前测试线程先缓存旧结果。
        let old = cached(&tmp.path, hour);
        assert_eq!(old, DirStats { files: 1, bytes: 100, ok: true });

        // 新增文件后，新线程没有“当前线程的旧缓存”，应立即看到最新目录内容。
        write_file(&tmp.path, "time-tracker.db-wal", 50);
        let path = tmp.path.clone();
        let fresh = std::thread::spawn(move || cached(&path, hour))
            .join()
            .expect("统计子线程不应 panic");
        assert_eq!(fresh, DirStats { files: 2, bytes: 150, ok: true });

        // 子线程的统计也不得覆盖原线程在有效期内的缓存。
        assert_eq!(cached(&tmp.path, hour), old);
    }

    #[test]
    fn failure_is_not_ok_and_does_not_panic() {
        let tmp = TempDir::new("failure");
        let missing = tmp.path.join("不存在的目录");
        assert_eq!(
            cached(&missing, Duration::from_secs(60)),
            DirStats { files: 0, bytes: 0, ok: false }
        );
        // 普通文件不是数据目录。
        write_file(&tmp.path, "not-a-dir.txt", 12);
        assert_eq!(
            cached(&tmp.path.join("not-a-dir.txt"), Duration::ZERO),
            DirStats { files: 0, bytes: 0, ok: false }
        );

        // 失败结果同样受缓存保护。重新统计一次，把“目录不存在”放回缓存槽
        // （上面查普通文件时用了 ZERO，已把缓存槽换成那个文件）。
        assert_eq!(
            cached(&missing, Duration::from_secs(60)),
            DirStats { files: 0, bytes: 0, ok: false }
        );
        // 目录在有效期内出现，缓存仍返回失败；强制刷新可立即恢复成功。
        fs::create_dir_all(&missing).unwrap();
        assert!(!cached(&missing, Duration::from_secs(60)).ok);
        assert_eq!(
            cached(&missing, Duration::ZERO),
            DirStats { files: 0, bytes: 0, ok: true }
        );
    }
}
