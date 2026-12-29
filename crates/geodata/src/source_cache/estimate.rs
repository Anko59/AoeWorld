use super::{CacheError, SourceCache, directory_bytes};
use crate::KnownSource;
use std::collections::BTreeSet;

/// A bounded, offline cache estimate for an allowlisted acquisition batch.
/// Cached static sources are hash-verified; dynamic catalog entries are
/// recognized through their recorded provider-verified lock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AcquisitionEstimate {
    pub source_count: usize,
    pub cached_bytes: u64,
    pub download_bytes: u64,
}

impl SourceCache {
    /// Estimates a complete allowlisted batch before any source transfer is
    /// started. It rejects duplicates and a total transfer beyond the job or
    /// cache budgets instead of beginning a partial acquisition.
    pub fn estimate_known_acquisition(
        &self,
        sources: &[KnownSource],
    ) -> Result<AcquisitionEstimate, CacheError> {
        let mut identifiers = BTreeSet::new();
        let mut cached_bytes = 0_u64;
        let mut download_bytes = 0_u64;
        for source in sources {
            if source.id.is_empty()
                || source.bytes == 0
                || !source.provider.permits(&source.url)
                || !source.has_valid_acquisition_policy()
                || !identifiers.insert(source.id.as_str())
            {
                return Err(CacheError::InvalidLock(
                    "acquisition estimate has an invalid or duplicate source",
                ));
            }
            let cached = if let Some(lock) = source.cache_lock() {
                self.is_verified(&lock)?
            } else {
                self.known_lock(&source.id)?.is_some_and(|lock| {
                    lock.provider == source.provider
                        && lock.release == source.release
                        && lock.url == source.url
                        && lock.bytes == source.bytes
                        && lock.native_resolution == source.native_resolution
                        && lock.crs == source.crs
                        && lock.vertical_datum == source.vertical_datum
                        && lock.license_reference == source.license_reference
                })
            };
            let target = if cached {
                &mut cached_bytes
            } else {
                &mut download_bytes
            };
            *target = target
                .checked_add(source.bytes)
                .ok_or(CacheError::Integrity("acquisition estimate overflow"))?;
        }
        if download_bytes > self.policy.job_acquisition_budget_bytes {
            return Err(CacheError::Budget(
                "estimated transfer exceeds the per-job acquisition budget",
            ));
        }
        let usage = directory_bytes(&self.root)?;
        if usage.saturating_add(download_bytes) > self.policy.cache_quota_bytes {
            return Err(CacheError::Budget(
                "estimated transfer exceeds the remaining cache quota",
            ));
        }
        Ok(AcquisitionEstimate {
            source_count: sources.len(),
            cached_bytes,
            download_bytes,
        })
    }
}
