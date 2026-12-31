//! `ruspk ingest-logs`: turn CDN access logs into download statistics.
//!
//! Logs are JSON lines, optionally gzipped, read from the S3 bucket
//! `LOGS_S3_BUCKET` or from a directory given on the command line. Files are
//! deleted once their downloads are committed, so run this from one place only.

use crate::{Connection, filestorage, kernel};
use anyhow::{Context, Result};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use diesel::Connection as _;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Date, Integer, Nullable, Text};
use percent_encoding::percent_decode_str;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;

#[derive(Debug, PartialEq, Eq, Hash, Clone)]
struct Download {
    path: String,
    /// Device details; both are missing for downloads outside Package Center.
    device: Option<(String, i32)>,
    target_firmware: Option<i32>,
    noarch: bool,
    date: NaiveDate,
}

fn parse_date(timestamp: &str) -> Option<NaiveDate> {
    // the calendar day as written, like spkrepo, not converted to UTC
    DateTime::parse_from_rfc3339(timestamp)
        .map(|d| d.naive_local().date())
        .or_else(|_| DateTime::parse_from_str(timestamp, "%Y-%m-%dT%H:%M:%S%z").map(|d| d.naive_local().date()))
        .or_else(|_| timestamp.parse::<NaiveDateTime>().map(|d| d.date()))
        .or_else(|_| timestamp.parse::<NaiveDate>())
        .ok()
}

/// A log line, if it stands for one complete download of an archive.
fn parse_line(line: &str, today: NaiveDate) -> Option<Download> {
    let record: Value = serde_json::from_str(line.trim()).ok()?;
    let text = |key: &str| record[key].as_str().unwrap_or_default();
    let path = text("url").split('?').next()?;
    if !path.ends_with(".spk") {
        return None;
    }
    // resumed downloads were already counted when they started
    let range = text("range");
    let countable = match record["response_status"].as_i64()? {
        200 => true,
        206 => range.is_empty() || range.starts_with("bytes=0-"),
        _ => false,
    };
    if !countable {
        return None;
    }
    let path = percent_decode_str(path)
        .decode_utf8_lossy()
        .trim_start_matches('/')
        .to_string();
    let build = record["build"]
        .as_i64()
        .and_then(|b| i32::try_from(b).ok())
        .or_else(|| text("build").parse().ok());
    let device = build
        .filter(|b| *b != 0)
        .filter(|_| !text("arch").is_empty())
        .map(|b| (text("arch").to_string(), b));
    let (target_firmware, noarch) = kernel::parse_filename_target(path.rsplit('/').next()?);
    let date = parse_date(text("timestamp")).unwrap_or(today);
    Some(Download {
        path,
        device,
        target_firmware,
        noarch,
        date,
    })
}

fn count(content: &[u8], gzipped: bool, counts: &mut HashMap<Download, i64>) -> Result<()> {
    let mut plain = Vec::new();
    if gzipped {
        flate2::read::MultiGzDecoder::new(content).read_to_end(&mut plain)?;
    } else {
        plain.extend_from_slice(content);
    }
    let today = Utc::now().date_naive();
    for line in plain.split(|b| *b == b'\n').filter_map(|l| std::str::from_utf8(l).ok()) {
        if let Some(download) = parse_line(line, today) {
            *counts.entry(download).or_default() += 1;
        }
    }
    Ok(())
}

/// Add the counts to the database. Returns how many belonged to no known build.
fn store(conn: &mut Connection, counts: &HashMap<Download, i64>) -> Result<i64> {
    let mut unknown = 0;
    conn.transaction(|conn| {
        for (d, count) in counts {
            let rows = sql_query(
                "INSERT INTO download_stat (package_id, build_id, architecture_id, firmware_build, target_firmware_build,
                                            target_noarch, download_source, date, count)
                 SELECT v.package_id, b.id, (SELECT id FROM architecture WHERE code = $2), $3, $4, $5,
                        $6::download_source, $7, $8::int
                 FROM build b JOIN version v ON v.id = b.version_id WHERE b.path = $1 LIMIT 1
                 ON CONFLICT ON CONSTRAINT uq_download_stat DO UPDATE
                 SET count = download_stat.count + excluded.count, target_noarch = excluded.target_noarch",
            )
            .bind::<Text, _>(&d.path)
            .bind::<Nullable<Text>, _>(d.device.as_ref().map(|(arch, _)| kernel::arch_from_syno(arch)))
            .bind::<Nullable<Integer>, _>(d.device.as_ref().map(|(_, build)| *build))
            .bind::<Nullable<Integer>, _>(d.target_firmware)
            .bind::<Bool, _>(d.noarch)
            .bind::<Text, _>(if d.device.is_some() { "catalog" } else { "manual" })
            .bind::<Date, _>(d.date)
            .bind::<BigInt, _>(count)
            .execute(conn)?;
            if rows == 0 {
                unknown += count;
            }
        }
        anyhow::Ok(())
    })?;
    Ok(unknown)
}

