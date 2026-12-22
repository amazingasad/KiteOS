//! Application packages (`.kapp`): a ZIP archive with `manifest.json` + the entry script + assets.
//! This module reads the ZIP, validates the manifest and files, and installs/uninstalls transactionally
//! into `/data/.apps/<id>/` (with rollback when anything fails half-way).
use crate::fs::{crc32, Vfs};
use crate::image::inflate_raw;
use crate::runtime::Manifest;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const USER_APPS: &str = "/data/.apps";
pub const MAX_FILES: usize = 300;
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Permissions an app may request, with the text shown to the user before install.
pub const PERMISSIONS: [(&str, &str); 9] = [
    ("net", "Use the network"),
    ("web", "Show web pages"),
    ("fs", "Read and write your files"),
    ("audio", "Play sound"),
    ("media", "Access photos, music and video"),
    ("settings", "Change system settings"),
    ("power", "Lock, restart and power off"),
    ("background", "Keep running in the background"),
    ("install", "Install and remove apps"),
];

pub fn perm_label(p: &str) -> Option<&'static str> {
    PERMISSIONS.iter().find(|x| x.0 == p).map(|x| x.1)
}

fn u16at(d: &[u8], p: usize) -> Option<usize> {
    d.get(p..p + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn u32at(d: &[u8], p: usize) -> Option<usize> {
    d.get(p..p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Read a ZIP (stored or deflated entries). Directory entries are skipped; every entry is CRC-checked.
pub fn zip_read(d: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if d.len() < 22 {
        return Err("not a package (too small)".to_string());
    }
    let mut eocd = None;
    let lo = d.len().saturating_sub(22 + 65535);
    let mut i = d.len() - 22;
    loop {
        if d[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
            eocd = Some(i);
            break;
        }
        if i == lo {
            break;
        }
        i -= 1;
    }
    let e = eocd.ok_or("not a package (no ZIP directory)")?;
    let n = u16at(d, e + 10).ok_or("bad ZIP")?;
    let mut p = u32at(d, e + 16).ok_or("bad ZIP")?;
    if n > MAX_FILES + 50 {
        return Err("package has too many files".to_string());
    }
    let mut out = Vec::new();
    for _ in 0..n {
        if d.get(p..p + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err("corrupt ZIP directory".to_string());
        }
        let method = u16at(d, p + 10).ok_or("bad ZIP")?;
        let crc = u32at(d, p + 16).ok_or("bad ZIP")? as u32;
        let csize = u32at(d, p + 20).ok_or("bad ZIP")?;
        let usize_ = u32at(d, p + 24).ok_or("bad ZIP")?;
        let nl = u16at(d, p + 28).ok_or("bad ZIP")?;
        let el = u16at(d, p + 30).ok_or("bad ZIP")?;
        let cl = u16at(d, p + 32).ok_or("bad ZIP")?;
        let lho = u32at(d, p + 42).ok_or("bad ZIP")?;
        let name = String::from_utf8_lossy(d.get(p + 46..p + 46 + nl).ok_or("bad ZIP")?).to_string();
        p += 46 + nl + el + cl;
        if name.ends_with('/') {
            continue;
        }
        if usize_ > MAX_BYTES {
            return Err(format!("{} is too large", name));
        }
        if d.get(lho..lho + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            return Err("corrupt ZIP entry".to_string());
        }
        let lnl = u16at(d, lho + 26).ok_or("bad ZIP")?;
        let lel = u16at(d, lho + 28).ok_or("bad ZIP")?;
        let start = lho + 30 + lnl + lel;
        let raw = d.get(start..start + csize).ok_or("truncated package")?;
        let data = match method {
            0 => raw.to_vec(),
            8 => inflate_raw(raw).map_err(|e| format!("cannot unpack {}: {}", name, e))?,
            m => return Err(format!("unsupported compression method {}", m)),
        };
        if data.len() != usize_ || crc32(&data) != crc {
            return Err(format!("{} is damaged (checksum mismatch)", name));
        }
        out.push((name, data));
    }
    Ok(out)
}

pub struct Package {
    pub manifest: Manifest,
    pub files: Vec<(String, Vec<u8>)>,
    pub bytes: usize,
}

fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains("..")
        && !p.contains('\\')
        && !p.contains("//")
        && p.chars().all(|c| c.is_ascii_alphanumeric() || "._-/ ".contains(c))
        && !p.ends_with(".keep")
}

/// Parse and fully validate a package. Errors are user-presentable sentences.
pub fn parse_package(data: &[u8]) -> Result<Package, String> {
    let mut files = zip_read(data)?;
    // tolerate a single wrapping folder
    if !files.iter().any(|f| f.0 == "manifest.json") {
        let first = files.first().map(|f| f.0.split('/').next().unwrap_or("").to_string()).unwrap_or_default();
        if !first.is_empty() && files.iter().all(|f| f.0.starts_with(&format!("{}/", first))) && files.iter().any(|f| f.0 == format!("{}/manifest.json", first)) {
            let cut = first.len() + 1;
            for f in files.iter_mut() {
                f.0 = f.0[cut..].to_string();
            }
        }
    }
    if files.len() > MAX_FILES {
        return Err(format!("package has {} files (limit {})", files.len(), MAX_FILES));
    }
    for f in &files {
        if !safe_path(&f.0) {
            return Err(format!("unsafe file name in package: {}", f.0));
        }
    }
    let mj = files.iter().find(|f| f.0 == "manifest.json").ok_or("package has no manifest.json")?;
    let text = String::from_utf8(mj.1.clone()).map_err(|_| "manifest.json is not UTF-8 text".to_string())?;
    let manifest = Manifest::parse(&text).map_err(|e| e.replace("manifest: ", "manifest.json: "))?;
    if manifest.id == "apps" || manifest.id.starts_with('.') {
        return Err(format!("app id '{}' is reserved", manifest.id));
    }
    for p in &manifest.perms {
        if perm_label(p).is_none() {
            return Err(format!("unknown permission '{}'", p));
        }
    }
    let entry = files.iter().find(|f| f.0 == manifest.entry).ok_or_else(|| format!("entry script '{}' is missing", manifest.entry))?;
    let src = core::str::from_utf8(&entry.1).map_err(|_| "entry script is not UTF-8 text".to_string())?;
    crate::script::parser::parse_program(src).map_err(|e| format!("{} does not parse: {}", manifest.entry, e))?;
    let bytes = files.iter().map(|f| f.1.len()).sum::<usize>();
    if bytes > MAX_BYTES {
        return Err("package is larger than 8 MiB when unpacked".to_string());
    }
    Ok(Package { manifest, files, bytes })
}

/// Compare dotted versions numerically: -1, 0, 1.
pub fn cmp_version(a: &str, b: &str) -> i32 {
    let pa: Vec<u32> = a.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let pb: Vec<u32> = b.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if x != y {
            return if x < y { -1 } else { 1 };
        }
    }
    0
}

pub struct Outcome {
    pub updated: bool,
    pub previous: Option<String>,
}

/// Install (or update) transactionally. `system_ids` are built-in apps that can never be replaced.
pub fn install(vfs: &mut Vfs, pkg: &Package, system_ids: &[String], allow_downgrade: bool) -> Result<Outcome, String> {
    let id = &pkg.manifest.id;
    if system_ids.iter().any(|s| s == id) {
        return Err(format!("'{}' is a built-in app and cannot be replaced", id));
    }
    let dir = format!("{}/{}", USER_APPS, id);
    let prev_manifest = vfs.read_string(&format!("{}/manifest.json", dir)).and_then(|t| Manifest::parse(&t).ok());
    if let Some(pm) = &prev_manifest {
        if !allow_downgrade && cmp_version(&pkg.manifest.version, &pm.version) < 0 {
            return Err(format!("version {} is older than the installed {}", pkg.manifest.version, pm.version));
        }
    }
    // snapshot for rollback
    let backup: Vec<(String, Vec<u8>)> = vfs.walk(&dir).into_iter().map(|p| { let d = vfs.read(&p).unwrap_or_default(); (p, d) }).collect();
    let old_bytes: usize = backup.iter().map(|b| b.1.len()).sum();
    if vfs.used() - old_bytes.min(vfs.used()) + pkg.bytes > vfs.quota {
        return Err("not enough storage space".to_string());
    }
    vfs.remove_tree(&dir);
    let mut written: Vec<String> = Vec::new();
    for (name, data) in &pkg.files {
        let p = format!("{}/{}", dir, name);
        if let Err(e) = vfs.write(&p, data) {
            for w in &written {
                vfs.remove(w);
            }
            for (bp, bd) in &backup {
                let _ = vfs.write(bp, bd);
            }
            return Err(format!("install failed ({}); previous version restored", e));
        }
        written.push(p);
    }
    Ok(Outcome { updated: prev_manifest.is_some(), previous: prev_manifest.map(|m| m.version) })
}

pub fn uninstall(vfs: &mut Vfs, id: &str, keep_data: bool) -> Result<(), String> {
    if id.is_empty() || id.contains('/') || id.contains("..") {
        return Err("bad app id".to_string());
    }
    let dir = format!("{}/{}", USER_APPS, id);
    if vfs.remove_tree(&dir) == 0 {
        return Err("that app is not installed (built-in apps cannot be removed)".to_string());
    }
    if !keep_data {
        vfs.remove_tree(&format!("/data/{}", id));
    }
    Ok(())
}

/// Build a ZIP (stored entries) from files; used by the ROM tool and tests to produce `.kapp` packages.
pub fn zip_write(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&off.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}
