//! GitHub Releases downloader with on-disk cache. Works offline when cached
//! (Live USB ships with a pre-filled cache).

use anyhow::{Context, Result};
use regex::Regex;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Fetcher {
    pub cache: PathBuf,
    pub offline: bool,
    client: reqwest::blocking::Client,
    pub log: Box<dyn FnMut(String) + Send>,
}

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub tag: String,
}

impl Fetcher {
    pub fn new(cache: PathBuf, offline: bool) -> Result<Self> {
        fs::create_dir_all(&cache)?;
        let client = reqwest::blocking::Client::builder().user_agent("MaxEFI/0.1 (+https://github.com/maxburonov/max-efi)").timeout(std::time::Duration::from_secs(120)).build()?;
        Ok(Self { cache, offline, client, log: Box::new(|_| {}) })
    }

    fn say(&mut self, s: String) { (self.log)(s); }

    /// Latest release asset matching regex. Cached JSON of the release is kept 24h.
    pub fn latest_asset(&mut self, repo: &str, asset_re: &str) -> Result<Asset> {
        let re = Regex::new(asset_re)?;
        let meta = self.cache.join("meta").join(format!("{}.json", repo.replace('/', "_")));
        let fresh = meta.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() < 86400).unwrap_or(false)).unwrap_or(false);
        let body: String = if self.offline || fresh {
            fs::read_to_string(&meta).with_context(|| format!("offline: {} uchun reliz maʼlumoti keshda yoʻq", repo))?
        } else {
            let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
            match self.client.get(&url).header("Accept", "application/vnd.github+json").send().and_then(|r| r.error_for_status()).and_then(|r| r.text()) {
                Ok(t) => { fs::create_dir_all(meta.parent().unwrap())?; fs::write(&meta, &t)?; t }
                Err(e) => {
                    if meta.exists() { self.say(format!("! {} — internet yoʻq, kesh ishlatildi", repo)); fs::read_to_string(&meta)? } else { return Err(e).with_context(|| format!("{} relizini olib boʻlmadi", repo)); }
                }
            }
        };
        let v: serde_json::Value = serde_json::from_str(&body)?;
        let tag = v["tag_name"].as_str().unwrap_or("").to_string();
        let assets = v["assets"].as_array().context("assets yoʻq")?;
        let a = assets.iter().find(|a| a["name"].as_str().map(|n| re.is_match(n)).unwrap_or(false)).with_context(|| format!("{}: '{}' ga mos asset yoʻq", repo, asset_re))?;
        Ok(Asset { name: a["name"].as_str().unwrap_or("").into(), url: a["browser_download_url"].as_str().unwrap_or("").into(), tag })
    }

    /// Download (or reuse cached) file. Returns local path.
    pub fn download(&mut self, url: &str, name: &str) -> Result<PathBuf> {
        let dir = self.cache.join("dl");
        fs::create_dir_all(&dir)?;
        let p = dir.join(name);
        let cached = p.exists() && p.metadata().map(|m| m.len() > 0).unwrap_or(false);
        // Names like OcBinaryData-master.zip or SSDT-EC.aml never change between versions: refresh weekly
        let stale = p.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() > 7 * 86400).unwrap_or(false)).unwrap_or(false);
        if cached && (!stale || self.offline) { return Ok(p); }
        if self.offline { anyhow::bail!("offline: {} keshda yoʻq", name); }
        if cached {
            return match self.fetch_to(url, name, &p) { Ok(()) => Ok(p), Err(_) => { self.say(format!("! {} — yangilab boʻlmadi, kesh ishlatildi", name)); Ok(p) } };
        }
        self.fetch_to(url, name, &p)?;
        Ok(p)
    }

    fn fetch_to(&mut self, url: &str, name: &str, p: &Path) -> Result<()> {
        self.say(format!("↓ {}", name));
        let mut r = self.client.get(url).send()?.error_for_status()?;
        let mut buf = Vec::new();
        r.read_to_end(&mut buf)?;
        let tmp = p.with_extension("part");
        fs::write(&tmp, &buf)?;
        fs::rename(&tmp, p)?;
        Ok(())
    }

    pub fn fetch_release(&mut self, repo: &str, asset_re: &str) -> Result<(PathBuf, String)> {
        let a = self.latest_asset(repo, asset_re)?;
        let p = self.download(&a.url, &a.name)?;
        Ok((p, a.tag))
    }

    /// Download a raw file (e.g. compiled SSDT) into cache.
    pub fn raw(&mut self, url: &str, name: &str) -> Result<PathBuf> { self.download(url, name) }
}

/// Extract zip into `dest` (created). Returns dest.
pub fn unzip(zip_path: &Path, dest: &Path) -> Result<PathBuf> {
    if dest.exists() { fs::remove_dir_all(dest)?; }
    fs::create_dir_all(dest)?;
    let f = fs::File::open(zip_path)?;
    let mut z = zip::ZipArchive::new(f)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let name = e.name().to_string();
        if name.starts_with("__MACOSX") || name.contains("/._") { continue; }
        let out = match e.enclosed_name() { Some(p) => dest.join(p), None => continue };
        if e.is_dir() { fs::create_dir_all(&out)?; continue; }
        if let Some(parent) = out.parent() { fs::create_dir_all(parent)?; }
        let mut o = fs::File::create(&out)?;
        std::io::copy(&mut e, &mut o)?;
        #[cfg(unix)]
        if let Some(m) = e.unix_mode() { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&out, fs::Permissions::from_mode(m)); }
    }
    Ok(dest.to_path_buf())
}

/// Find first path matching glob inside dir (e.g. "**/Release/RealtekRTL8111.kext").
pub fn find_glob(dir: &Path, pattern: &str) -> Option<PathBuf> {
    let pat = format!("{}/{}", glob::Pattern::escape(&dir.display().to_string()), pattern);
    glob::glob(&pat).ok()?.flatten().next()
}

pub fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for e in walkdir::WalkDir::new(src) {
        let e = e?;
        let rel = e.path().strip_prefix(src)?;
        let to = dst.join(rel);
        if e.file_type().is_dir() { fs::create_dir_all(&to)?; } else { if let Some(p) = to.parent() { fs::create_dir_all(p)?; } fs::copy(e.path(), &to)?; }
    }
    Ok(())
}
