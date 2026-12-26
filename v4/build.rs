//! Build script: embed the Time Tracker clock icon as a Win32 resource.
//!
//! Zero extra dependencies: when targeting *-pc-windows-msvc, the resource
//! script assets/time-tracker.rc is compiled with the Windows SDK's rc.exe
//! into $OUT_DIR/time-tracker.res, then handed to the linker through
//! cargo:rustc-link-arg. Explorer, shortcuts and taskbar pins therefore read
//! the multi-size clock icon straight from the PE resource directory.
//!
//! rc.exe is looked up in this order:
//!   1. TIME_TRACKER_RC (optional explicit path to rc.exe; disables search)
//!   2. PATH
//!   3. Windows SDK: bin/<version>/<arch>/rc.exe under WindowsSdkDir,
//!      WindowsSdkBinPath, the standard Program Files Kits roots, or the
//!      KitsRoot10 registry value (newest SDK version first)
//!
//! If no usable rc.exe is found the build is NOT failed: a cargo:warning is
//! printed and the executable is linked without the icon resource. Set
//! TIME_TRACKER_REQUIRE_ICON=1 to turn that into an error (useful for release
//! builds / CI where the embedded icon is mandatory).
//!
//! Regenerate assets/time-tracker.ico from src/iconart.rs with:
//!     python tools/gen_icon.py

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RC_REL: &str = "assets/time-tracker.rc";
const ICO_REL: &str = "assets/time-tracker.ico";
const OUT_RES_NAME: &str = "time-tracker.res";

fn main() {
    println!("cargo:rerun-if-changed={RC_REL}");
    println!("cargo:rerun-if-changed={ICO_REL}");
    for var in [
        "TIME_TRACKER_RC",
        "TIME_TRACKER_REQUIRE_ICON",
        "WindowsSdkDir",
        "WindowsSDKVersion",
        "WindowsSdkBinPath",
        "ProgramFiles(x86)",
        "ProgramFiles",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    // Win32 PE resources only exist on Windows targets.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // rc.exe -> COFF .res is the MSVC resource path. GNU targets use windres,
    // which is intentionally not wired up here: skip rather than break them.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        skip_or_fail("target environment is not MSVC; icon resource was not embedded");
        return;
    }

    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by Cargo"),
    );
    let rc_file = manifest_dir.join(RC_REL);
    let ico_file = manifest_dir.join(ICO_REL);
    if !rc_file.is_file() || !ico_file.is_file() {
        skip_or_fail(&format!(
            "missing {} or {} (regenerate with: python tools/gen_icon.py)",
            rc_file.display(),
            ico_file.display()
        ));
        return;
    }

    let arch = rc_arch();
    let Some(rc_exe) = find_rc(arch) else {
        skip_or_fail(&format!(
            "rc.exe ({arch}) was not found in TIME_TRACKER_RC, PATH, or the Windows SDK directories; exe linked without icon resource"
        ));
        return;
    };

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let res_file = out_dir.join(OUT_RES_NAME);
    // Never link a stale resource if rc.exe fails midway.
    let _ = fs::remove_file(&res_file);

    let output = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        // "time-tracker.ico" in the .rc is relative to assets/.
        .current_dir(manifest_dir.join("assets"))
        .output();

    match output {
        Ok(out)
            if out.status.success()
                && fs::metadata(&res_file).map(|m| m.len() > 0).unwrap_or(false) =>
        {
            println!("cargo:rustc-link-arg={}", res_file.display());
        }
        Ok(out) => {
            let _ = fs::remove_file(&res_file);
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = match (stderr.is_empty(), stdout.is_empty()) {
                (false, false) => format!("{stderr} / {stdout}"),
                (false, true) => stderr,
                (true, false) => stdout,
                (true, true) => "no output from rc.exe".to_string(),
            };
            skip_or_fail(&format!(
                "{} failed ({}) compiling {}: {detail}",
                rc_exe.display(),
                out.status,
                rc_file.display()
            ));
        }
        Err(err) => {
            let _ = fs::remove_file(&res_file);
            skip_or_fail(&format!("could not run {}: {err}", rc_exe.display()));
        }
    }
}

/// Missing resource compiler: warn and keep building, unless the caller opted
/// into strict mode for release/CI builds.
fn skip_or_fail(message: &str) {
    if env_flag("TIME_TRACKER_REQUIRE_ICON") {
        panic!("time-tracker icon resource: {message}");
    }
    println!("cargo:warning=time-tracker icon resource was not embedded: {message}");
}

fn env_flag(name: &str) -> bool {
    match env::var(name) {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => false,
    }
}

/// SDK tools folder for the target architecture (x64, x86, arm64, arm).
fn rc_arch() -> &'static str {
    match env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default().as_str() {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" | "i686" => "x86",
        "arm" | "thumbv7a" => "arm",
        _ => "x64",
    }
}

fn host_rc_arch() -> &'static str {
    match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        "arm" => "arm",
        _ => "x64",
    }
}

