use super::*;

fn build_minimal_zip64_tail() -> Vec<u8> {
    let mut cd = Vec::new();
    let name = b"big/video.mkv";
    let mut extra = Vec::new();
    extra.extend_from_slice(&0x0001u16.to_le_bytes()); // ZIP64 extra ID
    extra.extend_from_slice(&16u16.to_le_bytes());
    extra.extend_from_slice(&5_000_000_000u64.to_le_bytes()); // uncompressed
    extra.extend_from_slice(&4_500_000_000u64.to_le_bytes()); // compressed

    cd.extend_from_slice(&CD_FILE_HEADER_SIG);
    cd.extend_from_slice(&45u16.to_le_bytes()); // version made by
    cd.extend_from_slice(&45u16.to_le_bytes()); // version needed
    cd.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8
    cd.extend_from_slice(&0u16.to_le_bytes()); // store
    cd.extend_from_slice(&0u16.to_le_bytes()); // mod time
    cd.extend_from_slice(&0u16.to_le_bytes()); // mod date
    cd.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes()); // crc32
    cd.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // comp sentinel
    cd.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // uncomp sentinel
    cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
    cd.extend_from_slice(&(extra.len() as u16).to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
    cd.extend_from_slice(&0u16.to_le_bytes()); // disk start
    cd.extend_from_slice(&0u16.to_le_bytes()); // int attr
    cd.extend_from_slice(&0u32.to_le_bytes()); // ext attr
    cd.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    cd.extend_from_slice(name);
    cd.extend_from_slice(&extra);

    let cd_size = cd.len() as u64;
    let z64_eocd_offset = cd_size;

    let mut out = cd;
    // ZIP64 EOCD (56 bytes)
    out.extend_from_slice(&ZIP64_EOCD_SIG);
    out.extend_from_slice(&44u64.to_le_bytes());
    out.extend_from_slice(&45u16.to_le_bytes());
    out.extend_from_slice(&45u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u64.to_le_bytes()); // entries on disk
    out.extend_from_slice(&1u64.to_le_bytes()); // total entries
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // cd_offset

    // ZIP64 EOCD Locator (20 bytes)
    out.extend_from_slice(&ZIP64_LOCATOR_SIG);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&z64_eocd_offset.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());

    // Standard EOCD with ZIP64 sentinels (22 bytes)
    out.extend_from_slice(&EOCD_SIG);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn parses_zip64_locator_eocd_and_extra_field_sizes() {
    let buf = build_minimal_zip64_tail();
    let loc = locate_eocd(&buf).unwrap();
    assert!(loc.needs_zip64);
    let z64_off = loc.zip64_eocd_offset.unwrap() as usize;
    let (count, cd_size, cd_offset) =
        parse_zip64_eocd(&buf[z64_off..z64_off + ZIP64_EOCD_MIN_LEN]).unwrap();
    assert_eq!(count, 1);
    assert_eq!(cd_offset, 0);

    let entries = parse_central_directory(&buf[..cd_size as usize], Some(count)).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "big/video.mkv");
    assert_eq!(entries[0].uncompressed_size, 5_000_000_000);
    assert_eq!(entries[0].compressed_size, 4_500_000_000);
    assert_eq!(entries[0].crc32, 0xDEAD_BEEF);
    assert!(!entries[0].is_dir);
}

#[test]
fn rejects_non_zip_bytes_cleanly() {
    let err = locate_eocd(b"<html><body>Not a zip file at all!</body></html>").unwrap_err();
    assert!(err.to_string().contains("not a valid ZIP archive"));
}
