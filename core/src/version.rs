//! macOS version helpers. Versions are strings like "10.15", "11", "13", "26".

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MacOs {
    pub version: String,
    pub name: String,
    /// Darwin kernel major, used for MinKernel/MaxKernel and recovery board ids
    pub kernel: u32,
    /// Board id used by macrecovery for this version (OpenCorePkg recovery_urls.txt)
    pub board_id: String,
    pub mlb: String,
    /// "default" or "latest" (Tahoe needs "latest")
    pub os: String,
}

pub fn all() -> Vec<MacOs> {
    vec![
        m("10.15", "Catalina", 19, "Mac-CFF7D910A743CAAF", "default"),
        m("11", "Big Sur", 20, "Mac-2BD1B31983FE1663", "default"),
        m("12", "Monterey", 21, "Mac-E43C1C25D4880AD6", "default"),
        m("13", "Ventura", 22, "Mac-B4831CEBD52A0C4C", "default"),
        m("14", "Sonoma", 23, "Mac-827FAC58A8FDFA22", "default"),
        m("15", "Sequoia", 24, "Mac-7BA5B2D9E42DDD94", "default"),
        m("26", "Tahoe", 25, "Mac-CFF7D910A743CAAF", "latest"),
    ]
}

fn m(v: &str, n: &str, k: u32, b: &str, os: &str) -> MacOs {
    // OpenCorePkg recovery_urls.txt: Catalina needs a product MLB, newer ones the zero MLB
    let mlb = if v == "10.15" { "00000000000PHCD00" } else { "00000000000000000" };
    MacOs { version: v.into(), name: n.into(), kernel: k, board_id: b.into(), mlb: mlb.into(), os: os.into() }
}

pub fn by_version(v: &str) -> Option<MacOs> {
    all().into_iter().find(|m| m.version == v)
}

/// Numeric order key: "10.15" → 1015, "11" → 1100, "26" → 2600
pub fn key(v: &str) -> u32 {
    let mut it = v.split('.');
    let major: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    major * 100 + minor
}

pub fn ge(a: &str, b: &str) -> bool {
    key(a) >= key(b)
}
pub fn gt(a: &str, b: &str) -> bool {
    key(a) > key(b)
}
pub fn le(a: &str, b: &str) -> bool {
    key(a) <= key(b)
}

pub fn kernel_of(v: &str) -> u32 {
    by_version(v).map(|m| m.kernel).unwrap_or(0)
}
