//! Reading, signing and unsigning `.spk` archives (plain tar files).

use anyhow::{Context, Result as AnyResult, bail};
use base64::Engine;
use openpgp::parse::Parse;
use openpgp::serialize::stream::{Armorer, Message, Signer};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::sync::LazyLock;

const SIGNATURE: &str = "syno_signature.asc";
const REQUIRED: [&str; 5] = ["package", "version", "arch", "displayname", "description"];
const BOOLEAN: [&str; 3] = ["ctl_stop", "startable", "support_conf_folder"];

static INFO_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^(\w+)="(.*)"$"#).unwrap());
static PACKAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w-]+$").unwrap());
static INFO_ICON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^package_icon(?:_(120|256))?$").unwrap());
static FILE_ICON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^PACKAGE_ICON(?:_(120|256))?\.PNG$").unwrap());
static WIZARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^WIZARD_UIFILES/(install|upgrade|uninstall)_uifile(?:_[a-z]{3})?(?:\.sh)?$").unwrap()
});

/// A malformed archive. The text is shown to the uploader.
#[derive(Debug, PartialEq)]
pub struct ParseError(pub String);
impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ParseError {}
pub fn is_valid_package_name(name: &str) -> bool {
    PACKAGE.is_match(name)
}
fn err<T>(message: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(message.into()))
}

#[derive(Debug, Default)]
pub struct Spk {
    /// INFO entries, booleans kept as `yes`/`no`; embedded icons are in `icons`.
    pub info: BTreeMap<String, String>,
    /// PNG data by size: 72, 120, 256.
    pub icons: BTreeMap<String, Vec<u8>>,
    pub wizards: BTreeSet<String>,
    pub license: Option<String>,
    pub signature: Option<String>,
    pub conf_dependencies: Option<String>,
    pub conf_conflicts: Option<String>,
    pub conf_privilege: Option<String>,
    pub conf_resource: Option<String>,
}

/// Archive members by name; the last one wins when a name is repeated.
/// Also returns the offset just behind the last member.
fn members(data: &[u8]) -> std::io::Result<(BTreeMap<String, &[u8]>, usize)> {
    let mut out = BTreeMap::new();
    let mut end = 0;
    let mut archive = tar::Archive::new(Cursor::new(data));
    for entry in archive.entries()? {
        let entry = entry?;
        let start = entry.raw_file_position() as usize;
        let size = entry.header().entry_size()? as usize;
        let content = start
            .checked_add(size)
            .and_then(|stop| data.get(start..stop))
            .ok_or_else(|| std::io::Error::other("truncated archive"))?;
        let name = String::from_utf8_lossy(&entry.path_bytes())
            .trim_end_matches('/')
            .to_string();
        end = start + size.next_multiple_of(512);
        out.insert(name, content);
    }
    Ok((out, end))
}

fn text(raw: &[u8], what: &str) -> Result<String, ParseError> {
    match std::str::from_utf8(raw) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => err(format!("Wrong {what} encoding")),
    }
}

impl Spk {
    pub fn parse(data: &[u8]) -> Result<Spk, ParseError> {
        let Ok((files, _)) = members(data) else {
            return err("Invalid SPK");
        };
        if files.is_empty() {
            return err("Invalid SPK");
        }
        let Some(raw_info) = files.get("INFO") else {
            return err("Missing INFO file");
        };
        let Some(package_tgz) = files.get("package.tgz") else {
            return err("Missing package.tgz file");
        };

        let mut spk = Spk::default();
        if let Some(raw) = files.get("LICENSE") {
            spk.license = Some(text(raw, "LICENSE")?.trim().to_string());
        }
        if let Some(raw) = files.get(SIGNATURE) {
            if !raw.is_ascii() {
                return err(format!("Wrong {SIGNATURE} encoding"));
            }
            spk.signature = Some(text(raw, SIGNATURE)?.trim().to_string());
        }
        spk.parse_info(&text(raw_info, "INFO")?)?;

        if spk.info.get("support_conf_folder").is_some_and(|v| v == "yes") {
            if !files.contains_key("conf") {
                return err("Missing conf folder");
            }
            let ini = |name: &str| files.get(name).map(|raw| parse_ini(raw, name)).transpose();
            let json = |name: &str| files.get(name).map(|raw| parse_json(raw, name)).transpose();
            spk.conf_dependencies = ini("conf/PKG_DEPS")?;
            spk.conf_conflicts = ini("conf/PKG_CONX")?;
            spk.conf_privilege = json("conf/privilege")?;
            spk.conf_resource = json("conf/resource")?;
            if [
                &spk.conf_dependencies,
                &spk.conf_conflicts,
                &spk.conf_privilege,
                &spk.conf_resource,
            ]
            .iter()
            .all(|c| c.is_none())
            {
                return err("Empty conf folder");
            }
        }

        if let Some(expected) = spk.info.get("checksum")
            && format!("{:x}", md5::compute(package_tgz)) != *expected
        {
            return err("Checksum mismatch");
        }
        for (name, raw) in &files {
            if let Some(m) = FILE_ICON.captures(name) {
                let size = m.get(1).map_or("72", |s| s.as_str());
                spk.icons.insert(size.to_string(), raw.to_vec());
            }
            if let Some(m) = WIZARD.captures(name) {
                spk.wizards.insert(m[1].to_string());
            }
        }
        if !spk.icons.contains_key("72") {
            return err("Missing 72px icon");
        }
        Ok(spk)
    }

