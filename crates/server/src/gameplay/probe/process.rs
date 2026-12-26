//! Linux process totals and individual mappings are separate views. File and shmem
//! pages can back the same navigation snapshots whose lengths are reported
//! by the map store. Do not retain or publish mapped paths or addresses.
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
    mappings: Option<Mappings>,
}

pub(super) fn sample() -> Option<Process> {
    let mut process = parse_status(&std::fs::read_to_string("/proc/self/status").ok()?)?;
    process.mappings = std::fs::File::open("/proc/self/smaps")
        .ok()
        .and_then(|file| mappings(std::io::BufReader::new(file)));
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
        mappings: None,
    })
}

#[derive(Default, Debug, Serialize)]
pub(super) struct Mappings {
    rss_bytes: u64,
    main_heap_bytes: u64,
    anonymous_mapping_bytes: u64,
    stack_bytes: u64,
    navigation_bytes: u64,
    environment_page_bytes: u64,
    other_file_bytes: u64,
    special_bytes: u64,
}

/// Sum each mapping's resident pages exactly once. A mapping's name
/// classifies its use, independently of whether a private write copied
/// a file page. Thread stacks can also be unnamed anonymous mappings.
pub(super) fn mappings(mut input: impl std::io::BufRead) -> Option<Mappings> {
    let mut usage = Mappings::default();
    let mut line = Vec::new();
    let mut header = Vec::new();
    while input.read_until(b'\n', &mut line).ok()? != 0 {
        if let Some(value) = line.strip_prefix(b"Rss:") {
            let value = std::str::from_utf8(value).ok()?;
            let bytes = value
                .trim()
                .strip_suffix(" kB")?
                .trim()
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)?;
            if header.is_empty() {
                return None;
            }
            let text = String::from_utf8_lossy(&header);
            let name = text.split_ascii_whitespace().nth(5);
            let account = match name {
                Some("[heap]") => &mut usage.main_heap_bytes,
                Some("[stack]") => &mut usage.stack_bytes,
                None => &mut usage.anonymous_mapping_bytes,
                Some(n) if n.starts_with("[anon:") => &mut usage.anonymous_mapping_bytes,
                Some(n) if n.starts_with('[') => &mut usage.special_bytes,
                Some(_) if text.contains("/navigation/") => &mut usage.navigation_bytes,
                Some(_) if text.contains("/pages/") => &mut usage.environment_page_bytes,
                Some(_) => &mut usage.other_file_bytes,
            };
            usage.rss_bytes = usage.rss_bytes.checked_add(bytes)?;
            *account += bytes;
            header.clear();
        } else if line.split(u8::is_ascii_whitespace).next()?.contains(&b'-') {
            if !header.is_empty() {
                return None;
            }
            std::mem::swap(&mut header, &mut line);
        }
        line.clear();
    }
    (header.is_empty() && usage.rss_bytes > 0).then_some(usage)
}
