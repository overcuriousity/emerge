use colony_core::*;

mod common;
use common::{CATALOGUE, HARNESS, SETTINGS, SHIPPED_CATALOGUE, SHIPPED_SCENARIO, SHIPPED_SETTINGS};

#[test]
fn the_files_a_user_runs_load() {
    parse_settings(SHIPPED_SETTINGS).unwrap();
    let c = parse_catalogue(SHIPPED_CATALOGUE).unwrap();
    parse_scenario(SHIPPED_SCENARIO, &c).unwrap();
}

#[test]
fn qty_is_exact_thousandths() {
    assert_eq!(Qty::units(2), Qty(2000));
    assert_eq!(Qty::from_f64(0.5), Qty(500));
    assert_eq!(Qty::from_f64(-1.0), Qty::ZERO);
    assert_eq!(Qty(300).saturating_sub(Qty(500)), Qty::ZERO);
    assert_eq!(Qty(u64::MAX).saturating_add(Qty(1)), Qty(u64::MAX));
}

#[test]
fn fixture_files_load() {
    let s = parse_settings(SETTINGS).unwrap();
    let c = parse_catalogue(CATALOGUE).unwrap();
    let sc = parse_scenario(HARNESS, &c).unwrap();
    assert_eq!(s.level_weights, [16.0, 8.0, 4.0, 2.0, 1.0]);
    assert_eq!(c.needs.len(), 5);
    assert_eq!(c.goods.len(), 3);
    assert_eq!(c.recipes.len(), 1);
    let meal = &c.goods[c.good("meal").unwrap().0 as usize];
    assert_eq!(meal.effects.len(), 2);
    assert_eq!(sc.agents, 20);
    assert_eq!(sc.sources.len(), 2);
}

#[test]
fn unknown_good_in_recipe_is_named() {
    let bad = CATALOGUE.replace("good = \"plants\", qty = 1.0", "good = \"plantz\", qty = 1.0");
    match parse_catalogue(&bad) {
        Err(DataError::UnknownKey { file, entry, key }) => {
            assert_eq!(file, "catalogue");
            assert_eq!(entry, "recipe cook");
            assert_eq!(key, "plantz");
        }
        other => panic!("expected UnknownKey, got {other:?}"),
    }
}

#[test]
fn broken_toml_is_a_syntax_error_not_a_panic() {
    assert!(matches!(
        parse_settings("level_weights = [1,"),
        Err(DataError::Syntax { file: "settings", .. })
    ));
}

#[test]
fn need_level_outside_1_to_5_is_invalid() {
    let bad = CATALOGUE.replacen("level = 1", "level = 9", 1);
    assert!(matches!(parse_catalogue(&bad), Err(DataError::Invalid { file: "catalogue", .. })));
}

#[test]
fn scenario_owner_index_must_exist() {
    let bad = format!("{HARNESS}\n[[source]]\ngood = \"water\"\nper_day = 1.0\ncap = 1.0\nstart = 0.0\nowner = 99\n");
    assert!(matches!(
        parse_scenario(&bad, &parse_catalogue(CATALOGUE).unwrap()),
        Err(DataError::Invalid { file: "scenario", .. })
    ));
}

#[test]
fn an_empty_catalogue_is_rejected_by_name() {
    match parse_catalogue("") {
        Err(DataError::Invalid { file, .. }) => assert_eq!(file, "catalogue"),
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn non_finite_settings_are_rejected() {
    for key in ["iq_mean", "search_iq_floor", "noise_iq_ceiling", "trait_mean"] {
        let line = SETTINGS.lines().find(|l| l.starts_with(&format!("{key} ="))).unwrap();
        let bad = SETTINGS.replace(line, &format!("{key} = nan"));
        assert!(matches!(parse_settings(&bad), Err(DataError::Invalid { file: "settings", .. })), "{key}");
    }
}

#[test]
fn a_recipe_listing_a_good_twice_is_rejected() {
    let bad = CATALOGUE.replace("{ good = \"water\", qty = 0.5 }]", "{ good = \"water\", qty = 0.5 }, { good = \"water\", qty = 0.5 }]");
    assert_ne!(bad, CATALOGUE);
    assert!(matches!(parse_catalogue(&bad), Err(DataError::Invalid { file: "catalogue", .. })));
}
