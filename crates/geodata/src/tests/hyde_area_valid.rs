use super::*;

#[test]
fn decimal_source_capacity_accepts_binary_roundoff_but_rejects_real_excess() {
    let mut cell = HydeSourceAreaCell {
        valid_land_area_square_kilometers: Some(57.9623),
        ..source(
            rectangle(9.0, 47.5, 9.1, 47.6),
            HydeAreaState::Land,
            Some(57.4671039166),
            Some(0.4951960834),
            Some(0.0),
        )
    };
    let (crop, grazing, _, denominator) = source_quantities(&cell, 80_000_000.0)
        .expect("production decimal sum differs by only one ULP");
    assert!(crop + grazing > denominator);
    assert_eq!(crop, 57.4671039166);
    cell.grazing_area_square_kilometers = Some(0.49519609);
    assert!(source_quantities(&cell, 80_000_000.0).is_err());
    cell.valid_land_area_square_kilometers = Some(0.0);
    cell.crop_area_square_kilometers = Some(0.00005);
    cell.grazing_area_square_kilometers = Some(0.0);
    assert!(source_quantities(&cell, 80_000_000.0).is_err());
}
