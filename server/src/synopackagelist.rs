extern crate serde_with;
use crate::models::*;
use crate::DbConn;
use crate::{Db64, Db8, URL};
use anyhow::Result;
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct SynoResponse {
    keyrings: Option<Vec<String>>,
    packages: Vec<Package>,
}
impl SynoResponse {
    fn set_key(&mut self, key: &str) -> &Self {
        let mut k = self.keyrings.clone().unwrap_or_default();
        k.push(key.to_string());
        self.keyrings = Some(k);
        self
    }
}

#[serde_with::skip_serializing_none]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Package {
    // #[serde(skip_serializing_if = "is_false")]
    pub beta: Option<bool>,
    pub changelog: Option<String>,
    pub conflictpkgs: Option<String>,
    pub deppkgs: Option<String>,
    pub desc: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub snapshot: Vec<String>,
    pub distributor: Option<String>,
    pub distributor_url: Option<String>,
    pub dname: Option<String>,
    pub download_count: usize,
    pub link: String,
    pub maintainer: Option<String>,
    pub maintainer_url: Option<String>,
    pub package: String,
    pub qinst: bool,
    pub qstart: bool,
    pub qupgrade: bool,
    pub recent_download_count: usize,
    pub report_url: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thumbnail: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thumbnail_retina: Vec<String>,
    pub version: String,
    pub md5: Option<String>,
    pub size: Option<i32>,
    pub startable: Option<String>,
}

impl Package {
    fn new(
        beta: Option<bool>,
        changelog: Option<String>,
        conflictpkgs: Option<String>,
        deppkgs: Option<String>,
        desc: Option<String>,
        distributor: Option<String>,
        distributor_url: Option<String>,
        dname: Option<String>,
        link: String,
        maintainer: Option<String>,
        maintainer_url: Option<String>,
        package: String,
        qinst: bool,
        qstart: bool,
        qupgrade: bool,
        version: String,
        md5: Option<String>,
        size: Option<i32>,
    ) -> Self {
        Package {
            beta,
            changelog,
            conflictpkgs,
            deppkgs,
            desc,
            snapshot: Vec::new(),
            distributor,
            distributor_url,
            dname,
            download_count: 0,
            link,
            maintainer,
            maintainer_url,
            package,
            qinst,
            qstart,
            qupgrade,
            recent_download_count: 0,
            report_url: None,
            thumbnail: Vec::new(),
            thumbnail_retina: Vec::new(),
            version,
            md5,
            size,
            startable: None,
        }
    }
}

impl Default for Package {
    fn default() -> Self {
        Package {
            beta: None,
            changelog: None,
            conflictpkgs: None,
            deppkgs: None,
            desc: None,
            snapshot: Vec::new(),
            distributor: None,
            distributor_url: None,
            dname: None,
            download_count: 0,
            link: String::new(),
            maintainer: None,
            maintainer_url: None,
            package: String::new(),
            qinst: false,
            qstart: false,
            qupgrade: true,
            recent_download_count: 0,
            report_url: None,
            thumbnail: Vec::new(),
            thumbnail_retina: Vec::new(),
            version: String::new(),
            md5: None,
            size: None,
            startable: None,
        }
    }
}

pub fn get_packages_for_device_lang(
    conn: &mut DbConn,
    keyring: Option<&str>,
    lang: &str,
    arch: &str,
    build: Db64,
    package_update_channel: &Option<String>,
    major: Db8,
    micro: Db8,
    minor: Db8,
) -> Result<SynoResponse> {
    // DSM 7+ (build >= 40000) never serves beta packages
    let mut beta = false;
    if build < 40000 {
        if let Some(package_update_channel) = package_update_channel {
            if package_update_channel == "beta" {
                beta = true;
            }
        }
    }

    let mut sr = SynoResponse {
        packages: Vec::new(),
        ..Default::default()
    };
    // DSM 5/6 only (5004 ≤ build < 40000); DSM 7+ dropped keyrings
    if let Some(keyring) = keyring {
        if build >= 5004 && build < 40000 {
            sr.set_key(keyring);
        }
    }

    let packages = DbPackage::get_packages(lang, arch, build, beta, major, micro, minor, conn)?;

    for package in packages.iter() {
        #[cfg(feature = "postgres")] // ToDo enum is not yet fully supported
        let retina_icons = Vec::new();
        #[cfg(any(feature = "mysql", feature = "sqlite"))]
        let retina_icons = DbIcon::retina_from_version(package.version_id, &conn)
            .iter()
            .map(|icon| format!("{}/{}", *URL, icon.path.clone()))
            .collect::<Vec<_>>();

        let beta_package = match package.beta {
            false => None,
            true => Some(true),
        };

        // url encode the [ ]<> from the package link
        let package_link = package.link.clone().unwrap_or_default();
        const FRAGMENT: &AsciiSet = &CONTROLS.add(b' ').add(b'[').add(b']').add(b'<').add(b'>');
        let package_link_urlencoded: String = utf8_percent_encode(&package_link, FRAGMENT).to_string();

        // construct package reply object
        let mut p = Package::new(
            beta_package,
            package.changelog.clone(),
            package.conflictpkgs.clone(),
            package.deppkgs.clone(),
            package.desc.clone(),
            package.distributor.clone().filter(|s| !s.is_empty()),
            package.distributor_url.clone().filter(|s| !s.is_empty()),
            package.dname.clone(),
            format!("{}/{}", *URL, package_link_urlencoded),
            package.maintainer.clone().filter(|s| !s.is_empty()),
            package.maintainer_url.clone().filter(|s| !s.is_empty()),
            package.package.clone(),
            package.qinst.unwrap_or(false),
            package.qstart.unwrap_or(false),
            package.qupgrade.unwrap_or(false),
            format!("{}-{}", package.upstream_version, package.revision),
            package.md5.clone(),
            package.size,
        );
        #[cfg(feature = "postgres")]
        {
            p.download_count = package.download_count as usize;
            p.recent_download_count = package.recent_download_count as usize;
        }
        p.startable = package.startable_raw.map(|s| if s { "yes".to_string() } else { "no".to_string() });
        p.report_url = package.report_url.clone();
        p.thumbnail = DbIcon::paths(DbIcon::from_version(package.version_id, conn));
        p.thumbnail_retina = retina_icons;
        p.snapshot = DbScreenshot::from_package(package.package_id, conn)
            .iter()
            .map(|screenshot| format!("{}/{}", *URL, screenshot.path.clone()))
            .collect::<Vec<_>>();
        sr.packages.push(p);
    }
    // sr.packages.push(Package::default());
    Ok(sr)
}
