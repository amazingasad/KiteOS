//! Minimal ZIP writer/reader (stored entries only), written from scratch.
use kite_core::fs::crc32;

pub struct Zip {
    files: Vec<(String, Vec<u8>, bool)>,
}
impl Zip {
    pub fn new() -> Zip {
        Zip { files: Vec::new() }
    }
    pub fn add(&mut self, name: &str, data: &[u8], exec: bool) {
        self.files.push((name.to_string(), data.to_vec(), exec));
    }
    pub fn files(&self) -> impl Iterator<Item = (&String, &Vec<u8>)> {
        self.files.iter().map(|(n, d, _)| (n, d))
    }
    pub fn finish(self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        let (dos_time, dos_date) = (0u16, (46u16 << 9) | (1 << 5) | 1); // fixed timestamp: reproducible builds
        for (name, data, exec) in &self.files {
            let off = out.len() as u32;
            let crc = crc32(data);
            out.extend_from_slice(&0x04034b50u32.to_le_bytes());
            out.extend_from_slice(&10u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // stored
            out.extend_from_slice(&dos_time.to_le_bytes());
            out.extend_from_slice(&dos_date.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(&0x02014b50u32.to_le_bytes());
            central.extend_from_slice(&0x031Eu16.to_le_bytes()); // made by unix, v3.0
            central.extend_from_slice(&10u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&dos_time.to_le_bytes());
            central.extend_from_slice(&dos_date.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            let mode: u32 = if *exec { 0o100755 } else { 0o100644 };
            central.extend_from_slice(&(mode << 16).to_le_bytes());
            central.extend_from_slice(&off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        let cd_len = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x06054b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

pub fn read(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16at = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]) as usize;
    let u32at = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
    if data.len() < 22 {
        return Err("not a zip".into());
    }
    let mut eocd = None;
    let mut i = data.len() - 22;
    loop {
        if u32at(i) == 0x06054b50 {
            eocd = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let e = eocd.ok_or("no end-of-central-directory")?;
    let n = u16at(e + 10);
    let mut p = u32at(e + 16);
    let mut out = Vec::new();
    for _ in 0..n {
        if u32at(p) != 0x02014b50 {
            return Err("bad central directory".into());
        }
        let method = u16at(p + 10);
        let crc = u32at(p + 16) as u32;
        let size = u32at(p + 20); // compressed size
        let nl = u16at(p + 28);
        let el = u16at(p + 30);
        let cl = u16at(p + 32);
        let lho = u32at(p + 42);
        let name = String::from_utf8_lossy(&data[p + 46..p + 46 + nl]).to_string();
        if method != 0 && method != 8 {
            return Err(format!("{}: unsupported ZIP compression method {}", name, method));
        }
        let lnl = u16at(lho + 26);
        let lel = u16at(lho + 28);
        let start = lho + 30 + lnl + lel;
        let raw = data.get(start..start + size).ok_or("truncated entry")?;
        let body = if method == 8 {
            // re-compressed copies (e.g. a GitHub Actions artifact download) use DEFLATE
            kite_core::image::inflate_raw(raw).map_err(|e| format!("{}: {}", name, e))?
        } else {
            raw.to_vec()
        };
        if crc32(&body) != crc {
            return Err(format!("{}: crc mismatch", name));
        }
        out.push((name, body));
        p += 46 + nl + el + cl;
    }
    Ok(out)
}
