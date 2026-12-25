//! Sperrungen des Verkehrsdienstes (`GEO_SPERREN_URL`).

use geo_routing::{fremdsperren, Sperre};

#[test]
fn liste_wird_ersetzt_und_unbrauchbares_laesst_den_alten_stand() {
    assert_eq!(
        fremdsperren::setze(r#"[{"lat":54.3,"lon":10.1,"peilung":90},{"lat":95,"lon":10,"peilung":-1}]"#),
        Ok(1)
    );
    assert_eq!(
        fremdsperren::alle(),
        [Sperre {
            lat: 54.3,
            lon: 10.1,
            peilung: 90.0
        }]
    );
    assert!(fremdsperren::setze("<html>").is_err());
    assert_eq!(fremdsperren::alle().len(), 1);
    assert_eq!(fremdsperren::setze("[]"), Ok(0));
    assert!(fremdsperren::alle().is_empty());
}
