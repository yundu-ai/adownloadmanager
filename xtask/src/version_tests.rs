use crate::version::{Version, replace_once, version_line_for_tests};

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

#[test]
fn parses_plain_and_v_prefixed_versions() {
    assert_eq!(
        v("1.2.3"),
        Version {
            major: 1,
            minor: 2,
            patch: 3
        }
    );
    assert_eq!(
        v("v0.1.0"),
        Version {
            major: 0,
            minor: 1,
            patch: 0
        }
    );
    assert!(Version::parse("1.2").is_err());
    assert!(Version::parse("1.2.x").is_err());
    assert!(Version::parse("1.2.3-beta").is_err());
}

#[test]
fn bumps_each_component() {
    assert_eq!(v("0.1.0").bump("patch").unwrap(), v("0.1.1"));
    assert_eq!(v("0.1.4").bump("minor").unwrap(), v("0.2.0"));
    assert_eq!(v("0.9.4").bump("major").unwrap(), v("1.0.0"));
    assert_eq!(v("0.1.0").bump("0.3.0").unwrap(), v("0.3.0"));
}

#[test]
fn refuses_to_reuse_or_rewind_a_version() {
    assert!(v("0.1.0").bump("0.1.0").is_err());
    assert!(v("0.2.0").bump("0.1.9").is_err());
}

#[test]
fn finds_only_the_workspace_package_version() {
    let toml = "[package]\nversion = \"9.9.9\"\n\n[workspace.package]\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace.dependencies]\nversion = \"1\"\n";
    assert_eq!(version_line_for_tests(toml), Some("version = \"0.1.0\""));
    assert_eq!(version_line_for_tests("[workspace]\nmembers = []\n"), None);
}

#[test]
fn replace_once_requires_the_needle() {
    assert_eq!(replace_once("a 1 1", "1", "2", "f").unwrap(), "a 2 1");
    assert!(replace_once("abc", "x", "y", "f").is_err());
}
