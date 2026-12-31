//! S3-compatible object storage, enabled with `STORAGE_TYPE=s3`.

use crate::*;
use anyhow::{Context, Result, bail};
use s3::Region;
use s3::bucket::Bucket;
use s3::creds::Credentials;

pub fn enabled() -> bool {
    *STORAGE_TYPE == "s3"
        && [
            &*STORAGE_S3_API,
            &*STORAGE_S3_REGION,
            &*STORAGE_S3_BUCKET,
            &*STORAGE_S3_ID,
            &*STORAGE_S3_SECRET_KEY,
        ]
        .iter()
        .all(|v| !v.is_empty())
}

pub fn bucket(name: &str) -> Result<Bucket> {
    let region = Region::Custom {
        region: STORAGE_S3_REGION.to_string(),
        endpoint: STORAGE_S3_API.to_string(),
    };
    let credentials = Credentials::new(Some(&STORAGE_S3_ID), Some(&STORAGE_S3_SECRET_KEY), None, None, None)?;
    Ok(Bucket::new(name, region, credentials)?.with_path_style())
}

fn packages() -> Result<Bucket> {
    if !enabled() {
        bail!("Object storage is not configured");
    }
    bucket(&STORAGE_S3_BUCKET)
}

pub fn check(status: u16, what: &str) -> Result<()> {
    if !(200..300).contains(&status) {
        bail!("Object storage: {what} returned status {status}");
    }
    Ok(())
}

pub async fn put(path: &str, content: &[u8]) -> Result<()> {
    let response = packages()?
        .put_object(path, content)
        .await
        .context("Upload to object storage failed")?;
    check(response.status_code(), "upload")
}

pub async fn get(path: &str) -> Result<Vec<u8>> {
    let response = packages()?
        .get_object(path)
        .await
        .context("Download from object storage failed")?;
    check(response.status_code(), "download")?;
    Ok(response.to_vec())
}

pub async fn delete(path: &str) -> Result<()> {
    let response = packages()?
        .delete_object(path)
        .await
        .context("Delete from object storage failed")?;
    check(response.status_code(), "delete")
}
