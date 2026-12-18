//! macOS Recovery downloader — same protocol as OpenCorePkg's macrecovery.py.
//! Result: `<dest>/com.apple.recovery.boot/BaseSystem.dmg` + `.chunklist`,
//! verified chunk-by-chunk (SHA-256) against Apple's chunklist.

use crate::version;
use anyhow::{bail, Context, Result};
use rand::Rng;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const UA: &str = "InternetRecovery/1.0";
const HOST: &str = "osrecovery.apple.com";

#[derive(Debug, Clone, serde::Serialize)]
pub struct Progress {
    pub file: String,
    pub done: u64,
    pub total: u64,
    /// bytes per second (smoothed)
    pub speed: f64,
}

#[derive(Debug, Clone)]
pub struct ImageInfo {
    pub product: String,
    pub image_url: String,
    pub image_token: String,
    pub chunk_url: String,
    pub chunk_token: String,
}

fn hex_id(n: usize) -> String {
    let mut r = rand::thread_rng();
    (0..n).map(|_| char::from_digit(r.gen_range(0..16), 16).unwrap().to_ascii_uppercase()).collect()
}

fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder().user_agent(UA).timeout(std::time::Duration::from_secs(60)).connect_timeout(std::time::Duration::from_secs(20)).build()?)
}

/// Parse "AP: 041-..\nAU: http://..\n" into ImageInfo.
pub fn parse_info(body: &str) -> Result<ImageInfo> {
    let mut m = std::collections::HashMap::new();
    for line in body.lines() {
        if let Some((k, v)) = line.split_once(": ") { m.insert(k.trim().to_string(), v.trim().to_string()); }
    }
    let g = |k: &str| m.get(k).cloned().unwrap_or_default();
    let info = ImageInfo { product: g("AP"), image_url: g("AU"), image_token: g("AT"), chunk_url: g("CU"), chunk_token: g("CT") };
    if info.image_url.is_empty() || info.chunk_url.is_empty() || info.image_token.is_empty() || info.chunk_token.is_empty() { bail!("Apple serveri rasm manzilini bermadi"); }
    Ok(info)
}

pub fn image_info(macos: &str) -> Result<ImageInfo> {
    let v = version::by_version(macos).with_context(|| format!("macOS {} nomaʼlum", macos))?;
    let c = client()?;
    let r = c.get(format!("http://{}/", HOST)).header("Connection", "close").send().context("Apple recovery serveriga ulanib boʻlmadi")?;
    let session = r.headers().get_all("set-cookie").iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split("; "))
        .find(|c| c.starts_with("session="))
        .map(|s| s.to_string())
        .context("Apple sessiya bermadi")?;
    let body = format!("cid={}\nsn={}\nbid={}\nk={}\nfg={}\nos={}", hex_id(16), v.mlb, v.board_id, hex_id(64), hex_id(64), v.os);
    let r = c.post(format!("http://{}/InstallationPayload/RecoveryImage", HOST))
        .header("Connection", "close")
        .header("Cookie", session)
        .header("Content-Type", "text/plain")
        .body(body)
        .send()?
        .error_for_status()
        .context("Apple recovery soʻrovini rad etdi")?;
    parse_info(&r.text()?)
}

/// Stream `url` into `dest` with progress. Resumes nothing: a .part file is replaced on retry.
fn download(url: &str, token: &str, dest: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<()> {
    let c = client()?;
    let mut r = c.get(url).header("Connection", "close").header("Cookie", format!("AssetToken={}", token)).send()?.error_for_status()?;
    let total = r.content_length().unwrap_or(0);
    let name = dest.file_name().unwrap_or_default().to_string_lossy().to_string();
    let tmp = dest.with_extension("part");
    let mut f = fs::File::create(&tmp)?;
    let mut buf = vec![0u8; 1 << 20];
    let (mut done, mut speed) = (0u64, 0f64);
    let start = std::time::Instant::now();
    let mut last = std::time::Instant::now();
    let mut last_done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) { drop(f); let _ = fs::remove_file(&tmp); bail!("Bekor qilindi"); }
        let n = r.read(&mut buf)?;
        if n == 0 { break; }
        f.write_all(&buf[..n])?;
        done += n as u64;
        let dt = last.elapsed().as_secs_f64();
        if dt >= 0.25 {
            let inst = (done - last_done) as f64 / dt;
            speed = if speed == 0.0 { inst } else { speed * 0.7 + inst * 0.3 };
            last = std::time::Instant::now();
            last_done = done;
            on(Progress { file: name.clone(), done, total, speed });
        }
    }
    f.flush()?;
    drop(f);
    if total > 0 && done != total { bail!("{} toʻliq yuklanmadi ({} / {})", name, done, total); }
    fs::rename(&tmp, dest)?;
    let avg = done as f64 / start.elapsed().as_secs_f64().max(0.001);
    on(Progress { file: name, done, total: total.max(done), speed: avg });
    Ok(())
}

