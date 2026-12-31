//! Pure rules shared by the catalog, uploads and download statistics.
//!
//! These mirror `spkrepo/domain/*.py`; both servers can share one database and
//! storage directory, so results have to match exactly.

use regex::Regex;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static FIRMWARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.\d)-(\d{3,6})$").unwrap());
static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*)-(\d+)$").unwrap());
static FILENAME_TARGET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.f(\d+)\[([^\]]+)\]").unwrap());

/// Builds from this number on are DSM 7+: no beta channel and no keyrings.
pub const DSM7_BUILD: i32 = 40000;
/// Builds below this number (DSM < 5.1) expect a bare package list.
pub const DSM51_BUILD: i32 = 5004;

/// Limit in bytes for a generated `.spk` filename (`NAME_MAX` is usually 255).
const MAX_BUILD_FILENAME: usize = 240;
const ARCH_TOKEN_LEN: usize = 8;

/// Translate an architecture code as reported by a device to the stored one.
pub fn arch_from_syno(code: &str) -> &str {
    match code {
        "88f6281" | "88f6282" => "88f628x",
        _ => code,
    }
}

/// Parse `6.2-23739` into `("6.2", 23739)`.
pub fn parse_firmware(value: &str) -> Option<(&str, i32)> {
    let c = FIRMWARE.captures(value)?;
    Some((c.get(1)?.as_str(), c[2].parse().ok()?))
}

/// Parse `1.2.3-10` into `("1.2.3", 10)`.
pub fn parse_version(value: &str) -> Option<(&str, i32)> {
    let c = VERSION.captures(value)?;
    Some((c.get(1)?.as_str(), c[2].parse().ok()?))
}

pub fn is_valid_arch_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `<package>.v<version>.f<firmware>[<archs>].spk`. Long architecture lists are
/// cut and finished with a short hash so the name stays bounded and unique.
pub fn build_filename(package: &str, version: i32, firmware: i32, archs: &[String]) -> String {
    let stem = format!("{package}.v{version}.f{firmware}");
    let full = format!("{stem}[{}].spk", archs.join("-"));
    if full.len() <= MAX_BUILD_FILENAME {
        return full;
    }
    // "noarch" is read back from the filename, so it must survive the cut
    let (mut ordered, rest): (Vec<&str>, Vec<&str>) = archs.iter().map(String::as_str).partition(|a| *a == "noarch");
    ordered.truncate(1);
    ordered.extend(rest);

    let available = MAX_BUILD_FILENAME.saturating_sub(stem.len() + ARCH_TOKEN_LEN + 8);
    let mut used = 0;
    let mut kept = 0;
    for code in &ordered {
        let add = code.len() + usize::from(kept > 0);
        if used + add > available {
            break;
        }
        used += add;
        kept += 1;
    }
    let token = hex(&Sha1::digest(ordered[kept..].join("-")))[..ARCH_TOKEN_LEN].to_string();
    let mut parts = ordered[..kept].to_vec();
    parts.push(&token);
    format!("{stem}[{}].spk", parts.join("-"))
}

/// Read `.f<build>[<archs>]` from a filename: (target firmware build, noarch).
pub fn parse_filename_target(filename: &str) -> (Option<i32>, bool) {
    match FILENAME_TARGET.captures(filename) {
        Some(c) if c[2].split('-').any(|a| a == "noarch") => (None, true),
        Some(c) => (c[1].parse().ok(), false),
        None => (None, false),
    }
}

/// An existing build of the version being uploaded.
pub struct BuildRange {
    pub archs: BTreeSet<String>,
    pub min: i32,
    pub max: Option<i32>,
}

/// Architectures already served by an existing build with an overlapping
/// firmware range. A missing maximum means a single firmware here.
pub fn conflicting_archs(existing: &[BuildRange], candidate: &BuildRange) -> BTreeSet<String> {
    let max = candidate.max.unwrap_or(candidate.min);
    existing
        .iter()
        .filter(|b| candidate.min <= b.max.unwrap_or(b.min) && max >= b.min)
        .flat_map(|b| b.archs.intersection(&candidate.archs).cloned())
        .collect()
}

