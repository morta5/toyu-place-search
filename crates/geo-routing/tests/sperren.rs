use geo_routing::{am_ende, befaehrt, Sperre};

#[test]
fn nur_die_gesperrte_richtung_und_start_oder_ziel_bleiben_erreichbar() {
    let nord = [(54.0, 10.0), (54.01, 10.0)];
    let s = |peilung| Sperre {
        lat: 54.005,
        lon: 10.0,
        peilung,
    };
    assert!(befaehrt(&nord, &s(0.0)));
    assert!(!befaehrt(&nord, &s(180.0)));
    assert!(befaehrt(&nord, &s(-1.0)));
    assert!(!befaehrt(&[(54.0, 10.01), (54.01, 10.01)], &s(-1.0)));
    assert!(am_ende(&s(0.0), &[(54.0, 10.0), (54.005, 10.0)]));
}
