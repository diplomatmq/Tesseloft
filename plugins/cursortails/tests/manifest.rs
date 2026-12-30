#[test]
fn defaults_are_safe() {
    let m: veyra_sdk::Manifest = serde_json::from_str(include_str!("../manifest.json")).unwrap();
    m.check(19045, &veyra_sdk::Version::new(0, 6, 2)).unwrap();
    let v = m.normalize(&Default::default());
    assert_eq!(v["cursor_on"], false);
    assert_eq!(v["pet_on"], true);
}
