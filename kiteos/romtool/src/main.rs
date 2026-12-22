//! romtool: builds KiteOS release artifacts (std, no external crates).
//!
//!   romtool kfs      --apps DIR --assets DIR --out system.kfs
//!   romtool rom      --version V --kfs system.kfs [--kernel Image] [--template DIR] --out kiteos-V.zip
//!   romtool magisk   --version V --kfs system.kfs [--bootimg boot.img] --out kiteos-magisk-V.zip
//!   romtool bootimg  --kernel Image --out boot.img [--cmdline "..."]
//!   romtool inspect  FILE.zip
//!   romtool verify   FILE.zip
mod sha256;
mod zipw;
mod assets;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}
fn need(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("missing {}", name))
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out)?;
        } else {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, p));
        }
    }
    Ok(())
}

fn build_kfs(apps: &str, assets_dir: &str, store_dir: &str) -> Result<Vec<u8>, String> {
    let mut b = kite_core::fs::KfsBuilder::new();
    let mut n = 0;
    let mut files = Vec::new();
    walk(Path::new(apps), Path::new(apps), &mut files).map_err(|e| format!("apps dir: {}", e))?;
    for (rel, p) in files {
        let data = fs::read(&p).map_err(|e| e.to_string())?;
        if rel.ends_with("manifest.json") {
            let t = String::from_utf8_lossy(&data).to_string();
            kite_core::runtime::Manifest::parse(&t).map_err(|e| format!("{}: {}", rel, e))?;
        }
        b.add(&format!("/apps/{}", rel), data);
        n += 1;
    }
    // committed demo assets (JPEG photos with EXIF etc.) -> /media/...
    if Path::new(assets_dir).exists() {
        let mut files = Vec::new();
        walk(Path::new(assets_dir), Path::new(assets_dir), &mut files).map_err(|e| e.to_string())?;
        for (rel, p) in files {
            b.add(&format!("/media/{}", rel), fs::read(&p).map_err(|e| e.to_string())?);
            n += 1;
        }
    }
    // app store: sample catalog + packaged apps (.kapp = ZIP of a package folder), validated at build time
    let store = Path::new(store_dir);
    if store.join("catalog.json").exists() {
        let cat = fs::read(store.join("catalog.json")).map_err(|e| e.to_string())?;
        let cat_text = String::from_utf8_lossy(&cat).to_string();
        b.add("/store/catalog.json", cat);
        n += 1;
        let mut ids: Vec<_> = fs::read_dir(store.join("packages")).map_err(|e| format!("store packages: {}", e))?.flatten().collect();
        ids.sort_by_key(|e| e.file_name());
        for e in ids {
            if !e.path().is_dir() {
                continue;
            }
            let id = e.file_name().to_string_lossy().to_string();
            let mut fl = Vec::new();
            walk(&e.path(), &e.path(), &mut fl).map_err(|e| e.to_string())?;
            let mut entries = Vec::new();
            for (rel, p) in fl {
                entries.push((rel, fs::read(&p).map_err(|e| e.to_string())?));
            }
            let zip = kite_core::pkg::zip_write(&entries);
            let pkg = kite_core::pkg::parse_package(&zip).map_err(|e| format!("store package {}: {}", id, e))?;
            if pkg.manifest.id != id {
                return Err(format!("store package folder '{}' has manifest id '{}'", id, pkg.manifest.id));
            }
            let want = format!("\"version\": \"{}\"", pkg.manifest.version);
            if !cat_text.contains(&want) {
                return Err(format!("catalog.json does not list {} version {}", id, pkg.manifest.version));
            }
            b.add(&format!("/store/pkg/{}.kapp", id), zip);
            n += 1;
        }
    }
    // generated assets
    for (path, data) in assets::generate() {
        b.add(&path, data);
        n += 1;
    }
    b.add("/system/version", format!("KiteOS {}\n", kite_core::OS_VERSION).into_bytes());
    b.add("/system/hosts", b"# static hosts\n".to_vec());
    eprintln!("kfs: {} files", n + 2);
    Ok(b.build())
}

const UPDATE_BINARY: &str = include_str!("../templates/update-binary.sh");
const UPDATER_SCRIPT: &str = "# KiteOS flashable ZIP. The work is done by update-binary (shell).\n";
const MAGISK_UPDATE_BINARY: &str = "#!/sbin/sh\n#################\n# Magisk module installer stub: sources Magisk's util_functions and runs customize.sh\n#################\numask 022\nOUTFD=$2\nZIPFILE=$3\nif [ -f /data/adb/magisk/util_functions.sh ]; then . /data/adb/magisk/util_functions.sh; else echo 'Magisk not found'; exit 1; fi\ninstall_module\nexit 0\n";
const MAGISK_CUSTOMIZE: &str = include_str!("../templates/magisk-customize.sh");
const MAGISK_SERVICE: &str = "#!/system/bin/sh\n# KiteOS payload sentinel (runs at late_start)\nMODDIR=${0%/*}\nmkdir -p /data/adb/kiteos\n[ -f \"$MODDIR/payload/system.kfs\" ] && cp -n \"$MODDIR/payload/system.kfs\" /data/adb/kiteos/system.kfs\nchmod 644 /data/adb/kiteos/system.kfs 2>/dev/null\nexit 0\n";
const MAGISK_FLASH: &str = include_str!("../templates/kiteos-flash-boot.sh");