    fn parse_info(&mut self, info: &str) -> Result<(), ParseError> {
        for line in info.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Some(m) = INFO_LINE.captures(line) else {
                return err("Invalid INFO");
            };
            let (key, value) = (&m[1], &m[2]);
            if let Some(icon) = INFO_ICON.captures(key) {
                let size = icon.get(1).map_or("72", |s| s.as_str());
                match base64::engine::general_purpose::STANDARD.decode(value) {
                    Ok(png) => self.icons.insert(size.to_string(), png),
                    Err(_) => return err(format!("Invalid INFO icon: {key}")),
                };
                continue;
            }
            if BOOLEAN.contains(&key) && value != "yes" && value != "no" {
                return err(format!("Invalid INFO boolean: {key}"));
            }
            if key == "package" && !PACKAGE.is_match(value) {
                return err("Invalid INFO package");
            }
            self.info.insert(key.to_string(), value.to_string());
        }
        let missing: Vec<_> = REQUIRED.into_iter().filter(|k| !self.info.contains_key(*k)).collect();
        if !missing.is_empty() {
            return err(format!("Missing INFO: {}", missing.join(", ")));
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.info.get(key).map(String::as_str)
    }

    /// Startable unless INFO says no, as documented by Synology.
    pub fn startable(&self) -> bool {
        self.get("startable") != Some("no") && self.get("ctl_stop") != Some("no")
    }
}

/// Convert a `PKG_DEPS`-style INI file to JSON the way Python's ConfigParser
/// reads it: lower-case keys, `=` or `:` as separator, indented continuations.
fn parse_ini(raw: &[u8], name: &str) -> Result<String, ParseError> {
    let content = text(raw, name)?;
    let invalid = || ParseError(format!("Invalid {name}"));
    let mut defaults = Map::new();
    let mut sections: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut in_default = false;
    let mut last_key: Option<String> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        if let (true, Some(key)) = (indented, &last_key) {
            let section = if in_default {
                Some(&mut defaults)
            } else {
                sections.last_mut().map(|s| &mut s.1)
            };
            if let Some(Value::String(v)) = section.and_then(|s| s.get_mut(key)) {
                v.push('\n');
                v.push_str(trimmed);
            }
            continue;
        }
        if let Some(header) = trimmed.strip_prefix('[').and_then(|h| h.rfind(']').map(|i| &h[..i])) {
            in_default = header == "DEFAULT";
            last_key = None;
            if header.is_empty() || sections.iter().any(|(s, _)| s == header) {
                return Err(invalid());
            }
            if !in_default {
                sections.push((header.to_string(), Map::new()));
            }
            continue;
        }
        let (key, value) = trimmed.split_once(['=', ':']).ok_or_else(invalid)?;
        let key = key.trim().to_lowercase();
        let section = if in_default {
            &mut defaults
        } else {
            &mut sections.last_mut().ok_or_else(invalid)?.1
        };
        if key.is_empty() || section.insert(key.clone(), Value::from(value.trim())).is_some() {
            return Err(invalid());
        }
        last_key = Some(key);
    }
    let out: Map<String, Value> = sections
        .into_iter()
        .map(|(name, values)| {
            let mut merged = defaults.clone();
            merged.extend(values);
            (name, Value::Object(merged))
        })
        .collect();
    Ok(Value::Object(out).to_string())
}

fn parse_json(raw: &[u8], name: &str) -> Result<String, ParseError> {
    let content = text(raw, name)?;
    match serde_json::from_str::<Value>(&content) {
        Ok(_) => Ok(content),
        Err(_) => err(format!("File {name} is not valid JSON")),
    }
}