/// Prefer the target arch, then the host arch, then any SDK arch: rc.exe only
/// emits COFF resource data, so any working Windows rc.exe can compile for any
/// target architecture.
fn arch_search_order(preferred: &'static str) -> Vec<&'static str> {
    let mut arches: Vec<&'static str> = Vec::new();
    for arch in [preferred, host_rc_arch(), "x64", "x86", "arm64", "arm"] {
        if !arches.contains(&arch) {
            arches.push(arch);
        }
    }
    arches
}

fn find_rc(arch: &'static str) -> Option<PathBuf> {
    // Explicit override: use exactly this path (no fallback), so tests/CI can
    // force the "missing rc.exe" path deterministically.
    if let Some(explicit) = env::var_os("TIME_TRACKER_RC").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(explicit);
        return path.is_file().then_some(path);
    }

    // 1. PATH.
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 2. Windows SDK roots.
    let arches = arch_search_order(arch);
    sdk_roots()
        .into_iter()
        .find_map(|root| find_rc_in_root(&root, &arches))
}

/// Candidate Windows SDK / Kits roots, most explicit environment first.
fn sdk_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    for var in [
        "WindowsSdkDir",
        "WindowsSdkDir_10",
        "WindowsSdkDir_81",
        "WindowsSdkDir_8",
    ] {
        if let Some(value) = env::var_os(var).filter(|value| !value.is_empty()) {
            push_unique(&mut roots, PathBuf::from(value));
        }
    }

    // WindowsSdkBinPath often already points at ...\10\bin\<version>\<arch>\.
    if let Some(value) = env::var_os("WindowsSdkBinPath").filter(|value| !value.is_empty()) {
        let bin = PathBuf::from(value);
        if let Some(parent) = bin.parent() {
            push_unique(&mut roots, parent.to_path_buf());
        }
        push_unique(&mut roots, bin);
    }

    let mut program_dirs: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(value) = env::var_os(var).filter(|value| !value.is_empty()) {
            push_unique(&mut program_dirs, PathBuf::from(value));
        }
    }
    for fallback in ["C:\\Program Files (x86)", "C:\\Program Files"] {
        push_unique(&mut program_dirs, PathBuf::from(fallback));
    }
    for base in &program_dirs {
        for version in ["10", "8.1", "8.0"] {
            let root = base.join("Windows Kits").join(version);
            if root.is_dir() {
                push_unique(&mut roots, root);
            }
        }
    }

    // Last resort: KitsRoot10 can live on a non-default drive.
    if let Some(root) = kits_root_from_registry() {
        push_unique(&mut roots, root);
    }
    roots
}

fn push_unique(list: &mut Vec<PathBuf>, value: PathBuf) {
    if !value.as_os_str().is_empty() && !list.contains(&value) {
        list.push(value);
    }
}

/// Search one SDK root. Supports:
///   <root>\bin\<version>\<arch>\rc.exe   (Windows SDK 10)
///   <root>\bin\<arch>\rc.exe             (Windows SDK 8.1 and earlier)
///   <root>\<arch>\rc.exe or <root>\rc.exe (WindowsSdkBinPath variants)
fn find_rc_in_root(root: &Path, arches: &[&'static str]) -> Option<PathBuf> {
    for arch in arches {
        let candidate = root.join(arch).join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let candidate = root.join("rc.exe");
    if candidate.is_file() {
        return Some(candidate);
    }

    let mut bins = vec![root.join("bin")];
    if root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
    {
        bins.insert(0, root.to_path_buf());
    }

    for bin in bins {
        if !bin.is_dir() {
            continue;
        }
        // Legacy layout: <root>\bin\<arch>\rc.exe.
        for arch in arches {
            let candidate = bin.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        // Modern layout: <root>\bin\<version>\<arch>\rc.exe; newest SDK first.
        let mut versions: Vec<(Vec<u64>, String, PathBuf)> = Vec::new();
        let Ok(entries) = fs::read_dir(&bin) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            // Version folders start with a digit; arch folders were handled above.
            if !name.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            versions.push((version_key(name), name.to_string(), path));
        }
        versions.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        for (_key, _name, dir) in &versions {
            for arch in arches {
                let candidate = dir.join(arch).join("rc.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// "10.0.26100.0" -> [10, 0, 26100, 0], so versions sort numerically.
fn version_key(name: &str) -> Vec<u64> {
    let mut key: Vec<u64> = name
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect();
    key.resize(4, 0);
    key
}

/// Read HKLM\SOFTWARE\Microsoft\Windows Kits\Installed Roots\KitsRoot10.
fn kits_root_from_registry() -> Option<PathBuf> {
    let output = Command::new("reg.exe")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows Kits\Installed Roots",
            "/v",
            "KitsRoot10",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() == Some("KitsRoot10") && words.next() == Some("REG_SZ") {
            let value = line.split("REG_SZ").nth(1)?.trim();
            if !value.is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}
