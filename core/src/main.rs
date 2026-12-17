//! maxefi — command line. Used by the Live USB and for scripting.
//!
//!   maxefi scan  [-o profile.json]
//!   maxefi plan  [-p profile.json] [--macos 26]
//!   maxefi build [-p profile.json] [--macos 26] -o ./out [--offline] [--release]
//!   maxefi all   -o ./out            (scan + plan + build)

use anyhow::Result;
use clap::{Parser, Subcommand};
use maxefi::plan::Status;
use maxefi::*;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "maxefi", version, about = "Max EFI — OpenCore EFI builder")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Scan this machine and print/save the hardware profile
    Scan { #[arg(short, long)] out: Option<PathBuf>, #[arg(long)] json: bool },
    /// Show the plan (compat, kexts, macOS options)
    Plan { #[arg(short, long)] profile: Option<PathBuf>, #[arg(long)] macos: Option<String>, #[arg(long)] json: bool },
    /// Build the EFI folder
    Build { #[arg(short, long)] profile: Option<PathBuf>, #[arg(long)] macos: Option<String>, #[arg(short, long)] out: PathBuf, #[arg(long)] offline: bool, #[arg(long)] release: bool, #[arg(long)] smbios: Option<String> },
    /// scan + plan + build in one go
    All { #[arg(short, long)] out: PathBuf, #[arg(long)] macos: Option<String>, #[arg(long)] offline: bool, #[arg(long)] release: bool },
    /// Pre-fill the download cache (for Live USB) for every kext in the rules
    Prefetch { #[arg(long)] macos: Vec<String> },
    /// Live: what can be installed here (Windows + macOS) as JSON
    Overview { #[arg(short, long)] profile: Option<PathBuf>, #[arg(long, default_value = "/media/MAXDATA/ISO")] iso_dir: PathBuf, #[arg(long)] macos_installer: Vec<String> },
    /// Live: list Windows ISOs with editions
    Isos { #[arg(long, default_value = "/media/MAXDATA/ISO")] iso_dir: PathBuf },
    /// Live: list target disks
    Disks,
    /// Live: install Windows from a JSON options file (see windows::WinInstallOptions)
    WinInstall { #[arg(short, long)] options: PathBuf },
}

fn load_profile(p: &Option<PathBuf>) -> Result<HardwareProfile> {
    match p { Some(p) => HardwareProfile::load(p), None => scan::scan() }
}

fn print_plan(plan: &Plan) {
    let pill = |s: &Status| match s { Status::Ok => "✓", Status::Warn => "!", Status::Bad => "✗", Status::Info => "·" };
    println!("\n{} — {}%  (macOS {})  SMBIOS {}\n", plan.cpu_gen_name, plan.score, plan.macos, plan.smbios);
    for c in &plan.compat { println!("  {} {:<10} {:<42} {}", pill(&c.status), c.category, c.name, c.badge); }
    println!("\nmacOS:");
    for o in &plan.macos_options { println!("  {} {:<6} {:<10} {}", pill(&o.status), o.version, o.name, o.note); }
    println!("\nKext: {}", plan.kexts.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", "));
    println!("SSDT: {}", plan.ssdts.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", "));
    println!("boot-args: {}", plan.boot_args.join(" "));
    if !plan.warnings.is_empty() { println!("\nOgohlantirish:"); for w in &plan.warnings { println!("  ! {}", w); } }
    println!("\nBIOS:"); for b in &plan.bios { println!("  - {}", b); }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let rules = rules::Rules::load(&rules_dir())?;
    match cli.cmd {
        Cmd::Scan { out, json } => {
            let p = scan::scan()?;
            if let Some(o) = &out { p.save(o)?; eprintln!("saqlandi: {}", o.display()); }
            if json || out.is_none() { println!("{}", serde_json::to_string_pretty(&p)?); }
        }
        Cmd::Plan { profile, macos, json } => {
            let hw = load_profile(&profile)?;
            let plan = make_plan(&hw, &rules, macos.as_deref())?;
            if json { println!("{}", serde_json::to_string_pretty(&plan)?); } else { print_plan(&plan); }
        }
        Cmd::Build { profile, macos, out, offline, release, smbios } => {
            let hw = load_profile(&profile)?;
            let plan = make_plan(&hw, &rules, macos.as_deref())?;
            print_plan(&plan);
            run_build(&hw, &plan, &rules, out, offline, !release, smbios)?;
        }
        Cmd::All { out, macos, offline, release } => {
            let hw = scan::scan()?;
            let plan = make_plan(&hw, &rules, macos.as_deref())?;
            print_plan(&plan);
            run_build(&hw, &plan, &rules, out, offline, !release, None)?;
        }
        Cmd::Overview { profile, iso_dir, macos_installer } => {
            let hw = load_profile(&profile)?;
            let ov = compat::overview(&hw, &rules, &iso_dir, &macos_installer)?;
            println!("{}", serde_json::to_string_pretty(&ov)?);
        }
        Cmd::Isos { iso_dir } => {
            let mut v = windows::list_isos(&iso_dir, &rules);
            for i in v.iter_mut() { if let Err(e) = windows::inspect_iso(i) { eprintln!("! {}: {}", i.file_name, e); } }
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Disks => println!("{}", serde_json::to_string_pretty(&windows::list_disks())?),
        Cmd::WinInstall { options } => {
            let o: windows::WinInstallOptions = serde_json::from_str(&std::fs::read_to_string(&options)?)?;
            windows::run_install(&o, |p| eprintln!("[{}/{}] {} — {}", p.step, p.total, p.title, p.log))?;
        }
        Cmd::Prefetch { macos } => {
            let mut f = fetch::Fetcher::new(cache_dir(), false)?;
            f.log = Box::new(|s| eprintln!("{}", s));
            let kx = rules.kexts["kexts"].as_object().unwrap();
            f.fetch_release(rules.kexts["opencore"]["repo"].as_str().unwrap(), rules.kexts["opencore"]["asset"].as_str().unwrap())?;
            f.raw(rules.kexts["ocbinary"]["zip"].as_str().unwrap(), "OcBinaryData-master.zip")?;
            f.raw(rules.kexts["amd_patches"]["url"].as_str().unwrap(), "amd_patches.plist")?;
            for (name, r) in kx {
                let repo = match r["repo"].as_str() { Some(x) => x, None => continue };
                let asset = r["asset"].as_str().unwrap_or("");
                if r["per_macos"] == true {
                    let vers: Vec<String> = if macos.is_empty() { version::all().iter().map(|m| m.version.clone()).collect() } else { macos.clone() };
                    for v in vers { let nm = r["macos_names"][&v].as_str().unwrap_or(""); if nm.is_empty() { continue; } if let Err(e) = f.fetch_release(repo, &asset.replace("{macos}", nm)) { eprintln!("! {} {}: {}", name, v, e); } }
                } else if let Err(e) = f.fetch_release(repo, asset) { eprintln!("! {}: {}", name, e); }
            }
            let base = rules.ssdt["base_url"].as_str().unwrap();
            for (_, s) in rules.ssdt["ssdts"].as_object().unwrap() {
                for key in ["file", "laptop_file"] { if let Some(fl) = s[key].as_str() { let _ = f.raw(&format!("{}{}", base, fl), fl); } }
            }
            eprintln!("kesh tayyor: {}", cache_dir().display());
        }
    }
    Ok(())
}

fn run_build(hw: &HardwareProfile, plan: &Plan, rules: &rules::Rules, out: PathBuf, offline: bool, debug: bool, smbios: Option<String>) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    let opts = BuildOptions { out_dir: out.clone(), offline, debug, smbios_model: smbios };
    let res = build_efi(hw, plan, rules, &opts, |p| eprintln!("[{}/{}] {}", p.step, p.total, p.message))?;
    println!("\nEFI: {}", res.efi_dir.display());
    println!("OpenCore {} · {} kext · {} SSDT", res.opencore_version, res.kexts.len(), res.ssdts.len());
    println!("SMBIOS {} {} / {}", res.smbios.model, res.smbios.serial, res.smbios.mlb);
    println!("ocvalidate: {}", if res.ocvalidate_ok { "OK" } else { "ogohlantirish — hisobotga qarang" });
    println!("Hisobot: {}", res.report.display());
    Ok(())
}