/// Collect `<key>` and `<key>_<lang>` INFO entries by language code. The bare
/// key is English; it wins over `displayname_enu` but not `description_enu`.
pub fn localized(info: &BTreeMap<String, String>, key: &str, bare_wins: bool) -> BTreeMap<String, String> {
    let prefix = format!("{key}_");
    let mut out: BTreeMap<String, String> = info
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_string(), v.clone())))
        .collect();
    if let Some(v) = info.get(key).filter(|v| !v.is_empty())
        && (bare_wins || !out.contains_key("enu"))
    {
        out.insert("enu".to_string(), v.clone());
    }
    out
}

/// (qinst, qupgrade, qstart): quiet actions need no license and no wizard.
pub fn quick_flags(
    has_license: bool,
    install_wizard: Option<bool>,
    upgrade_wizard: Option<bool>,
    startable: Option<bool>,
) -> (bool, bool, bool) {
    let qinst = !has_license && install_wizard == Some(false);
    let qupgrade = !has_license && upgrade_wizard == Some(false);
    (qinst, qupgrade, qinst && startable != Some(false))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(archs: &[&str]) -> BTreeSet<String> {
        archs.iter().map(|a| a.to_string()).collect()
    }
    fn range(archs: &[&str], min: i32, max: Option<i32>) -> BuildRange {
        BuildRange {
            archs: set(archs),
            min,
            max,
        }
    }

    #[test]
    fn parses_versions_and_firmware() {
        assert_eq!(parse_firmware("6.2-23739"), Some(("6.2", 23739)));
        assert_eq!(parse_firmware("6.2.4-23739"), None);
        assert_eq!(parse_firmware("7.0-1"), None);
        assert_eq!(parse_version("1.2-rc1-10"), Some(("1.2-rc1", 10)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(arch_from_syno("88f6282"), "88f628x");
    }

    #[test]
    fn short_filenames_are_untouched() {
        let archs = ["apollolake".to_string(), "avoton".to_string()];
        assert_eq!(
            build_filename("git", 4, 42661, &archs),
            "git.v4.f42661[apollolake-avoton].spk"
        );
    }

    #[test]
    fn long_filenames_match_spkrepo() {
        // expected value generated with spkrepo.domain.shared_kernel.build_filename
        let mut archs: Vec<String> = (0..40).map(|i| format!("architecture{i}")).collect();
        archs.push("noarch".to_string());
        let name = build_filename("long-package", 12, 42661, &archs);
        assert_eq!(name, include_str!("../tests/long_filename.txt").trim());
        assert!(name.len() <= MAX_BUILD_FILENAME);
        assert_eq!(parse_filename_target(&name), (None, true));
    }

    #[test]
    fn reads_filename_target() {
        assert_eq!(
            parse_filename_target("a.v1.f42661[x64-avoton].spk"),
            (Some(42661), false)
        );
        assert_eq!(parse_filename_target("a.v1.f42661[noarch].spk"), (None, true));
        assert_eq!(parse_filename_target("a.spk"), (None, false));
    }

    #[test]
    fn conflicts_need_shared_arch_and_overlapping_range() {
        let existing = [range(&["x64", "avoton"], 40000, Some(42661))];
        assert_eq!(
            conflicting_archs(&existing, &range(&["x64"], 42661, None)),
            set(&["x64"])
        );
        assert!(conflicting_archs(&existing, &range(&["x64"], 64561, None)).is_empty());
        assert!(conflicting_archs(&existing, &range(&["armv7"], 40000, None)).is_empty());
    }

    #[test]
    fn licence_or_wizard_disables_quiet_actions() {
        assert_eq!(quick_flags(false, Some(false), Some(false), None), (true, true, true));
        assert_eq!(
            quick_flags(true, Some(false), Some(false), Some(true)),
            (false, false, false)
        );
        assert_eq!(
            quick_flags(false, Some(true), Some(false), Some(true)),
            (false, true, false)
        );
        assert_eq!(quick_flags(false, Some(false), None, Some(false)), (true, false, false));
    }

    #[test]
    fn localized_precedence_matches_spkrepo() {
        let info: BTreeMap<String, String> = [("displayname", "a"), ("displayname_enu", "b"), ("displayname_fre", "c")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        assert_eq!(localized(&info, "displayname", true)["enu"], "a");
        assert_eq!(localized(&info, "displayname", false)["enu"], "b");
        assert_eq!(localized(&info, "displayname", true)["fre"], "c");
    }
}
