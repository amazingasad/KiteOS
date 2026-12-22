//! KiteFS: the KiteOS filesystem.
//!   * `KFS1` image  — read-only, flat archive of path → bytes (system partition; also the format
//!                     of the writable overlay that is persisted through the HAL).
//!   * `Vfs`         — union of the read-only system image and a writable in-memory overlay
//!                     (/data, /media, /cache) that is flushed to HAL storage.
//! Layout of a KFS1 blob (all integers little-endian):
//!   "KFS1" | u32 count | count × { u16 path_len, path, u32 size, u32 crc32 } | data blobs in order
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let m = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & m);
        }
    }
    !crc
}

pub struct KfsBuilder {
    entries: Vec<(String, Vec<u8>)>,
}
impl KfsBuilder {
    pub fn new() -> Self {
        KfsBuilder { entries: Vec::new() }
    }
    pub fn add(&mut self, path: &str, data: Vec<u8>) {
        self.entries.push((normalize(path), data));
    }
    pub fn build(mut self) -> Vec<u8> {
        self.entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = Vec::new();
        out.extend_from_slice(b"KFS1");
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for (p, d) in &self.entries {
            out.extend_from_slice(&(p.len() as u16).to_le_bytes());
            out.extend_from_slice(p.as_bytes());
            out.extend_from_slice(&(d.len() as u32).to_le_bytes());
            out.extend_from_slice(&crc32(d).to_le_bytes());
        }
        for (_, d) in &self.entries {
            out.extend_from_slice(d);
        }
        out
    }
}

/// Parsed read-only view over a KFS1 blob.
pub struct KfsImage {
    data: Vec<u8>,
    index: BTreeMap<String, (usize, usize, u32)>,
}

impl KfsImage {
    pub fn empty() -> KfsImage {
        KfsImage { data: Vec::new(), index: BTreeMap::new() }
    }
    pub fn parse(data: Vec<u8>) -> Result<KfsImage, String> {
        if data.len() < 8 || &data[0..4] != b"KFS1" {
            return Err("not a KFS1 image".to_string());
        }
        let count = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
        let mut pos = 8usize;
        let mut metas = Vec::with_capacity(count);
        for _ in 0..count {
            if pos + 2 > data.len() {
                return Err("truncated KFS1 index".to_string());
            }
            let pl = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
            pos += 2;
            if pos + pl + 8 > data.len() {
                return Err("truncated KFS1 index".to_string());
            }
            let path = core::str::from_utf8(&data[pos..pos + pl]).map_err(|_| "bad path".to_string())?.to_string();
            pos += pl;
            let size = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
            let crc = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]);
            pos += 8;
            metas.push((path, size, crc));
        }
        let mut index = BTreeMap::new();
        let mut off = pos;
        for (p, size, crc) in metas {
            if off + size > data.len() {
                return Err("truncated KFS1 data".to_string());
            }
            index.insert(p, (off, size, crc));
            off += size;
        }
        Ok(KfsImage { data, index })
    }
    pub fn verify(&self) -> Result<(), String> {
        for (p, (o, s, c)) in &self.index {
            if crc32(&self.data[*o..*o + *s]) != *c {
                return Err(alloc::format!("CRC mismatch: {}", p));
            }
        }
        Ok(())
    }
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.index.get(path).map(|(o, s, _)| &self.data[*o..*o + *s])
    }
    pub fn paths(&self) -> impl Iterator<Item = &String> {
        self.index.keys()
    }
    pub fn len(&self) -> usize {
        self.index.len()
    }
}

pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut out = String::from("/");
    out.push_str(&parts.join("/"));
    out
}

pub struct Vfs {
    system: KfsImage,
    overlay: BTreeMap<String, Vec<u8>>,
    deleted: BTreeSet<String>,
    pub dirty: bool,
    pub quota: usize,
    used: usize,
}

