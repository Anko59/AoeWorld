use super::*;
use crate::hyde::prepare_hyde_area_pyramid;

fn allocation(index: usize) -> HydeAreaAllocation {
    HydeAreaAllocation {
        land_area_square_meters: 1_000_000.0,
        valid_land_area_square_meters: 1_000_000.0,
        crop_area_square_kilometers: if index.is_multiple_of(3) { 0.5 } else { 0.25 },
        grazing_area_square_kilometers: 0.125,
        population: (index % 5) as f64,
        ..HydeAreaAllocation::default()
    }
}

fn pages(axis: u16, values: &[HydeAreaAllocation]) -> Vec<(u16, u16, Vec<HydeAreaAllocation>)> {
    let mut pages = Vec::new();
    for y in (0..axis).step_by(usize::from(PAGE)) {
        for x in (0..axis).step_by(usize::from(PAGE)) {
            let width = (axis - x).min(PAGE);
            let height = (axis - y).min(PAGE);
            let mut page = Vec::new();
            for row in y..y + height {
                for column in x..x + width {
                    page.push(values[usize::from(row) * usize::from(axis) + usize::from(column)]);
                }
            }
            pages.push((x / PAGE, y / PAGE, page));
        }
    }
    pages
}

#[test]
fn reverse_page_order_matches_full_grid_for_odd_axes() {
    for axis in [65, 127] {
        let values = (0..usize::from(axis).pow(2))
            .map(allocation)
            .collect::<Vec<_>>();
        let expected = prepare_hyde_area_pyramid(axis, values.clone()).unwrap();
        let mut stream = HistoricalPageStream::new(axis).unwrap();
        for (x, y, page) in pages(axis, &values).into_iter().rev() {
            stream.push(x, y, page).unwrap();
        }
        let actual = stream.finish().unwrap();
        assert_eq!(actual.field, expected.field);
        assert_eq!(actual.pages, expected.pages);
    }
}

#[test]
fn incomplete_or_duplicate_pages_fail_closed() {
    let mut stream = HistoricalPageStream::new(65).unwrap();
    let page = vec![allocation(0); usize::from(PAGE).pow(2)];
    stream.push(0, 0, page.clone()).unwrap();
    assert!(stream.push(0, 0, page).is_err());
    assert!(stream.finish().is_err());
}
