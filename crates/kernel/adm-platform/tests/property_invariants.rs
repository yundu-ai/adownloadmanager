use adm_platform::{path_to_file_uri, utc_wall_clock_from_unix_secs};
use proptest::prelude::*;
use std::path::Path;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // P-17: path_to_file_uri always starts with file:///, escapes spaces/backslashes/#/?/non-ASCII,
    // and every '%' is followed by two uppercase hex digits.
    #[test]
    fn p17_path_to_file_uri_rfc8089_encoding(raw in ".{0,80}") {
        let uri = path_to_file_uri(Path::new(&raw));
        prop_assert!(uri.starts_with("file:///"), "uri was: {uri}");
        prop_assert!(uri.is_ascii(), "non-ASCII in uri: {uri}");
        prop_assert!(!uri.contains(' '));
        prop_assert!(!uri.contains('\\'));
        prop_assert!(!uri.contains('#'));
        prop_assert!(!uri.contains('?'));

        let bytes = uri.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                prop_assert!(i + 2 < bytes.len(), "truncated percent escape in {uri}");
                prop_assert!(bytes[i + 1].is_ascii_hexdigit() && !bytes[i + 1].is_ascii_lowercase());
                prop_assert!(bytes[i + 2].is_ascii_hexdigit() && !bytes[i + 2].is_ascii_lowercase());
                i += 3;
            } else {
                i += 1;
            }
        }
    }

    // P-32: utc_wall_clock_from_unix_secs range bounds and +86400s weekday/clock shift invariant.
    #[test]
    fn p32_utc_wall_clock_bounds_and_day_step(
        // Wide range spanning centuries before and after Unix epoch while avoiding i64 overflow on +86400.
        epoch_secs in -62_135_596_800i64..=253_402_300_799i64,
    ) {
        let now = utc_wall_clock_from_unix_secs(epoch_secs);
        prop_assert!(now.weekday <= 6);
        prop_assert!(now.hour <= 23);
        prop_assert!(now.minute <= 59);
        prop_assert!((1..=12).contains(&now.month));
        prop_assert!((1..=31).contains(&now.day));

        let next_day = utc_wall_clock_from_unix_secs(epoch_secs + 86_400);
        prop_assert_eq!(next_day.weekday, (now.weekday + 1) % 7);
        prop_assert_eq!(next_day.hour, now.hour);
        prop_assert_eq!(next_day.minute, now.minute);
    }
}
