use super::{CacheError, SourceCache, directory_bytes, http_agent};
use crate::{GeodataError, directory::write_temporary};
use std::{
    fs,
    io::{Cursor, Read},
    path::PathBuf,
    time::Duration,
};

const GEONAMES_BASE: &str = "https://download.geonames.org/export/dump/";
const GEONAMES_URL: &str = "https://download.geonames.org/export/dump/cities15000.zip";
const REGION_MEMBERS: [&str; 2] = ["admin1CodesASCII.txt", "admin2Codes.txt"];
const CITY_MEMBER: &str = "cities15000.txt";
const MAX_ARCHIVE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 64 * 1024 * 1024;

impl SourceCache {
    /// Fetch the city labels used at match creation. The mutable GeoNames
    /// export is independent of the content-locked sources used to build maps.
    pub fn acquire_city_gazetteer(&self) -> Result<PathBuf, GeodataError> {
        let cities = self.acquire_cities()?;
        // The region names label provinces; they come from the same export.
        for member in REGION_MEMBERS {
            self.acquire_region_names(member)?;
        }
        Ok(cities)
    }

    fn acquire_region_names(&self, member: &str) -> Result<(), GeodataError> {
        let destination = self.root.join(member);
        if fs::metadata(&destination).is_ok_and(|metadata| {
            metadata.is_file() && (1..=MAX_TEXT_BYTES).contains(&metadata.len())
        }) {
            return Ok(());
        }
        let agent = http_agent(Some(Duration::from_secs(30)));
        let mut response = agent
            .get(&format!("{GEONAMES_BASE}{member}"))
            .call()
            .map_err(|error| CacheError::Download(error.to_string()))?;
        if response.status().as_u16() != 200 {
            return Err(CacheError::Download(format!(
                "unexpected GeoNames status {}",
                response.status()
            ))
            .into());
        }
        let limit = MAX_TEXT_BYTES.min(self.policy.job_acquisition_budget_bytes);
        let mut text = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(limit + 1)
            .read_to_end(&mut text)?;
        if text.len() as u64 > limit {
            return Err(
                CacheError::Budget("GeoNames region names exceed the download limit").into(),
            );
        }
        check_region_names(&text)?;
        if directory_bytes(&self.root)?.saturating_add(text.len() as u64)
            > self.policy.cache_quota_bytes
        {
            return Err(CacheError::Budget(
                "GeoNames region names exceed the remaining cache quota",
            )
            .into());
        }
        let temporary = write_temporary(&destination, &text)?;
        if let Err(error) = fs::rename(&temporary, &destination) {
            let _ = fs::remove_file(temporary);
            return Err(error.into());
        }
        Ok(())
    }

    fn acquire_cities(&self) -> Result<PathBuf, GeodataError> {
        let destination = self.root.join(CITY_MEMBER);
        if fs::metadata(&destination).is_ok_and(|metadata| {
            metadata.is_file() && (1..=MAX_TEXT_BYTES).contains(&metadata.len())
        }) {
            return Ok(destination);
        }

        let agent = http_agent(Some(Duration::from_secs(30)));
        let mut response = agent
            .get(GEONAMES_URL)
            .call()
            .map_err(|error| CacheError::Download(error.to_string()))?;
        if response.status().as_u16() != 200 {
            return Err(CacheError::Download(format!(
                "unexpected GeoNames status {}",
                response.status()
            ))
            .into());
        }
        let download_limit = MAX_ARCHIVE_BYTES.min(self.policy.job_acquisition_budget_bytes);
        let mut archive = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(download_limit + 1)
            .read_to_end(&mut archive)?;
        if archive.len() as u64 > download_limit {
            return Err(CacheError::Budget("GeoNames archive exceeds the download limit").into());
        }
        let text = unzip_cities(&archive, MAX_TEXT_BYTES)?;
        if directory_bytes(&self.root)?.saturating_add(text.len() as u64)
            > self.policy.cache_quota_bytes
        {
            return Err(
                CacheError::Budget("GeoNames gazetteer exceeds the remaining cache quota").into(),
            );
        }
        let temporary = write_temporary(&destination, &text)?;
        if let Err(error) = fs::rename(&temporary, &destination) {
            let _ = fs::remove_file(temporary);
            return Err(error.into());
        }
        Ok(destination)
    }
}

/// Every record is `code<TAB>name<TAB>ascii name<TAB>geoname id`.
fn check_region_names(text: &[u8]) -> Result<(), GeodataError> {
    let source = std::str::from_utf8(text)
        .map_err(|_| CacheError::Integrity("GeoNames region names are not UTF-8"))?;
    if !source.lines().any(|line| {
        let mut fields = line.split('\t');
        fields.next().is_some_and(|code| code.contains('.')) && fields.next().is_some()
    }) {
        return Err(CacheError::Integrity("GeoNames region names contain no records").into());
    }
    Ok(())
}

fn unzip_cities(archive: &[u8], limit: u64) -> Result<Vec<u8>, GeodataError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))
        .map_err(|_| CacheError::Integrity("invalid GeoNames ZIP archive"))?;
    let member = zip
        .by_name(CITY_MEMBER)
        .map_err(|_| CacheError::Integrity("GeoNames archive has no cities15000.txt member"))?;
    if !(1..=limit).contains(&member.size()) {
        return Err(CacheError::Integrity("GeoNames gazetteer has an invalid size").into());
    }
    let mut text = Vec::new();
    member.take(limit + 1).read_to_end(&mut text)?;
    if text.len() as u64 > limit {
        return Err(CacheError::Integrity("GeoNames gazetteer exceeds the text limit").into());
    }
    let source = std::str::from_utf8(&text)
        .map_err(|_| CacheError::Integrity("GeoNames gazetteer is not UTF-8"))?;
    if !source.lines().any(|line| {
        line.split('\t')
            .nth(14)
            .is_some_and(|population| population.parse::<u64>().is_ok())
    }) {
        return Err(CacheError::Integrity("GeoNames gazetteer contains no city records").into());
    }
    Ok(text)
}

#[cfg(test)]
#[path = "../tests/cities.rs"]
mod tests;
