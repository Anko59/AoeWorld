use super::{Reader, combat};

#[test]
fn reads_signed_blast_damage_and_its_neighbouring_fields() {
    let mut bytes = vec![0; 12];
    for value in [16_f32, 0.5, 10.0] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(331_i16.to_le_bytes());
    bytes.extend(100_i16.to_le_bytes());
    bytes.extend([0; 15]);
    bytes.push(2);
    bytes.extend(4_f32.to_le_bytes());
    bytes.extend([0; 18]);
    bytes.extend((-5_f32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(0.25_f32.to_le_bytes());
    bytes.extend([0; 8]);

    let mut reader = Reader::new(&bytes, 0);
    let result = combat(&mut reader, true).unwrap();
    assert_eq!(reader.pos, bytes.len());
    assert_eq!(result.blast_radius, 0.5);
    assert_eq!(result.blast_attack_level, 2);
    assert_eq!(result.blast_damage, -5.0);
    assert_eq!(result.friendly_fire_damage, 0.25);
    assert_eq!(result.accuracy, 100);
    assert_eq!(result.min_range, 4.0);
}
