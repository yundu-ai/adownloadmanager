use super::package::{
    pack_admpkg, sha256_hex, verify_admpkg, PackOptions, PackageError, VerifyLimits,
    INTEGRITY_FILENAME, SBOM_FILENAME,
};
use super::slsa::{
    verify_slsa_provenance_json, SlsaError, SlsaVerificationPolicy, IN_TOTO_STATEMENT_V1,
    SLSA_PROVENANCE_V1,
};
use super::spdx::{
    generate_sbom, render_sbom_json, validate_spdx_expression, SpdxError, SpdxExpression,
    SpdxFileEntry, SpdxPackageInput, SPDX_VERSION_2_3,
};
use super::tuf::{
    verify_tuf_chain, verify_tuf_target_artifact, TufError, TufKey, TufKeyVal, TufMetaFile,
    TufRoleMeta, TufRoot, TufSnapshot, TufTargetDescription, TufTargets, TufTimestamp,
    TufTrustedState, TUF_SNAPSHOT_META_KEY, TUF_TARGETS_META_KEY,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

// ---------------------------------------------------------------------------
// SPDX tests
// ---------------------------------------------------------------------------

#[test]
fn spdx_validates_simple_compound_and_exception_expressions() {
    assert_eq!(
        validate_spdx_expression("MIT").unwrap(),
        SpdxExpression::License {
            id: "MIT".to_string(),
            or_later: false,
            exception: None,
        }
    );
    assert!(validate_spdx_expression("MIT OR Apache-2.0").is_ok());
    assert!(validate_spdx_expression("(MIT AND BSD-3-Clause) OR Apache-2.0 WITH LLVM-exception").is_ok());
    assert!(validate_spdx_expression("GPL-3.0-only+ OR LicenseRef-ADM-Proprietary-1.0").is_ok());
}

#[test]
fn spdx_rejects_malformed_or_unknown_expressions() {
    assert_eq!(validate_spdx_expression("   "), Err(SpdxError::EmptyExpression));
    assert!(matches!(
        validate_spdx_expression("FAKE-LICENSE-9.9"),
        Err(SpdxError::UnknownLicenseId(_))
    ));
    assert!(matches!(
        validate_spdx_expression("(MIT OR Apache-2.0"),
        Err(SpdxError::UnclosedParenthesis)
    ));
    assert!(matches!(
        validate_spdx_expression("MIT OR"),
        Err(SpdxError::UnexpectedToken { .. })
    ));
    assert!(matches!(
        validate_spdx_expression("Apache-2.0 WITH Unknown-Exception"),
        Err(SpdxError::UnknownExceptionId(_))
    ));
}

#[test]
fn spdx_generates_deterministic_2_3_sbom_json() {
    let input = SpdxPackageInput {
        plugin_id: "com.example.demo".to_string(),
        name: "Demo Plugin".to_string(),
        version: "1.2.3".to_string(),
        license: "MIT OR Apache-2.0".to_string(),
        author: "ADM Team".to_string(),
        homepage: Some("https://example.com".to_string()),
        created_rfc3339: None,
        files: vec![
            SpdxFileEntry {
                relative_path: "src/index.ts".to_string(),
                sha256: "b".repeat(64),
            },
            SpdxFileEntry {
                relative_path: "manifest.json".to_string(),
                sha256: "a".repeat(64),
            },
        ],
    };

    let doc = generate_sbom(&input).unwrap();
    assert_eq!(doc.spdx_version, SPDX_VERSION_2_3);
    assert_eq!(doc.packages.len(), 1);
    assert_eq!(doc.files.len(), 2);
    // Files are sorted lexicographically by path regardless of input order.
    assert_eq!(doc.files[0].file_name, "./manifest.json");
    assert_eq!(doc.files[1].file_name, "./src/index.ts");
    assert_eq!(doc.relationships.len(), 3);

    let rendered = render_sbom_json(&doc).unwrap();
    assert!(rendered.contains("\"spdxVersion\": \"SPDX-2.3\""));
    assert!(rendered.contains("\"licenseDeclared\": \"MIT OR Apache-2.0\""));
}

// ---------------------------------------------------------------------------
// TUF tests
// ---------------------------------------------------------------------------

fn build_tuf_fixture(
    target_path: &str,
    artifact: &[u8],
    version: u64,
    expires: &str,
) -> (TufRoot, Vec<u8>, Vec<u8>, Vec<u8>) {
    let keys = BTreeMap::from([(
        "k1".to_string(),
        TufKey {
            keytype: "ed25519".to_string(),
            scheme: "ed25519".to_string(),
            keyval: TufKeyVal { public: "deadbeef".to_string() },
        },
    )]);
    let roles: BTreeMap<String, TufRoleMeta> = ["root", "timestamp", "snapshot", "targets"]
        .into_iter()
        .map(|r| (r.to_string(), TufRoleMeta { keyids: vec!["k1".to_string()], threshold: 1 }))
        .collect();
    let root = TufRoot {
        role_type: "root".to_string(),
        spec_version: "1.0.31".to_string(),
        version,
        expires: expires.to_string(),
        consistent_snapshot: true,
        keys,
        roles,
    };

    let targets = TufTargets {
        role_type: "targets".to_string(),
        spec_version: "1.0.31".to_string(),
        version,
        expires: expires.to_string(),
        targets: BTreeMap::from([(
            target_path.to_string(),
            TufTargetDescription {
                length: artifact.len() as u64,
                hashes: BTreeMap::from([("sha256".to_string(), sha256_hex(artifact))]),
                custom: Some(json!({ "trust_tier": "official" })),
            },
        )]),
    };
    let targets_raw = serde_json::to_vec(&targets).unwrap();

    let snapshot = TufSnapshot {
        role_type: "snapshot".to_string(),
        spec_version: "1.0.31".to_string(),
        version,
        expires: expires.to_string(),
        meta: BTreeMap::from([(
            TUF_TARGETS_META_KEY.to_string(),
            TufMetaFile {
                version,
                length: Some(targets_raw.len() as u64),
                hashes: BTreeMap::from([("sha256".to_string(), sha256_hex(&targets_raw))]),
            },
        )]),
    };
    let snapshot_raw = serde_json::to_vec(&snapshot).unwrap();

    let timestamp = TufTimestamp {
        role_type: "timestamp".to_string(),
        spec_version: "1.0.31".to_string(),
        version,
        expires: expires.to_string(),
        meta: BTreeMap::from([(
            TUF_SNAPSHOT_META_KEY.to_string(),
            TufMetaFile {
                version,
                length: Some(snapshot_raw.len() as u64),
                hashes: BTreeMap::from([("sha256".to_string(), sha256_hex(&snapshot_raw))]),
            },
        )]),
    };
    let timestamp_raw = serde_json::to_vec(&timestamp).unwrap();

    (root, timestamp_raw, snapshot_raw, targets_raw)
}

#[test]
fn tuf_verifies_valid_chain_and_target_artifact() {
    let artifact = b"deterministic-admpkg-bytes";
    let target_path = "plugins/com.example.demo/1.0.0.admpkg";
    let (root, ts_raw, snap_raw, targets_raw) =
        build_tuf_fixture(target_path, artifact, 3, "2030-01-01T00:00:00Z");

    let verified = verify_tuf_target_artifact(
        &root,
        &ts_raw,
        &snap_raw,
        &targets_raw,
        &TufTrustedState::default(),
        "2027-01-02T00:00:00Z",
        target_path,
        artifact,
    )
    .unwrap();

    assert_eq!(verified.sha256, sha256_hex(artifact));
    assert_eq!(verified.updated_state.targets_version, 3);
}

#[test]
fn tuf_rejects_rollback_expiry_and_hash_tampering() {
    let artifact = b"plugin-binary-v2";
    let target_path = "plugins/com.example.demo/2.0.0.admpkg";
    let (root, ts_raw, snap_raw, targets_raw) =
        build_tuf_fixture(target_path, artifact, 2, "2027-06-01T00:00:00Z");

    // 1. Version rollback
    let higher = TufTrustedState { root_version: 2, timestamp_version: 5, snapshot_version: 2, targets_version: 2 };
    assert!(matches!(
        verify_tuf_chain(&root, &ts_raw, &snap_raw, &targets_raw, &higher, "2027-01-02T00:00:00Z"),
        Err(TufError::VersionRollback { role: "timestamp", trusted_version: 5, received_version: 2 })
    ));

    // 2. Expired metadata
    assert!(matches!(
        verify_tuf_chain(&root, &ts_raw, &snap_raw, &targets_raw, &TufTrustedState::default(), "2027-06-02T00:00:00Z"),
        Err(TufError::MetadataExpired { .. })
    ));

    // 3. Snapshot -> Targets hash chain tampering
    let mut tampered_targets = targets_raw.clone();
    tampered_targets.push(b' ');
    assert!(matches!(
        verify_tuf_chain(&root, &ts_raw, &snap_raw, &tampered_targets, &TufTrustedState::default(), "2027-01-02T00:00:00Z"),
        Err(TufError::LengthMismatch { .. } | TufError::HashMismatch { .. })
    ));

    // 4. Target artifact tampering
    assert!(matches!(
        verify_tuf_target_artifact(
            &root, &ts_raw, &snap_raw, &targets_raw, &TufTrustedState::default(),
            "2027-01-02T00:00:00Z", target_path, b"plugin-binary-vX"
        ),
        Err(TufError::HashMismatch { .. })
    ));
}

// ---------------------------------------------------------------------------
// SLSA v1.0 Provenance tests
// ---------------------------------------------------------------------------

fn make_slsa_json(predicate_type: &str, sha256: &str, build_type: &str, builder_id: &str) -> String {
    json!({
        "_type": IN_TOTO_STATEMENT_V1,
        "subject": [
            {
                "name": "com.example.demo-1.0.0.admpkg",
                "digest": { "sha256": sha256 }
            }
        ],
        "predicateType": predicate_type,
        "predicate": {
            "buildDefinition": {
                "buildType": build_type,
                "externalParameters": {
                    "workflow": ".github/workflows/release-plugin.yml"
                }
            },
            "runDetails": {
                "builder": {
                    "id": builder_id
                },
                "metadata": {
                    "invocationId": "https://github.com/adm/plugins/actions/runs/42"
                }
            }
        }
    })
    .to_string()
}

#[test]
fn slsa_verifies_valid_provenance_and_rejects_violations() {
    let policy = SlsaVerificationPolicy::default_github_actions();
    let expected_sha = "a".repeat(64);
    let bt = &policy.allowed_build_types[0];
    let bid = &policy.allowed_builder_ids[0];
    let valid_json = make_slsa_json(SLSA_PROVENANCE_V1, &expected_sha, bt, bid);

    let res = verify_slsa_provenance_json(&valid_json, &expected_sha, &policy).unwrap();
    assert_eq!(res.subject_name, "com.example.demo-1.0.0.admpkg");
    assert_eq!(res.sha256, expected_sha);

    let bad_pred = make_slsa_json("https://slsa.dev/provenance/v0.2", &expected_sha, bt, bid);
    assert!(matches!(
        verify_slsa_provenance_json(&bad_pred, &expected_sha, &policy),
        Err(SlsaError::InvalidPredicateType { .. })
    ));
    assert!(matches!(
        verify_slsa_provenance_json(&valid_json, &"f".repeat(64), &policy),
        Err(SlsaError::SubjectDigestMismatch { .. })
    ));
    let bad_bt = make_slsa_json(SLSA_PROVENANCE_V1, &expected_sha, "https://untrusted.example/build/v1", bid);
    assert!(matches!(
        verify_slsa_provenance_json(&bad_bt, &expected_sha, &policy),
        Err(SlsaError::UntrustedBuildType(_))
    ));
    let bad_bid = make_slsa_json(SLSA_PROVENANCE_V1, &expected_sha, bt, "https://evil-runner.example/builder");
    assert!(matches!(
        verify_slsa_provenance_json(&bad_bid, &expected_sha, &policy),
        Err(SlsaError::UntrustedBuilderId(_))
    ));
}

// ---------------------------------------------------------------------------
// Deterministic .admpkg packaging & verification tests
// ---------------------------------------------------------------------------

fn rewrite_zip_with(
    src: &Path,
    dst: &Path,
    replace_entry: Option<(&str, &[u8])>,
    extra_entry: Option<(&str, &[u8])>,
) {
    let zip_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut reader = zip::ZipArchive::new(File::open(src).unwrap()).unwrap();
    let mut w = ZipWriter::new(File::create(dst).unwrap());
    for i in 0..reader.len() {
        let mut entry = reader.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut data).unwrap();
        if let Some((target_name, replacement)) = replace_entry {
            if name == target_name {
                data = replacement.to_vec();
            }
        }
        w.start_file(&name, zip_opts).unwrap();
        w.write_all(&data).unwrap();
    }
    if let Some((name, bytes)) = extra_entry {
        w.start_file(name, zip_opts).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap();
}

fn write_sample_plugin_dir(dir: &Path) {
    let manifest = json!({
        "schema_version": 1,
        "id": "com.example.demo",
        "name": "Demo Plugin",
        "version": "1.0.0",
        "description": "Sample plugin for supply-chain tests",
        "author": "ADM Team",
        "runtime": "declarative",
        "host_patterns": ["example.com"]
    });
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/rules.json"), r#"{"ok":true}"#).unwrap();

    // Excluded directories that must never leak into the .admpkg
    for excluded in ["target", "node_modules", ".git"] {
        std::fs::create_dir_all(dir.join(excluded)).unwrap();
        std::fs::write(dir.join(excluded).join("junk.bin"), b"should-be-excluded").unwrap();
    }
}

#[test]
fn admpkg_pack_is_byte_deterministic_and_verifies_cleanly() {
    let tmp = tempdir().unwrap();
    let src_dir = tmp.path().join("plugin-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    write_sample_plugin_dir(&src_dir);

    let pkg1 = tmp.path().join("out1.admpkg");
    let pkg2 = tmp.path().join("out2.admpkg");
    let opts = PackOptions {
        license: "MIT OR Apache-2.0".to_string(),
        created_rfc3339: None,
        extra_excludes: Vec::new(),
    };

    let rep1 = pack_admpkg(&src_dir, &pkg1, &opts).unwrap();
    let rep2 = pack_admpkg(&src_dir, &pkg2, &opts).unwrap();

    assert_eq!(rep1.package_sha256, rep2.package_sha256);
    assert_eq!(std::fs::read(&pkg1).unwrap(), std::fs::read(&pkg2).unwrap());

    let verified = verify_admpkg(&pkg1, &VerifyLimits::default()).unwrap();
    assert_eq!(verified.plugin_id, "com.example.demo");
    assert_eq!(verified.version, "1.0.0");
    assert_eq!(verified.package_sha256, rep1.package_sha256);
    assert!(verified.verified_files.contains_key("manifest.json"));
    assert!(verified.verified_files.contains_key("assets/rules.json"));
    assert!(verified.verified_files.contains_key(SBOM_FILENAME));
    assert!(!verified
        .verified_files
        .keys()
        .any(|k| k.starts_with("target/") || k.starts_with("node_modules/") || k.starts_with(".git/")));
}

#[test]
fn admpkg_verify_rejects_path_traversal_symlink_limits_and_tampering() {
    let tmp = tempdir().unwrap();
    let zip_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 1. Path traversal
    let traversal_pkg = tmp.path().join("traversal.admpkg");
    {
        let mut w = ZipWriter::new(File::create(&traversal_pkg).unwrap());
        w.start_file("../escape.txt", zip_opts).unwrap();
        w.write_all(b"evil").unwrap();
        w.finish().unwrap();
    }
    assert!(matches!(
        verify_admpkg(&traversal_pkg, &VerifyLimits::default()),
        Err(PackageError::PathTraversal(_))
    ));

    // 2. Symlink entry
    let symlink_pkg = tmp.path().join("symlink.admpkg");
    {
        let mut w = ZipWriter::new(File::create(&symlink_pkg).unwrap());
        w.add_symlink("link.txt", "/etc/passwd", zip_opts).unwrap();
        w.finish().unwrap();
    }
    assert!(matches!(
        verify_admpkg(&symlink_pkg, &VerifyLimits::default()),
        Err(PackageError::SymlinkForbidden(_))
    ));

    // 3. Limits (file count and unpacked size)
    let src_dir = tmp.path().join("valid-src");
    std::fs::create_dir_all(&src_dir).unwrap();
    write_sample_plugin_dir(&src_dir);
    let valid_pkg = tmp.path().join("valid.admpkg");
    pack_admpkg(&src_dir, &valid_pkg, &PackOptions::default()).unwrap();

    assert!(matches!(
        verify_admpkg(&valid_pkg, &VerifyLimits { max_files: 1, max_unpacked_bytes: 1024 * 1024 }),
        Err(PackageError::TooManyFiles { .. })
    ));
    assert!(matches!(
        verify_admpkg(&valid_pkg, &VerifyLimits { max_files: 64, max_unpacked_bytes: 16 }),
        Err(PackageError::PackageTooLarge { .. })
    ));

    // 4. Integrity digest mismatch (tampered file content)
    let tampered_pkg = tmp.path().join("tampered.admpkg");
    rewrite_zip_with(
        &valid_pkg,
        &tampered_pkg,
        Some(("assets/rules.json", b"{\"ok\":false}")),
        None,
    );
    assert!(matches!(
        verify_admpkg(&tampered_pkg, &VerifyLimits::default()),
        Err(PackageError::IntegrityMismatch { .. })
    ));

    // 5. Unlisted extra file injected into archive
    let unlisted_pkg = tmp.path().join("unlisted.admpkg");
    rewrite_zip_with(
        &valid_pkg,
        &unlisted_pkg,
        None,
        Some(("sneaky.js", b"console.log('injected')")),
    );
    assert!(matches!(
        verify_admpkg(&unlisted_pkg, &VerifyLimits::default()),
        Err(PackageError::UnlistedFile(ref p)) if p == "sneaky.js"
    ));

    assert_eq!(INTEGRITY_FILENAME, "INTEGRITY.sha256");
}
