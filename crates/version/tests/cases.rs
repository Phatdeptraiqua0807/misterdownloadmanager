//! Every form, order and rejection of tools/release/version-cases.json, the table
//! tools/release/version.py and the extension's `displayVersion` are tested against too.
use mdm_version::{Version, newer};
use serde_json::Value;

fn cases() -> Value {
    serde_json::from_str(include_str!("../../../tools/release/version-cases.json")).unwrap()
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

/// The add-on number as AMO's validator takes it (1 to 4 parts, no leading zeros, at most 9
/// digits each) and Chrome does (each part at most 65535).
fn store_safe(addon: &str) -> bool {
    let parts: Vec<&str> = addon.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 9
                && p.bytes().all(|b| b.is_ascii_digit())
                && (*p == "0" || !p.starts_with('0'))
                && p.parse::<u32>().is_ok_and(|n| n <= 65535)
        })
}

#[test]
fn every_row_has_its_forms() {
    for row in cases()["rows"].as_array().unwrap() {
        let s = row["v"].as_str().unwrap();
        let v = Version::parse(s).unwrap();
        assert_eq!(v.display(), row["display"].as_str().unwrap(), "{s}");
        assert_eq!(v.base(), row["base"].as_str().unwrap(), "{s}");
        assert_eq!(v.pre.map(u64::from), row["pre"].as_u64(), "{s}");
        assert_eq!(v.is_pre(), !row["pre"].is_null(), "{s}");
        assert_eq!(v.tag(), row["tag"].as_str().unwrap(), "{s}");
        assert_eq!(v.win4_text(), row["win4"].as_str().unwrap(), "{s}");
        assert_eq!(v.apple(), row["apple"].as_str().unwrap(), "{s}");
        assert_eq!(v.deb(), row["deb"].as_str().unwrap(), "{s}");
        assert_eq!(v.rpm(), row["rpm"].as_str().unwrap(), "{s}");
        assert_eq!(v.addon(), row["addon"].as_str().unwrap(), "{s}");
        assert_eq!(v.addon_name(), text(&row["addon_name"]), "{s}");
        assert!(store_safe(&v.addon()), "{s}: {}", v.addon());
        assert_eq!(Version::addon_decode(&v.addon()), Some(v), "{s}");
        assert_eq!(mdm_version::is_pre(s), v.is_pre(), "{s}");
    }
}

#[test]
fn the_orders_hold_in_every_form() {
    for chain in cases()["order"].as_array().unwrap() {
        let chain: Vec<Version> = chain
            .as_array()
            .unwrap()
            .iter()
            .map(|v| Version::parse(v.as_str().unwrap()).unwrap())
            .collect();
        for (i, a) in chain.iter().enumerate() {
            assert!(store_safe(&a.addon()), "{a}");
            assert_eq!(Version::addon_decode(&a.addon()), Some(*a));
            for (j, b) in chain.iter().enumerate() {
                let (da, db) = (a.display(), b.display());
                assert_eq!(newer(&da, &db), i > j, "newer({da}, {db})");
                let num = |s: String| -> Vec<u32> {
                    let mut n: Vec<u32> = s.split('.').map(|p| p.parse().unwrap()).collect();
                    n.resize(4, 0);
                    n
                };
                assert_eq!(num(a.addon()) > num(b.addon()), i > j, "addon {a} {b}");
                assert_eq!(
                    a.win4() > b.win4(),
                    i > j,
                    "win4 {} {}",
                    a.win4_text(),
                    b.win4_text()
                );
            }
        }
    }
}

#[test]
fn others_are_refused() {
    for s in cases()["invalid"].as_array().unwrap() {
        let s = s.as_str().unwrap();
        assert!(Version::parse(s).is_err(), "{s:?} accepted");
    }
}

#[test]
fn newer_follows_semver() {
    for c in cases()["newer"].as_array().unwrap() {
        let (a, b, want) = (
            c[0].as_str().unwrap(),
            c[1].as_str().unwrap(),
            c[2].as_bool().unwrap(),
        );
        assert_eq!(newer(a, b), want, "newer({a}, {b})");
    }
}
