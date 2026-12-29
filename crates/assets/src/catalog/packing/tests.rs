use super::*;

fn terrain(width: u16, height: u16) -> FrameExtent {
    FrameExtent {
        domain: AtlasDomain::Terrain,
        width,
        height,
    }
}

fn object(width: u16, height: u16) -> FrameExtent {
    FrameExtent {
        domain: AtlasDomain::Objects,
        width,
        height,
    }
}

fn reject_before_allocation(frames: &[FrameExtent], error: PackingError) {
    assert_eq!(
        pack_with_allocator(frames, |_| panic!("allocated before validation")),
        Err(error)
    );
}

#[test]
fn exact_2044_fit_and_2045_oversize_on_either_axis() {
    assert_eq!(
        pack_frames(&[terrain(2044, 2044)]).unwrap(),
        vec![Placement {
            page: 0,
            x: 2,
            y: 2,
            width: 2044,
            height: 2044
        }]
    );
    for (width, height) in [(2045, 1), (1, 2045), (u16::MAX, u16::MAX)] {
        reject_before_allocation(
            &[terrain(width, height)],
            PackingError::OversizedExtent {
                index: 0,
                width,
                height,
            },
        );
    }
}

#[test]
fn zero_extent_on_either_axis_is_explicit() {
    for (width, height) in [(0, 1), (1, 0), (0, 0)] {
        reject_before_allocation(
            &[object(width, height)],
            PackingError::ZeroExtent { index: 0 },
        );
    }
}

#[test]
fn validates_entire_input_before_allocating_or_attempting_overflow() {
    reject_before_allocation(
        &[object(2044, 2044), object(2044, 2044), terrain(2045, 1)],
        PackingError::OversizedExtent {
            index: 2,
            width: 2045,
            height: 1,
        },
    );
}

#[test]
fn domains_gutters_row_gap_and_no_overlap() {
    let frames = [
        terrain(1021, 1021),
        object(1021, 1021),
        terrain(1021, 1021),
        object(1021, 1021),
        terrain(1021, 1021),
        terrain(1021, 1021),
        terrain(1021, 1021),
        object(1021, 1021),
        object(1021, 1021),
    ];
    let placements = pack_frames(&frames).unwrap();
    assert_eq!((placements[4].x, placements[4].y), (2, 1024));
    assert_eq!(placements[6].page, 1);
    for (index, p) in placements.iter().enumerate() {
        match frames[index].domain {
            AtlasDomain::Terrain => assert!(p.page < 2),
            AtlasDomain::Objects => assert_eq!(p.page, 2),
            AtlasDomain::Shared => assert!((p.page as usize) < PAGE_COUNT),
        }
        assert_eq!(
            (p.width, p.height),
            (frames[index].width, frames[index].height)
        );
        assert!(p.x >= 2 && p.y >= 2);
        assert!(u32::from(p.x) + u32::from(p.width) + 1 < u32::from(PAGE_SIDE));
        assert!(u32::from(p.y) + u32::from(p.height) + 1 < u32::from(PAGE_SIDE));
        for q in &placements[..index] {
            if p.page != q.page {
                continue;
            }
            let separated = u32::from(p.x) + u32::from(p.width) < u32::from(q.x)
                || u32::from(q.x) + u32::from(q.width) < u32::from(p.x)
                || u32::from(p.y) + u32::from(p.height) < u32::from(q.y)
                || u32::from(q.y) + u32::from(q.height) < u32::from(p.y);
            assert!(separated, "overlap or missing gutter: {p:?} versus {q:?}");
        }
    }
}

#[test]
fn dense_retry_keeps_mixed_rectangles_disjoint_and_deterministic() {
    let frames: Vec<_> = (0..240)
        .map(|i| FrameExtent {
            domain: match i % 3 {
                0 => AtlasDomain::Terrain,
                1 => AtlasDomain::Objects,
                _ => AtlasDomain::Shared,
            },
            width: 30 + (i * 37 % 160) as u16,
            height: 20 + (i * 53 % 120) as u16,
        })
        .collect();
    let indices: Vec<_> = (0..frames.len() as u32).collect();
    let mut placed = vec![Placement::default(); frames.len()];
    dense::pack(&frames, &indices, &mut placed, 2, PAGE_COUNT).unwrap();
    let mut repeat = placed.clone();
    dense::pack(&frames, &indices, &mut repeat, 2, PAGE_COUNT).unwrap();
    assert_eq!(placed, repeat);
    for (i, p) in placed.iter().enumerate() {
        assert_eq!((p.width, p.height), (frames[i].width, frames[i].height));
        assert!(p.x >= 2 && p.y >= 2);
        assert!(p.x + p.width + 1 < PAGE_SIDE && p.y + p.height + 1 < PAGE_SIDE);
        match frames[i].domain {
            AtlasDomain::Terrain => assert!(p.page < 2),
            AtlasDomain::Objects => assert!((2..5).contains(&p.page)),
            AtlasDomain::Shared => assert!(p.page < 5),
        }
        for q in &placed[..i] {
            assert!(
                p.page != q.page
                    || p.x + p.width < q.x
                    || q.x + q.width < p.x
                    || p.y + p.height < q.y
                    || q.y + q.height < p.y
            );
        }
    }
}