fn rom_json(version: &str, kfs: &[u8], kernel: Option<&[u8]>, boot: Option<&[u8]>, kind: &str) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("  \"name\": \"KiteOS\",\n  \"kind\": \"{}\",\n  \"version\": \"{}\",\n  \"arch\": \"aarch64\",\n  \"format\": 1,\n", kind, version));
    s.push_str(&format!("  \"system\": {{\"path\": \"kiteos/system.kfs\", \"size\": {}, \"sha256\": \"{}\", \"crc32\": \"{:08x}\"}},\n", kfs.len(), sha256::hex(kfs), kite_core::fs::crc32(kfs)));
    match kernel {
        Some(k) => s.push_str(&format!("  \"kernel\": {{\"path\": \"kiteos/kernel.img\", \"size\": {}, \"sha256\": \"{}\"}},\n", k.len(), sha256::hex(k))),
        None => s.push_str("  \"kernel\": null,\n"),
    }
    match boot {
        Some(k) => s.push_str(&format!("  \"bootimg\": {{\"path\": \"kiteos/boot.img\", \"size\": {}, \"sha256\": \"{}\"}},\n", k.len(), sha256::hex(k))),
        None => s.push_str("  \"bootimg\": null,\n"),
    }
    s.push_str("  \"min_runner\": \"1.0\",\n  \"display\": {\"width\": 720, \"height\": 720, \"layout\": \"passport\"}\n}\n");
    s
}

fn make_bootimg(kernel: &[u8], cmdline: &str) -> Vec<u8> {
    // Android boot image header v0 (page size 4096). Only the container format is used; no Android code inside.
    let page = 4096usize;
    let mut h = vec![0u8; page];
    h[0..8].copy_from_slice(b"ANDROID!");
    let put = |h: &mut Vec<u8>, off: usize, v: u32| h[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut h, 8, kernel.len() as u32);
    put(&mut h, 12, 0x0008_0000); // kernel load addr
    put(&mut h, 16, 0); // ramdisk size
    put(&mut h, 20, 0x0100_0000);
    put(&mut h, 24, 0); // second
    put(&mut h, 28, 0);
    put(&mut h, 32, 0x0000_0100); // tags
    put(&mut h, 36, page as u32);
    put(&mut h, 40, 0); // header version 0
    put(&mut h, 44, 0);
    let name = b"kiteos";
    h[48..48 + name.len()].copy_from_slice(name);
    let c = cmdline.as_bytes();
    let n = c.len().min(511);
    h[64..64 + n].copy_from_slice(&c[..n]);
    // id (sha1 normally) - fill with first 20 bytes of sha256 of kernel
    let id = sha256::digest(kernel);
    h[576..596].copy_from_slice(&id[..20]);
    let mut out = h;
    out.extend_from_slice(kernel);
    while out.len() % page != 0 {
        out.push(0);
    }
    out
}

fn cmd_rom(args: &[String]) -> Result<(), String> {
    let version = need(args, "--version")?;
    let kfs = fs::read(need(args, "--kfs")?).map_err(|e| e.to_string())?;
    let kernel = match arg(args, "--kernel") {
        Some(p) => Some(fs::read(&p).map_err(|e| format!("kernel {}: {}", p, e))?),
        None => None,
    };
    let out = need(args, "--out")?;
    let cmdline = arg(args, "--cmdline").unwrap_or_else(|| "console=ttyAMA0 kiteos.system=kfs".to_string());
    let boot = kernel.as_ref().map(|k| make_bootimg(k, &cmdline));
    let kind = if kernel.is_some() { "full" } else { "userland" };
    let mut z = zipw::Zip::new();
    z.add("META-INF/com/google/android/update-binary", UPDATE_BINARY.as_bytes(), true);
    z.add("META-INF/com/google/android/updater-script", UPDATER_SCRIPT.as_bytes(), false);
    z.add("kiteos/rom.json", rom_json(&version, &kfs, kernel.as_deref(), boot.as_deref(), kind).as_bytes(), false);
    z.add("kiteos/system.kfs", &kfs, false);
    if let Some(k) = &kernel {
        z.add("kiteos/kernel.img", k, false);
    }
    if let Some(b) = &boot {
        z.add("kiteos/boot.img", b, false);
    }
    z.add("kiteos/boot.cfg", b"# KiteOS boot configuration (read by the installer)\nBOOT_PARTITION=auto\nDATA_DIR=/data/kiteos\nKERNEL_CMDLINE=console=ttyAMA0 kiteos.system=kfs\n", false);
    let mut sums = String::new();
    for (name, data) in z.files() {
        if name.starts_with("kiteos/") && name != "kiteos/SHA256SUMS" {
            sums.push_str(&format!("{}  {}\n", sha256::hex(data), &name["kiteos/".len()..]));
        }
    }
    z.add("kiteos/SHA256SUMS", sums.as_bytes(), false);
    fs::write(&out, z.finish()).map_err(|e| e.to_string())?;
    eprintln!("wrote {} ({} ROM)", out, kind);
    Ok(())
}

