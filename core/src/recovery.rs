//! macOS Recovery downloader — same protocol as OpenCorePkg's macrecovery.py.
//! Result: `<cache>/recovery/<ver>/BaseSystem.dmg` + `.chunklist`. The chunklist's RSA
//! signature is checked against Apple's EFI ROM key and every chunk of the dmg against it.
//! Interrupted downloads resume from the .part file (HTTP Range).

use crate::{uerr, version};
use anyhow::{Context, Result};
use num_bigint::BigUint;
use rand::Rng;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const UA: &str = "InternetRecovery/1.0";
const HOST: &str = "osrecovery.apple.com";
/// Apple_EFI_ROM_public_key_1 from OpenCorePkg macrecovery.py (RSA-2048, e = 65537)
const APPLE_KEY_HEX: &str = "C3E748CAD9CD384329E10E25A91E43E1A762FF529ADE578C935BDDF9B13F2179D4855E6FC89E9E29CA12517D17DFA1EDCE0BEBF0EA7B461FFE61D94E2BDF72C196F89ACD3536B644064014DAE25A15DB6BB0852ECBD120916318D1CCDEA3C84C92ED743FC176D0BACA920D3FCF3158AFF731F88CE0623182A8ED67E650515F75745909F07D415F55FC15A35654D118C55A462D37A3ACDA08612F3F3F6571761EFCCBCC299AEE99B3A4FD6212CCFFF5EF37A2C334E871191F7E1C31960E010A54E86FA3F62E6D6905E1CD57732410A3EB0C6B4DEFDABE9F59BF1618758C751CD56CEF851D1C0EAA1C558E37AC108DA9089863D20E2E7E4BF475EC66FE6B3EFDCF";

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
    // timeout = stall timeout per read in reqwest blocking, not a limit on the whole download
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
    if info.image_url.is_empty() || info.chunk_url.is_empty() || info.image_token.is_empty() || info.chunk_token.is_empty() {
        return Err(uerr("rec_noimage", "Apple serveri Recovery manzilini bermadi"));
    }
    Ok(info)
}

pub fn image_info(macos: &str) -> Result<ImageInfo> {
    let v = version::by_version(macos).with_context(|| format!("macOS {} nomaʼlum", macos))?;
    let c = client()?;
    let r = c.get(format!("http://{}/", HOST)).header("Connection", "close").send().map_err(|e| uerr("rec_net", format!("Apple serveriga ulanib boʻlmadi: {}", e)))?;
    let session = r.headers().get_all("set-cookie").iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split("; "))
        .find(|c| c.starts_with("session="))
        .map(|s| s.to_string())
        .ok_or_else(|| uerr("rec_net", "Apple sessiya bermadi"))?;
    let body = format!("cid={}\nsn={}\nbid={}\nk={}\nfg={}\nos={}", hex_id(16), v.mlb, v.board_id, hex_id(64), hex_id(64), v.os);
    let r = c.post(format!("http://{}/InstallationPayload/RecoveryImage", HOST))
        .header("Connection", "close")
        .header("Cookie", session)
        .header("Content-Type", "text/plain")
        .body(body)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| uerr("rec_net", format!("Apple Recovery soʻrovini rad etdi: {}", e)))?;
    parse_info(&r.text()?)
}

