use super::*;

#[test]
fn verifies_rfc_md5_sha1_sha256_streaming_vectors() {
    let dir = std::env::temp_dir().join(format!("adm_hash_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("abc.txt");
    std::fs::write(&file, b"abc").unwrap();

    assert_eq!(
        compute_file_checksum(&file, ChecksumAlgorithm::Md5).unwrap(),
        "900150983cd24fb0d6963f7d28e17f72"
    );
    assert_eq!(
        compute_file_checksum(&file, ChecksumAlgorithm::Sha1).unwrap(),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
        compute_file_checksum(&file, ChecksumAlgorithm::Sha256).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let ok = verify_file_checksum(
        &file,
        "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
    )
    .unwrap()
    .unwrap();
    assert!(ok.matched);

    let bad = verify_file_checksum(&file, "900150983cd24fb0d6963f7d28e17f70")
        .unwrap()
        .unwrap();
    assert!(!bad.matched);
    assert_eq!(bad.algorithm, ChecksumAlgorithm::Md5);

    let _ = std::fs::remove_dir_all(&dir);
}