fn cmd_magisk(args: &[String]) -> Result<(), String> {
    let version = need(args, "--version")?;
    let kfs = fs::read(need(args, "--kfs")?).map_err(|e| e.to_string())?;
    let out = need(args, "--out")?;
    let boot = match arg(args, "--bootimg") {
        Some(p) => Some(fs::read(&p).map_err(|e| e.to_string())?),
        None => None,
    };
    let code = version.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
    let prop = format!("id=kiteos\nname=KiteOS payload\nversion=v{}\nversionCode={}\nauthor=KiteOS\ndescription=Installs the KiteOS system image to /data/adb/kiteos for KiteRunner and the flash helper.\n", version, if code.is_empty() { "1".into() } else { code });
    let mut z = zipw::Zip::new();
    z.add("META-INF/com/google/android/update-binary", MAGISK_UPDATE_BINARY.as_bytes(), true);
    z.add("META-INF/com/google/android/updater-script", b"#MAGISK\n", false);
    z.add("module.prop", prop.as_bytes(), false);
    z.add("customize.sh", MAGISK_CUSTOMIZE.as_bytes(), true);
    z.add("service.sh", MAGISK_SERVICE.as_bytes(), true);
    z.add("payload/system.kfs", &kfs, false);
    z.add("payload/SHA256", format!("{}  system.kfs\n", sha256::hex(&kfs)).as_bytes(), false);
    if let Some(b) = &boot {
        z.add("payload/boot.img", b, false);
    }
    z.add("system/bin/kiteos-flash-boot", MAGISK_FLASH.as_bytes(), true);
    fs::write(&out, z.finish()).map_err(|e| e.to_string())?;
    eprintln!("wrote {} (Magisk module)", out);
    Ok(())
}

fn cmd_inspect(path: &str, verify: bool) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let files = zipw::read(&data)?;
    let map: BTreeMap<String, Vec<u8>> = files.into_iter().collect();
    for (n, d) in &map {
        println!("{:>10}  {}", d.len(), n);
    }
    if verify {
        let j = map.get("kiteos/rom.json").ok_or("no kiteos/rom.json")?;
        let sys = map.get("kiteos/system.kfs").ok_or("no kiteos/system.kfs")?;
        let want = String::from_utf8_lossy(j).to_string();
        let h = sha256::hex(sys);
        if !want.contains(&h) {
            return Err("system.kfs sha256 does not match rom.json".into());
        }
        kite_core::fs::KfsImage::parse(sys.clone()).and_then(|i| i.verify())?;
        println!("OK: rom.json consistent, system.kfs verified");
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_default();
    let r = match cmd.as_str() {
        "kfs" => build_kfs(&arg(&args, "--apps").unwrap_or("kiteos/apps".into()), &arg(&args, "--assets").unwrap_or("rom/assets".into()), &arg(&args, "--store").unwrap_or("kiteos/store".into()))
            .and_then(|d| fs::write(need(&args, "--out")?, d).map_err(|e| e.to_string())),
        "rom" => cmd_rom(&args),
        "magisk" => cmd_magisk(&args),
        "bootimg" => (|| {
            let k = fs::read(need(&args, "--kernel")?).map_err(|e| e.to_string())?;
            fs::write(need(&args, "--out")?, make_bootimg(&k, &arg(&args, "--cmdline").unwrap_or_default())).map_err(|e| e.to_string())
        })(),
        "inspect" => cmd_inspect(args.get(1).map(|s| s.as_str()).unwrap_or(""), false),
        "verify" => cmd_inspect(args.get(1).map(|s| s.as_str()).unwrap_or(""), true),
        _ => Err("usage: romtool <kfs|rom|magisk|bootimg|inspect|verify> ...".into()),
    };
    if let Err(e) = r {
        eprintln!("romtool: {}", e);
        std::process::exit(1);
    }
}
