//! macOS version helpers. Versions are strings like "10.15", "11", "13", "26".

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MacOs {
    pub version: String,
    pub name: String,
    /// Darwin kernel major, used for MinKernel/MaxKernel and recovery board ids
    pub kernel: u32,
    /// Board id used by macrecovery for this version
    pub board_id: String,
    pub mlb: String,
}

pub fn all() -> Vec<MacOs> {
    vec![
        m("10.15", "Catalina", 19, "Mac-00BE6ED71E35EB86", "00000000000000000"),
        m("11", "Big Sur", 20, "Mac-42FD25EABCABB274", "00000000000000000"),
        m("12", "Monterey", 21, "Mac-FFE5EF870D7BA81A", "00000000000000000"),
        m("13", "Ventura", 22, "Mac-4B682C642B45593E", "00000000000000000"),
        m("14", "Sonoma", 23, "Mac-937A206F2EE63C01", "00000000000000000"),
        m("15", "Sequoia", 24, "Mac-937A206F2EE63C01", "00000000000000000"),
        m("26", "Tahoe", 25, "Mac-937A206F2EE63C01", "00000000000000000"),
    ]
}

fn m(v: &str, n: &str, k: u32, b: &str, mlb: &str) -> MacOs {
    MacOs { version: v.into(), name: n.into(), kernel: k, board_id: b.into(), mlb: mlb.into() }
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
