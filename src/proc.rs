//! Работа с `/proc`: определение пути к бинарнику и типа приложения.

use std::fs;
use std::io::Read;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryKind {
    Native,
    Wine,
    Flatpak,
    Unknown,
}

/// Определить путь к бинарнику по pid.
pub fn resolve_exe(pid: u32) -> (String, BinaryKind) {
    let exe_link = format!("/proc/{pid}/exe");
    let exe_path = match fs::read_link(&exe_link) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => return (String::new(), BinaryKind::Unknown),
    };

    let base = exe_path.rsplit('/').next().unwrap_or("");

    if matches!(
        base,
        "wine" | "wine64" | "wine-preloader" | "wine64-preloader"
    ) {
        if let Some(w) = wine_exe_from_maps(pid) {
            return (w, BinaryKind::Wine);
        }
        return (exe_path, BinaryKind::Wine);
    }

    if base == "bwrap" {
        return (exe_path, BinaryKind::Flatpak);
    }

    if exe_path.starts_with("/tmp/.mount_") {
        if let Some(appimage) = resolve_appimage(pid, &exe_path) {
            return (appimage, BinaryKind::Native);
        }
    }

    (exe_path, BinaryKind::Native)
}

fn resolve_appimage(pid: u32, exe_path: &str) -> Option<String> {
    if let Some(path) = appimage_from_environ(pid) {
        return Some(path);
    }

    let mount_dir = mount_root(exe_path)?;
    find_appimage_fuse_daemon(mount_dir)
}

/// Выделить корень точки монтирования `/tmp/.mount_XXXXXX` из полного пути.
fn mount_root(exe_path: &str) -> Option<&str> {
    let rest = exe_path.strip_prefix("/tmp/.mount_")?;
    let end = rest.find('/')?;
    Some(&exe_path[.."/tmp/.mount_".len() + end])
}

fn appimage_from_environ(pid: u32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let mut argv0 = None;
    let mut owd = None;

    for entry in bytes.split(|&b| b == 0) {
        if let Some(val) = entry.strip_prefix(b"APPIMAGE=") {
            let s = String::from_utf8_lossy(val).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        } else if let Some(val) = entry.strip_prefix(b"ARGV0=") {
            let s = String::from_utf8_lossy(val).trim().to_string();
            if !s.is_empty() {
                argv0 = Some(s);
            }
        } else if let Some(val) = entry.strip_prefix(b"OWD=") {
            let s = String::from_utf8_lossy(val).trim().to_string();
            if !s.is_empty() {
                owd = Some(s);
            }
        }
    }

    if let Some(a0) = argv0 {
        if a0.starts_with('/') && a0.to_lowercase().ends_with(".appimage") {
            return Some(a0);
        }
        if let Some(dir) = owd {
            let joined = format!(
                "{}/{}",
                dir.trim_end_matches('/'),
                a0.trim_start_matches("./")
            );
            if joined.to_lowercase().ends_with(".appimage") && fs::metadata(&joined).is_ok() {
                return Some(joined);
            }
        }
    }

    None
}

/// Найти FUSE-демон AppImage в `/proc`, который держит открытым файл/каталог
/// внутри `mount_dir` или сам `.AppImage` файл, и вернуть его путь из `cmdline`.
fn find_appimage_fuse_daemon(mount_dir: &str) -> Option<String> {
    let proc_dir = fs::read_dir("/proc").ok()?;

    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        if !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(cand_pid) = pid_str.parse::<u32>() else {
            continue;
        };

        let Ok(cmd_bytes) = fs::read(format!("/proc/{cand_pid}/cmdline")) else {
            continue;
        };
        let Some(first_arg) = cmd_bytes.split(|&b| b == 0).next() else {
            continue;
        };
        let cmd_path = String::from_utf8_lossy(first_arg).trim().to_string();
        if cmd_path.is_empty()
            || cmd_path.starts_with("/tmp/.mount_")
            || !cmd_path.to_lowercase().ends_with(".appimage")
        {
            continue;
        }

        if let Ok(fds) = fs::read_dir(format!("/proc/{cand_pid}/fd")) {
            for fd in fds.flatten() {
                if let Ok(target) = fs::read_link(fd.path()) {
                    let t = target.to_string_lossy();
                    if t.starts_with(mount_dir) || t == cmd_path {
                        return Some(cmd_path);
                    }
                }
            }
        }

        if let Some(stem) = std::path::Path::new(&cmd_path)
            .file_stem()
            .and_then(|s| s.to_str())
        {
            let short_prefix: String = stem.chars().take(6).collect();
            if !short_prefix.is_empty()
                && mount_dir.starts_with(&format!("/tmp/.mount_{short_prefix}"))
            {
                return Some(cmd_path);
            }
        }
    }

    None
}

fn wine_exe_from_maps(pid: u32) -> Option<String> {
    let maps_path = format!("/proc/{pid}/maps");
    let mut f = fs::File::open(&maps_path).ok()?;
    let mut content = String::new();
    f.read_to_string(&mut content).ok()?;

    let mut best: Option<(u64, String)> = None;

    for line in content.lines() {
        let mut it = line.split_whitespace();
        let range = it.next()?;
        let _perms = it.next();
        let _offset = it.next();
        let _dev = it.next();
        let _inode = it.next();
        let path = match it.next() {
            Some(p) => p,
            None => continue,
        };

        if !path.to_lowercase().ends_with(".exe") {
            continue;
        }

        let mut parts = range.split('-');
        let a = parts.next().and_then(|s| u64::from_str_radix(s, 16).ok());
        let b = parts.next().and_then(|s| u64::from_str_radix(s, 16).ok());
        if let (Some(a), Some(b)) = (a, b) {
            let size = b.saturating_sub(a);
            if best.as_ref().map(|(s, _)| size > *s).unwrap_or(true) {
                best = Some((size, path.to_string()));
            }
        }
    }

    best.map(|(_, p)| p)
}