enum Source {
    Directory(std::path::PathBuf),
    Bucket(Box<s3::Bucket>, String),
}

impl Source {
    async fn list(&self) -> Result<Vec<String>> {
        match self {
            Source::Directory(dir) => {
                let mut names = Vec::new();
                for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
                    let entry = entry?;
                    if entry.file_type()?.is_file() {
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                }
                Ok(names)
            }
            Source::Bucket(bucket, prefix) => {
                let pages = bucket
                    .list(prefix.clone(), None)
                    .await
                    .context("cannot list log bucket")?;
                Ok(pages.into_iter().flat_map(|p| p.contents).map(|o| o.key).collect())
            }
        }
    }
    async fn read(&self, name: &str) -> Result<Vec<u8>> {
        match self {
            Source::Directory(dir) => Ok(std::fs::read(dir.join(name))?),
            Source::Bucket(bucket, _) => {
                let response = bucket.get_object(name).await?;
                filestorage::check(response.status_code(), "reading a log")?;
                Ok(response.to_vec())
            }
        }
    }
    async fn delete(&self, name: &str) -> Result<()> {
        match self {
            Source::Directory(dir) => Ok(std::fs::remove_file(dir.join(name))?),
            Source::Bucket(bucket, _) => {
                filestorage::check(bucket.delete_object(name).await?.status_code(), "deleting a log")
            }
        }
    }
}

pub async fn run(conn: &mut Connection, directory: Option<String>) -> Result<()> {
    let source = match directory {
        Some(directory) => Source::Directory(directory.into()),
        None => {
            let name = std::env::var("LOGS_S3_BUCKET").context("set LOGS_S3_BUCKET or pass a directory")?;
            let prefix = std::env::var("LOGS_S3_PREFIX").unwrap_or_else(|_| "logs/".to_string());
            Source::Bucket(Box::new(filestorage::bucket(&name)?), prefix)
        }
    };

    let mut counts = HashMap::new();
    let mut done = Vec::new();
    for name in source.list().await? {
        // count into a copy first, so a broken file adds nothing
        let mut file_counts = HashMap::new();
        let result = match source.read(&name).await {
            Ok(content) => count(&content, name.ends_with(".gz"), &mut file_counts),
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => {
                file_counts
                    .into_iter()
                    .for_each(|(d, n)| *counts.entry(d).or_default() += n);
                done.push(name);
            }
            Err(e) => error!("skipping {name}: {e:?}"),
        }
    }
    let unknown = store(conn, &counts)?;
    for name in &done {
        if let Err(e) = source.delete(name).await {
            error!("{name} was counted but could not be deleted and will be counted again: {e:?}");
        }
    }
    sql_query("REFRESH MATERIALIZED VIEW package_download_counts").execute(conn)?;
    info!(
        "Counted {} downloads from {} files, {unknown} of unknown builds",
        counts.values().sum::<i64>(),
        done.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<Download> {
        parse_line(line, NaiveDate::from_ymd_opt(2026, 1, 2).unwrap())
    }

    #[test]
    fn catalog_download() {
        let line = r#"{"url":"/git/4/git.v4.f42661%5Bx64%5D.spk?arch=x64&build=1","response_status":200,"arch":"x64","build":"72806","timestamp":"2026-03-04T23:30:00+0000"}"#;
        let d = parse(line).unwrap();
        assert_eq!(d.path, "git/4/git.v4.f42661[x64].spk");
        assert_eq!(d.device, Some(("x64".to_string(), 72806)));
        assert_eq!((d.target_firmware, d.noarch), (Some(42661), false));
        assert_eq!(d.date.to_string(), "2026-03-04");
    }

    #[test]
    fn manual_download_drops_partial_device_details() {
        let d = parse(r#"{"url":"/a/1/a.v1.f1[noarch].spk","response_status":200,"arch":"x64","build":""}"#).unwrap();
        assert_eq!(d.device, None);
        assert!(d.noarch);
        assert_eq!(d.date.to_string(), "2026-01-02");
    }

    #[test]
    fn ignores_everything_else() {
        let record = |url: &str, status: u32, range: &str| {
            parse(&format!(
                r#"{{"url":"{url}","response_status":{status},"range":"{range}"}}"#
            ))
            .is_some()
        };
        assert!(record("/a.spk", 206, "bytes=0-100"));
        assert!(!record("/a.spk", 206, "bytes=100-"));
        assert!(!record("/a.spk", 404, ""));
        assert!(!record("/icon.png", 200, ""));
        assert!(parse("not json").is_none());
        assert!(parse("[1]").is_none());
    }
}