/// The bytes Synology signs: selected members concatenated in a fixed order.
fn signed_content(data: &[u8]) -> AnyResult<Vec<u8>> {
    let (files, _) = members(data)?;
    let mut out = Vec::new();
    let mut add = |matches: &dyn Fn(&str) -> bool| {
        for (_, raw) in files.iter().filter(|(name, _)| matches(name)) {
            out.extend_from_slice(raw);
        }
    };
    add(&|n| n == "INFO");
    add(&|n| n == "LICENSE");
    add(&|n| FILE_ICON.is_match(n));
    add(&|n| WIZARD.is_match(n));
    add(&|n| n.starts_with("conf/"));
    add(&|n| n == "package.tgz");
    add(&|n| n.starts_with("scripts/"));
    Ok(out)
}

fn detached_signature(plaintext: &[u8], key: &openpgp::Cert) -> AnyResult<Vec<u8>> {
    let policy = openpgp::policy::StandardPolicy::new();
    let keypair = key
        .keys()
        .unencrypted_secret()
        .with_policy(&policy, None)
        .supported()
        .alive()
        .revoked(false)
        .for_signing()
        .next()
        .context("no usable signing key")?
        .key()
        .clone()
        .into_keypair()?;
    let mut out = Vec::new();
    let message = Armorer::new(Message::new(&mut out))
        .kind(openpgp::armor::Kind::Signature)
        .build()?;
    let mut signer = Signer::new(message, keypair).detached().build()?;
    signer.write_all(plaintext)?;
    signer.finalize()?;
    Ok(out)
}

/// Sign an archive, have the signature timestamped by Synology and append it.
pub async fn sign(data: Vec<u8>, key_path: &str, timestamp_url: &str) -> AnyResult<Vec<u8>> {
    let key = openpgp::Cert::from_file(key_path).context("Failed to read signing key")?;
    let (data, signature) = actix_web::web::block(move || -> AnyResult<_> {
        let signature = detached_signature(&signed_content(&data)?, &key)?;
        Ok((data, signature))
    })
    .await??;

    let mut body = b"--X-BOUNDARY\r\nContent-Disposition: form-data; name=\"file\"; filename=\"file\"\r\n\r\n".to_vec();
    body.extend_from_slice(&signature);
    body.extend_from_slice(b"\r\n--X-BOUNDARY--\r\n");
    let client = awc::Client::builder()
        .connector(awc::Connector::new().rustls(std::sync::Arc::new(crate::utils::rustls_client_config())))
        .timeout(std::time::Duration::from_secs(5))
        .finish();
    let mut response = client
        .post(timestamp_url)
        .insert_header(("Content-Type", "multipart/form-data; boundary=X-BOUNDARY"))
        .send_body(body)
        .await
        .map_err(|e| anyhow::anyhow!("Timestamp server did not respond: {e}"))?;
    if response.status() != 200 {
        bail!(
            "Timestamp server returned with status code {}",
            response.status().as_u16()
        );
    }
    let stamped = response.body().await?;
    if !stamped.is_ascii() || openpgp::PacketPile::from_bytes(&stamped).is_err() {
        bail!("Timestamp server did not return a signature");
    }
    append_signature(data, &stamped)
}

fn append_signature(mut data: Vec<u8>, signature: &[u8]) -> AnyResult<Vec<u8>> {
    let (files, end) = members(&data)?;
    if files.contains_key(SIGNATURE) {
        bail!("Already signed");
    }
    data.truncate(end);
    data.resize(end, 0);
    let mut header = tar::Header::new_ustar();
    header.set_size(signature.len() as u64);
    header.set_mode(0o644);
    header.set_mtime(chrono::Utc::now().timestamp() as u64);
    let mut builder = tar::Builder::new(data);
    builder.append_data(&mut header, SIGNATURE, signature)?;
    Ok(builder.into_inner()?)
}

/// Remove the signature, leaving every other member untouched.
pub fn unsign(data: &[u8]) -> AnyResult<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let mut found = false;
    let mut archive = tar::Archive::new(Cursor::new(data));
    let mut copied = 0;
    for entry in archive.entries()? {
        let entry = entry?;
        let end = entry.raw_file_position() as usize + (entry.header().entry_size()? as usize).next_multiple_of(512);
        // everything from the end of the previous member belongs to this one,
        // including long-name headers
        if entry.path_bytes().as_ref() == SIGNATURE.as_bytes() {
            found = true;
        } else {
            out.extend_from_slice(data.get(copied..end).context("truncated archive")?);
        }
        copied = end;
    }
    if !found {
        bail!("Not signed");
    }
    out.extend_from_slice(&[0; 1024]);
    Ok(out)
}

