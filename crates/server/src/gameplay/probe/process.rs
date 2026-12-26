//! Process pages and glibc accounting are separate views. File and shmem
//! pages can back the same navigation snapshots whose lengths are reported
//! by the map store. Arena space also includes nonresident pages.
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct Process {
    pub(super) rss_bytes: u64,
    peak_rss_bytes: Option<u64>,
    pub(super) anonymous_bytes: u64,
    pub(super) file_bytes: u64,
    pub(super) shared_memory_bytes: u64,
    swap_bytes: Option<u64>,
    threads: Option<u64>,
    allocator: Option<Allocator>,
}

#[derive(Debug, Serialize)]
struct Allocator {
    arenas: usize,
    arena_bytes: usize,
    mmap_bytes: usize,
    free_in_arenas_bytes: usize,
    /// Includes bookkeeping and per-thread caches. This is a capacity,
    /// and is not constrained by RSS.
    allocated_estimate_bytes: usize,
}

pub(super) fn sample() -> Option<Process> {
    let mut process = parse_status(&std::fs::read_to_string("/proc/self/status").ok()?)?;
    process.allocator = allocator();
    Some(process)
}

pub(super) fn parse_status(status: &str) -> Option<Process> {
    let field = |key| {
        status.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            (name == key).then(|| value.trim())
        })
    };
    let bytes = |key| {
        field(key)?
            .strip_suffix(" kB")?
            .trim()
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    Some(Process {
        rss_bytes: bytes("VmRSS")?,
        peak_rss_bytes: bytes("VmHWM"),
        anonymous_bytes: bytes("RssAnon")?,
        file_bytes: bytes("RssFile")?,
        shared_memory_bytes: bytes("RssShmem")?,
        swap_bytes: bytes("VmSwap"),
        threads: field("Threads").and_then(|v| v.parse().ok()),
        allocator: None,
    })
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn allocator() -> Option<Allocator> {
    use malloc_info::info::{SystemType, TotalType};
    let info = malloc_info::malloc_info().ok()?;
    // Use process totals exactly once. Per-heap totals omit direct mmaps.
    let arena_bytes = info
        .system
        .iter()
        .find(|t| t.r#type == SystemType::Current)?
        .size;
    let total = |kind| info.total.iter().find(|t| t.r#type == kind).map(|t| t.size);
    let mmap_bytes = total(TotalType::Mmap)?;
    let free_in_arenas_bytes = total(TotalType::Fast)? + total(TotalType::Rest)?;
    Some(Allocator {
        arenas: info.heaps.len(),
        arena_bytes,
        mmap_bytes,
        free_in_arenas_bytes,
        allocated_estimate_bytes: arena_bytes.checked_sub(free_in_arenas_bytes)? + mmap_bytes,
    })
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn allocator() -> Option<Allocator> {
    None
}