/// Verify a dmg against Apple's chunklist (CNKL v1, SHA-256 chunks).
pub fn verify_chunklist(dmg: &Path, chunklist: &Path) -> Result<()> {
    let cl = fs::read(chunklist)?;
    if cl.len() < 0x24 || &cl[..4] != b"CNKL" { bail!("chunklist notoʻgʻri"); }
    let u64at = |o: usize| u64::from_le_bytes(cl[o..o + 8].try_into().unwrap());
    let header = u32::from_le_bytes(cl[4..8].try_into().unwrap());
    let (version, method, sig_method) = (cl[8], cl[9], cl[10]);
    let (count, off, sig) = (u64at(12), u64at(20) as usize, u64at(28) as usize);
    if header != 0x24 || version != 1 || method != 1 || off != 0x24 { bail!("chunklist formati notoʻgʻri"); }
    if count == 0 || count > 100_000 || sig != off + 36 * count as usize || sig > cl.len() { bail!("chunklist formati notoʻgʻri"); }
    // Signature method 2 = SHA-256 of everything before the signature (method 1 = Apple RSA, not checked here)
    if sig_method == 2 {
        if cl.len() < sig + 32 || Sha256::digest(&cl[..sig]).as_slice() != &cl[sig..sig + 32] { bail!("chunklist imzosi mos emas"); }
    }
    let mut f = fs::File::open(dmg)?;
    let mut buf = vec![];
    for i in 0..count as usize {
        let o = off + i * 36;
        if o + 36 > cl.len() { bail!("chunklist kesilgan"); }
        let size = u32::from_le_bytes(cl[o..o + 4].try_into().unwrap()) as usize;
        if size == 0 || size > 64 << 20 { bail!("chunklist: boʻlak hajmi notoʻgʻri"); }
        buf.resize(size, 0);
        f.read_exact(&mut buf).context("BaseSystem.dmg kesilgan")?;
        if Sha256::digest(&buf).as_slice() != &cl[o + 4..o + 36] { bail!("BaseSystem.dmg buzilgan ({}-boʻlak)", i + 1); }
    }
    let mut rest = [0u8; 1];
    if f.read(&mut rest)? != 0 { bail!("BaseSystem.dmg chunklistdan uzun"); }
    Ok(())
}

fn url_name(url: &str) -> String {
    url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("BaseSystem.dmg").to_string()
}

/// Download (or reuse the verified cache) and return the folder holding
/// BaseSystem.dmg/.chunklist. Copy its files into `<usb>/com.apple.recovery.boot/`.
pub fn fetch(macos: &str, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf> {
    let dir = crate::cache_dir().join("recovery").join(macos);
    fs::create_dir_all(&dir)?;
    // Reuse a verified cache
    if let Some((d, c)) = cached_pair(&dir) {
        if verify_chunklist(&d, &c).is_ok() { return Ok(dir); }
    }
    for e in fs::read_dir(&dir)?.flatten() { let _ = fs::remove_file(e.path()); }
    let info = image_info(macos)?;
    let cl = dir.join(url_name(&info.chunk_url));
    let dmg = dir.join(url_name(&info.image_url));
    download(&info.chunk_url, &info.chunk_token, &cl, cancel, on)?;
    download(&info.image_url, &info.image_token, &dmg, cancel, on)?;
    verify_chunklist(&dmg, &cl)?;
    Ok(dir)
}

fn cached_pair(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut dmg = None;
    let mut cl = None;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        match p.extension().and_then(|x| x.to_str()) { Some("dmg") => dmg = Some(p), Some("chunklist") => cl = Some(p), _ => {} }
    }
    Some((dmg?, cl?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_parse() {
        let i = parse_info("AP: 041-12345\nAU: http://oscdn.apple.com/content/x/BaseSystem.dmg\nAH: ABC\nAT: expires=1~token\nCU: http://oscdn.apple.com/content/x/BaseSystem.chunklist\nCH: DEF\nCT: expires=2~t2\n").unwrap();
        assert_eq!(i.chunk_token, "expires=2~t2");
        assert_eq!(url_name(&i.image_url), "BaseSystem.dmg");
    }

    #[test]
    fn chunklist_roundtrip() {
        let d = std::env::temp_dir().join(format!("maxefi-cl-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let data: Vec<u8> = (0..10_000u32).map(|x| (x % 251) as u8).collect();
        let chunks = [4096usize, 4096, 1808];
        let mut cl = vec![];
        cl.extend_from_slice(b"CNKL");
        cl.extend_from_slice(&0x24u32.to_le_bytes());
        cl.extend_from_slice(&[1, 1, 2, 0]);
        cl.extend_from_slice(&(chunks.len() as u64).to_le_bytes());
        cl.extend_from_slice(&0x24u64.to_le_bytes());
        cl.extend_from_slice(&(0x24u64 + 36 * chunks.len() as u64).to_le_bytes());
        let mut o = 0;
        for c in chunks { cl.extend_from_slice(&(c as u32).to_le_bytes()); cl.extend_from_slice(&Sha256::digest(&data[o..o + c])); o += c; }
        let digest = Sha256::digest(&cl);
        cl.extend_from_slice(&digest);
        fs::write(d.join("a.dmg"), &data).unwrap();
        fs::write(d.join("a.chunklist"), &cl).unwrap();
        verify_chunklist(&d.join("a.dmg"), &d.join("a.chunklist")).unwrap();
        let mut bad = data.clone();
        bad[5000] ^= 1;
        fs::write(d.join("a.dmg"), &bad).unwrap();
        assert!(verify_chunklist(&d.join("a.dmg"), &d.join("a.chunklist")).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