/// Read a whole file into memory.
pub fn read(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)?.read_to_end(&mut data)?;
    Ok(data)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const INFO: &str = "package=\"demo\"\nversion=\"1.2-3\"\narch=\"apollolake\"\ndisplayname=\"Demo\"\ndescription=\"A demo\"\nos_min_ver=\"7.0-40000\"\n";

    pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, content) in files {
            let mut h = tar::Header::new_ustar();
            h.set_size(content.len() as u64);
            h.set_mode(0o644);
            if name.ends_with('/') {
                h.set_entry_type(tar::EntryType::Directory);
            }
            b.append_data(&mut h, name, *content).unwrap();
        }
        b.into_inner().unwrap()
    }
    fn demo(info: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut files: Vec<(&str, &[u8])> = vec![
            ("INFO", info.as_bytes()),
            ("package.tgz", b"tgz"),
            ("PACKAGE_ICON.PNG", b"png"),
        ];
        files.extend_from_slice(extra);
        archive(&files)
    }
    fn message(data: &[u8]) -> String {
        Spk::parse(data).unwrap_err().0
    }

    #[test]
    fn parses_a_package() {
        let info = format!("{INFO}startable=\"no\"\npackage_icon_256=\"cG5n\"\n");
        let files: &[(&str, &[u8])] = &[
            ("LICENSE", b" MIT \n"),
            ("WIZARD_UIFILES/", b""),
            ("WIZARD_UIFILES/install_uifile_fre.sh", b"x"),
        ];
        let spk = Spk::parse(&demo(&info, files)).unwrap();
        assert_eq!(spk.get("package"), Some("demo"));
        assert_eq!(spk.license.as_deref(), Some("MIT"));
        assert_eq!(spk.icons["256"], b"png");
        assert!(spk.wizards.contains("install") && !spk.wizards.contains("upgrade"));
        assert!(!spk.startable());
    }

    #[test]
    fn rejects_malformed_packages() {
        assert_eq!(message(b"not a tar"), "Invalid SPK");
        assert_eq!(message(&archive(&[("package.tgz", b"")])), "Missing INFO file");
        assert_eq!(message(&archive(&[("INFO", b"")])), "Missing package.tgz file");
        assert_eq!(message(&demo("nonsense", &[])), "Invalid INFO");
        assert_eq!(message(&demo("package=\"../x\"", &[])), "Invalid INFO package");
        assert_eq!(
            message(&demo("startable=\"maybe\"", &[])),
            "Invalid INFO boolean: startable"
        );
        assert!(message(&demo("package=\"demo\"", &[])).starts_with("Missing INFO: version"));
        assert_eq!(
            message(&demo(&format!("{INFO}checksum=\"0\""), &[])),
            "Checksum mismatch"
        );
        assert_eq!(
            message(&demo(&format!("{INFO}support_conf_folder=\"yes\""), &[])),
            "Missing conf folder"
        );
    }

    #[test]
    fn reads_conf_files_like_configparser() {
        let info = format!("{INFO}support_conf_folder=\"yes\"");
        let deps = b"# c\n[git]\nDSM_min_ver=6.0\npkg_min_ver: 2.0\n[perl]\n";
        let spk = Spk::parse(&demo(&info, &[("conf/", b""), ("conf/PKG_DEPS", deps)])).unwrap();
        let expected = r#"{"git":{"dsm_min_ver":"6.0","pkg_min_ver":"2.0"},"perl":{}}"#;
        assert_eq!(spk.conf_dependencies.as_deref(), Some(expected));
        assert_eq!(
            message(&demo(&info, &[("conf/", b""), ("conf/PKG_DEPS", b"a=1")])),
            "Invalid conf/PKG_DEPS"
        );
    }

    #[test]
    fn signature_round_trip() {
        let original = demo(INFO, &[]);
        let signed = append_signature(original.clone(), b"SIG").unwrap();
        assert_eq!(Spk::parse(&signed).unwrap().signature.as_deref(), Some("SIG"));
        assert!(append_signature(signed.clone(), b"SIG").is_err());
        let unsigned = unsign(&signed).unwrap();
        assert_eq!(Spk::parse(&unsigned).unwrap().signature, None);
        assert_eq!(members(&unsigned).unwrap().0, members(&original).unwrap().0);
        assert!(unsign(&unsigned).is_err());
    }

    #[test]
    fn signed_content_order() {
        let data = archive(&[
            ("scripts/b", b"6"),
            ("scripts/a", b"5"),
            ("package.tgz", b"4"),
            ("conf/x", b"3"),
            ("PACKAGE_ICON.PNG", b"2"),
            ("LICENSE", b"1"),
            ("INFO", b"0"),
            ("other", b"z"),
        ]);
        assert_eq!(signed_content(&data).unwrap(), b"0123456");
    }
}