/// Stream `url` into `dest`, resuming from `dest.part` when the server allows it.
fn download(url: &str, token: &str, dest: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<()> {
    let c = client()?;
    let name = dest.file_name().unwrap_or_default().to_string_lossy().to_string();
    let tmp = dest.with_extension(format!("{}.part", dest.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let have = tmp.metadata().map(|m| m.len()).unwrap_or(0);
    let mut req = c.get(url).header("Connection", "close").header("Cookie", format!("AssetToken={}", token));
    if have > 0 { req = req.header("Range", format!("bytes={}-", have)); }
    let mut r = req.send().and_then(|r| r.error_for_status()).map_err(|e| uerr("rec_net", format!("{} yuklanmadi: {}", name, e)))?;
    let resumed = have > 0 && r.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let start_at = if resumed { have } else { 0 };
    let total = r.content_length().map(|l| l + start_at).unwrap_or(0);
    let mut f = if resumed { fs::OpenOptions::new().append(true).open(&tmp)? } else { fs::File::create(&tmp)? };
    let mut buf = vec![0u8; 1 << 20];
    let (mut done, mut speed) = (start_at, 0f64);
    let t0 = std::time::Instant::now();
    let mut last = std::time::Instant::now();
    let mut last_done = done;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(uerr("cancelled", "Bekor qilindi")); }
        let n = r.read(&mut buf).map_err(|e| uerr("rec_net", format!("{} yuklanishi uzildi: {}", name, e)))?;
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
    if total > 0 && done != total { return Err(uerr("rec_net", format!("{} toʻliq yuklanmadi ({} / {})", name, done, total))); }
    fs::rename(&tmp, dest)?;
    let avg = (done - start_at) as f64 / t0.elapsed().as_secs_f64().max(0.001);
    on(Progress { file: name, done, total: total.max(done), speed: avg });
    Ok(())
}

/// Download with up to 3 attempts; each retry resumes from the .part file.
fn download_retry(url: &str, token: &str, dest: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<()> {
    let mut last = None;
    for attempt in 0..3 {
        if attempt > 0 { std::thread::sleep(std::time::Duration::from_secs(2)); }
        match download(url, token, dest, cancel, on) {
            Ok(()) => return Ok(()),
            Err(e) if e.to_string().starts_with("[cancelled]") => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

/// PKCS#1 v1.5 SHA-256 check exactly as macrecovery.py does it.
fn rsa_ok(sig_le: &[u8], digest: &[u8], modulus_hex: &str) -> bool {
    let n = match BigUint::parse_bytes(modulus_hex.as_bytes(), 16) { Some(n) => n, None => return false };
    let sig = BigUint::from_bytes_le(sig_le);
    let mut em = vec![0x00u8, 0x01];
    em.extend(std::iter::repeat(0xffu8).take(202));
    em.push(0x00);
    em.extend_from_slice(&[0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20]);
    em.extend_from_slice(digest);
    sig.modpow(&BigUint::from(65537u32), &n) == BigUint::from_bytes_be(&em)
}

/// Parse + authenticate a chunklist. Returns the (size, sha256) list.
fn read_chunklist(cl: &[u8], key: Option<&str>) -> Result<Vec<(usize, [u8; 32])>> {
    let bad = |w: &str| uerr("rec_bad", format!("chunklist notoʻgʻri: {}", w));
    if cl.len() < 0x24 || &cl[..4] != b"CNKL" { return Err(bad("sarlavha")); }
    let u64at = |o: usize| u64::from_le_bytes(cl[o..o + 8].try_into().unwrap());
    let header = u32::from_le_bytes(cl[4..8].try_into().unwrap());
    let (version, method, sig_method) = (cl[8], cl[9], cl[10]);
    let (count, off, sig) = (u64at(12) as usize, u64at(20) as usize, u64at(28) as usize);
    if header != 0x24 || version != 1 || method != 1 || off != 0x24 || count == 0 || count > 100_000 || sig != off + 36 * count || sig > cl.len() { return Err(bad("format")); }
    let digest = Sha256::digest(&cl[..sig]);
    match (sig_method, key) {
        (1, Some(k)) => {
            if cl.len() != sig + 256 || !rsa_ok(&cl[sig..], &digest, k) { return Err(uerr("rec_bad", "Recovery imzosi Apple'niki emas")); }
        }
        (2, None) => { if cl.len() != sig + 32 || Sha256::digest(&cl[..sig]).as_slice() != &cl[sig..] { return Err(bad("digest")); } } // tests only
        _ => return Err(uerr("rec_bad", "Recovery imzosiz")),
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = off + i * 36;
        let size = u32::from_le_bytes(cl[o..o + 4].try_into().unwrap()) as usize;
        if size == 0 || size > 64 << 20 { return Err(bad("boʻlak hajmi")); }
        out.push((size, cl[o + 4..o + 36].try_into().unwrap()));
    }
    Ok(out)
}

fn verify_with(dmg: &Path, chunklist: &Path, key: Option<&str>) -> Result<()> {
    let chunks = read_chunklist(&fs::read(chunklist)?, key)?;
    let mut f = fs::File::open(dmg)?;
    let mut buf = vec![];
    for (i, (size, sha)) in chunks.iter().enumerate() {
        buf.resize(*size, 0);
        f.read_exact(&mut buf).map_err(|_| uerr("rec_bad", "BaseSystem.dmg kesilgan"))?;
        if Sha256::digest(&buf).as_slice() != sha { return Err(uerr("rec_bad", format!("BaseSystem.dmg buzilgan ({}-boʻlak)", i + 1))); }
    }
    let mut rest = [0u8; 1];
    if f.read(&mut rest)? != 0 { return Err(uerr("rec_bad", "BaseSystem.dmg chunklistdan uzun")); }
    Ok(())
}

/// Verify a dmg against Apple's signed chunklist.
pub fn verify_chunklist(dmg: &Path, chunklist: &Path) -> Result<()> { verify_with(dmg, chunklist, Some(APPLE_KEY_HEX)) }

fn url_name(url: &str) -> String {
    url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("BaseSystem.dmg").to_string()
}

/// Download (or reuse the verified cache) and return the folder holding
/// BaseSystem.dmg/.chunklist. Copy its files into `<usb>/com.apple.recovery.boot/`.
pub fn fetch(macos: &str, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf> {
    let dir = crate::cache_dir().join("recovery").join(macos);
    fs::create_dir_all(&dir)?;
    if let Some((d, c)) = cached_pair(&dir) {
        if verify_chunklist(&d, &c).is_ok() { return Ok(dir); }
        let _ = fs::remove_file(d);
        let _ = fs::remove_file(c);
    }
    let info = image_info(macos)?;
    // A .part from another Apple build can't be resumed
    let stamp = dir.join("product.txt");
    if fs::read_to_string(&stamp).unwrap_or_default() != info.product {
        for e in fs::read_dir(&dir)?.flatten() { let _ = fs::remove_file(e.path()); }
        fs::write(&stamp, &info.product)?;
    }
    let cl = dir.join(url_name(&info.chunk_url));
    let dmg = dir.join(url_name(&info.image_url));
    download_retry(&info.chunk_url, &info.chunk_token, &cl, cancel, on)?;
    read_chunklist(&fs::read(&cl)?, Some(APPLE_KEY_HEX))?; // fail fast before the big download
    download_retry(&info.image_url, &info.image_token, &dmg, cancel, on)?;
    if let Err(e) = verify_chunklist(&dmg, &cl) {
        let _ = fs::remove_file(&dmg);
        return Err(e);
    }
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
        assert!(parse_info("AU: x\nCU: y\n").unwrap_err().to_string().starts_with("[rec_noimage]"));
    }

    #[test]
    fn key_parses() {
        let n = BigUint::parse_bytes(APPLE_KEY_HEX.as_bytes(), 16).unwrap();
        assert_eq!(n.bits(), 2048);
        assert!(!rsa_ok(&[1u8; 256], &[0u8; 32], APPLE_KEY_HEX));
    }

    #[test]
    fn rsa_math() {
        // Toy RSA-2048 key + PKCS#1 v1.5 SHA-256 signature made with Python's cryptography package
        let n = "B126BB0BD9613BDBF64B6801393387B4589C6A7F9B99A75F9D62DAB172E6F2E96107FED70B85422BF976ADB1C754CB0B27CB1F65830B90ED412B4C208E875A6B793FE499C3F7DC1E2D12DEEE818738DAD594A511E48A4C174BB342935B9A1BC2022996D0C8CAC02CF05AD1F085EFBCCEE63AAC8C92D56CA1D0C325470B01F2F72C8914503D43A8917BE5A232EE0BB5769F3A926B9EA5511C9D416D428C50358B0A4BDF7B3DADF652B9F5933957E17D5A002C5326F4B22E494BEE7C41EAA8ABCD0C71A75FECB4DC528E5061828263C835AAF28A9E10A905F2483626BFD6493ECB58BE99B47BB7CA26A2208F4DC3A5AC02113E9DC3F79ADEB196B01E806E897935";
        let sig_be = "2e6e505daf432263b7b7c1dc1b3b956656b879fcd0afc044712a1c25539c3eefeab11c2f3ee059d864bd359aa1745762988c521eabc1e995b792b2a4e474383476e97112fc7b5556e447ca2d7e69acb60221dc0118a795746049a7e0273e50768d4cb8e2735057e34070bf2ef89c6d97b2dff60f5f586a774971e3fed0aa4ae8a47d9c6a831e11f6b0ba2a8cc4cd09b75b1ced7f1babddaa7a591e553f59875f3b3304934342907cb1e159eb7919cdbe9f315fd9b2554b1dcc10445954225463aac80ab7bc0b6e05c42bcf28b358b079e5370460060c093bfd8ad15c70774523778ee06ae4fd285e1f0811fb9e7a71e91a52a2b76ffdf085e4decd54bd1d24c7";
        let mut sig: Vec<u8> = (0..sig_be.len()).step_by(2).map(|i| u8::from_str_radix(&sig_be[i..i + 2], 16).unwrap()).collect();
        sig.reverse(); // chunklists store the signature little-endian
        let digest = Sha256::digest(b"max-efi chunklist");
        assert_eq!(format!("{:x}", digest), "d56e173212cdcb428411fde475ad247238ecca6bced6ea5a8468f2fb9be571d5");
        assert!(rsa_ok(&sig, &digest, n));
        let mut bad = sig.clone();
        bad[10] ^= 1;
        assert!(!rsa_ok(&bad, &digest, n));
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
        verify_with(&d.join("a.dmg"), &d.join("a.chunklist"), None).unwrap();
        // the real check refuses unsigned (method 2) chunklists, like macrecovery.py
        assert!(verify_chunklist(&d.join("a.dmg"), &d.join("a.chunklist")).is_err());
        let mut bad = data.clone();
        bad[5000] ^= 1;
        fs::write(d.join("a.dmg"), &bad).unwrap();
        assert!(verify_with(&d.join("a.dmg"), &d.join("a.chunklist"), None).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