impl Vfs {
    pub fn new(system: KfsImage) -> Vfs {
        Vfs { system, overlay: BTreeMap::new(), deleted: BTreeSet::new(), dirty: false, quota: 64 * 1024 * 1024, used: 0 }
    }
    pub fn system(&self) -> &KfsImage {
        &self.system
    }
    pub fn load_overlay(&mut self, blob: &[u8]) -> Result<usize, String> {
        let img = KfsImage::parse(blob.to_vec())?;
        let mut n = 0;
        for p in img.paths() {
            if let Some(d) = img.get(p) {
                if p.starts_with("/.deleted/") {
                    self.deleted.insert(p[9..].to_string());
                } else {
                    self.used += d.len();
                    self.overlay.insert(p.clone(), d.to_vec());
                    n += 1;
                }
            }
        }
        Ok(n)
    }
    pub fn save_overlay(&self) -> Vec<u8> {
        let mut b = KfsBuilder::new();
        for (p, d) in &self.overlay {
            b.add(p, d.clone());
        }
        for p in &self.deleted {
            let mut k = String::from("/.deleted");
            k.push_str(p);
            b.add(&k, Vec::new());
        }
        b.build()
    }
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let p = normalize(path);
        if self.deleted.contains(&p) {
            return None;
        }
        if let Some(d) = self.overlay.get(&p) {
            return Some(d.clone());
        }
        self.system.get(&p).map(|d| d.to_vec())
    }
    pub fn read_string(&self, path: &str) -> Option<String> {
        self.read(path).and_then(|d| String::from_utf8(d).ok())
    }
    pub fn size(&self, path: &str) -> Option<usize> {
        let p = normalize(path);
        if self.deleted.contains(&p) {
            return None;
        }
        if let Some(d) = self.overlay.get(&p) {
            return Some(d.len());
        }
        self.system.get(&p).map(|d| d.len())
    }
    pub fn exists(&self, path: &str) -> bool {
        self.size(path).is_some()
    }
    pub fn write(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let p = normalize(path);
        if p.starts_with("/system") || p.starts_with("/apps") || p.starts_with("/boot") {
            return Err("read-only filesystem".to_string());
        }
        let old = self.overlay.get(&p).map(|d| d.len()).unwrap_or(0);
        if self.used - old + data.len() > self.quota {
            return Err("storage full".to_string());
        }
        self.used = self.used - old + data.len();
        self.deleted.remove(&p);
        self.overlay.insert(p, data.to_vec());
        self.dirty = true;
        Ok(())
    }
    pub fn remove(&mut self, path: &str) -> bool {
        let p = normalize(path);
        if p.starts_with("/system") || p.starts_with("/apps") {
            return false;
        }
        let had = self.exists(&p);
        if let Some(d) = self.overlay.remove(&p) {
            self.used -= d.len();
        }
        if self.system.get(&p).is_some() {
            self.deleted.insert(p);
        }
        self.dirty = true;
        had
    }
    /// Immediate children (files and sub-directories) of `dir`.
    pub fn list(&self, dir: &str) -> Vec<String> {
        let mut d = normalize(dir);
        if !d.ends_with('/') {
            d.push('/');
        }
        let mut set = BTreeSet::new();
        let mut visit = |p: &String| {
            if let Some(rest) = p.strip_prefix(d.as_str()) {
                if rest.is_empty() || self.deleted.contains(p) {
                    return;
                }
                if rest == ".keep" {
                    return;
                }
                match rest.find('/') {
                    Some(i) => {
                        set.insert(alloc::format!("{}/", &rest[..i]));
                    }
                    None => {
                        set.insert(rest.to_string());
                    }
                }
            }
        };
        for p in self.system.paths() {
            visit(p);
        }
        for p in self.overlay.keys() {
            visit(p);
        }
        set.into_iter().collect()
    }

    pub fn used(&self) -> usize {
        self.used
    }
    /// True when `dir` has at least one live file below it (an empty folder holds a `.keep` marker).
    pub fn is_dir(&self, dir: &str) -> bool {
        let mut d = normalize(dir);
        if d != "/" {
            d.push('/');
        }
        let live = |p: &String| p.starts_with(d.as_str()) && !self.deleted.contains(p);
        self.overlay.keys().any(|p| live(p)) || self.system.paths().any(|p| live(p))
    }
    /// All live files below `dir` (recursive, full paths, including `.keep` markers).
    pub fn walk(&self, dir: &str) -> Vec<String> {
        let mut d = normalize(dir);
        if d != "/" {
            d.push('/');
        }
        let mut set = BTreeSet::new();
        for p in self.system.paths() {
            if p.starts_with(d.as_str()) && !self.deleted.contains(p) {
                set.insert(p.clone());
            }
        }
        for p in self.overlay.keys() {
            if p.starts_with(d.as_str()) && !self.deleted.contains(p) {
                set.insert(p.clone());
            }
        }
        set.into_iter().collect()
    }
    pub fn mkdir(&mut self, dir: &str) -> Result<(), String> {
        if self.is_dir(dir) {
            return Ok(());
        }
        if self.exists(dir) {
            return Err("a file with that name exists".to_string());
        }
        let mut p = normalize(dir);
        p.push_str("/.keep");
        self.write(&p, &[])
    }
    /// Remove a file or a whole folder. Returns the number of files removed.
    pub fn remove_tree(&mut self, path: &str) -> usize {
        let p = normalize(path);
        if self.exists(&p) {
            return self.remove(&p) as usize;
        }
        let mut n = 0;
        for f in self.walk(&p) {
            if self.remove(&f) {
                n += 1;
            }
        }
        n
    }
    /// Copy a file or folder tree. Fails (leaving no partial copy) when the destination exists or space runs out.
    pub fn copy_tree(&mut self, src: &str, dst: &str) -> Result<usize, String> {
        let (s, d) = (normalize(src), normalize(dst));
        if d == s || d.starts_with(&alloc::format!("{}/", s)) {
            return Err("cannot copy a folder into itself".to_string());
        }
        if self.exists(&d) || self.is_dir(&d) {
            return Err("destination already exists".to_string());
        }
        let mut jobs: Vec<(String, Vec<u8>)> = Vec::new();
        if self.exists(&s) {
            jobs.push((d.clone(), self.read(&s).unwrap_or_default()));
        } else if self.is_dir(&s) {
            for f in self.walk(&s) {
                let rel = &f[s.len()..];
                jobs.push((alloc::format!("{}{}", d, rel), self.read(&f).unwrap_or_default()));
            }
        } else {
            return Err("source not found".to_string());
        }
        let need: usize = jobs.iter().map(|j| j.1.len()).sum();
        if self.used + need > self.quota {
            return Err("storage full".to_string());
        }
        let mut done: Vec<String> = Vec::new();
        for (p, data) in jobs.iter() {
            if let Err(e) = self.write(p, data) {
                for q in done {
                    self.remove(&q);
                }
                return Err(e);
            }
            done.push(p.clone());
        }
        Ok(done.len())
    }
    pub fn move_tree(&mut self, src: &str, dst: &str) -> Result<usize, String> {
        let s = normalize(src);
        if s.starts_with("/system") || s.starts_with("/apps") {
            return Err("read-only location".to_string());
        }
        let n = self.copy_tree(&s, dst)?;
        self.remove_tree(&s);
        Ok(n)
    }
}
