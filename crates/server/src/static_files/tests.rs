//! The cache's own cap, on the cache itself: what it keeps never weighs more
//! than its limit, the entries used longest ago go first, and a rebuilt file
//! gives the bytes of its older version back.
use super::*;

/// Every body is this long. Two of them fit under `LIMIT` with all their
/// bookkeeping; three never do.
const BODY: usize = 10_000;
const LIMIT: usize = 25_000;

fn key(name: &str) -> Key {
    ("", format!("/pkg/{name}.js"))
}

fn version(build: u32) -> Version {
    Version {
        modified: HeaderValue::from_static("Tue, 14 Nov 2023 22:13:20 GMT"),
        length: build,
    }
}

/// Keeps a body filled with `fill` as the encoding of `build` of `name`.
fn keep(cache: &Cache, name: &str, build: u32, fill: u8) {
    cache.insert(key(name), version(build), Bytes::from(vec![fill; BODY]));
}

/// The fill of the body kept for `build` of `name`, if one is.
fn kept(cache: &Cache, name: &str, build: u32) -> Option<u8> {
    let body = cache.get(&key(name), &version(build))?;
    assert_eq!(body.len(), BODY);
    Some(body[0])
}

/// A rebuilt file takes the place of its older version, which is neither
/// served nor charged any more: twenty builds of one file do not push another
/// file out.
#[test]
fn cap_charges_a_rebuilt_file_once() {
    let cache = Cache::with_limit(LIMIT);
    keep(&cache, "a", 1, 1);
    for build in 1..=20 {
        keep(&cache, "b", build, 2);
    }
    assert_eq!(kept(&cache, "b", 19), None);
    assert_eq!(kept(&cache, "b", 20), Some(2));
    assert_eq!(kept(&cache, "a", 1), Some(1));
}
