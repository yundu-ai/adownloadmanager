//! Supply-chain security primitives for ADM plugins:
//! - SPDX License Expression validation and SPDX 2.3 SBOM generation (`spdx`)
//! - TUF metadata chain verification with anti-rollback & expiry checks (`tuf`)
//! - SLSA v1.0 provenance verification (`slsa`)
//! - Deterministic `.admpkg` Zip packaging and integrity verification (`package`)

pub mod package;
pub mod slsa;
pub mod spdx;
pub mod tuf;

pub use package::{
    pack_admpkg, sha256_hex, verify_admpkg, PackOptions, PackReport, PackageError, VerifyLimits,
    VerifyPackageReport, ADMPKG_EXTENSION, INTEGRITY_FILENAME, MAX_PACKAGE_FILES,
    MAX_PACKAGE_UNPACKED_BYTES, SBOM_FILENAME,
};
pub use slsa::{
    parse_slsa_provenance, verify_slsa_provenance, verify_slsa_provenance_json, InTotoStatement,
    SlsaBuildDefinition, SlsaBuildMetadata, SlsaBuilder, SlsaError, SlsaProvenancePredicate,
    SlsaResourceDescriptor, SlsaRunDetails, SlsaSubject, SlsaVerificationPolicy,
    SlsaVerificationResult, IN_TOTO_STATEMENT_V1, SLSA_PROVENANCE_V1,
};
pub use spdx::{
    generate_sbom, is_known_spdx_exception, is_known_spdx_license, render_sbom_json,
    validate_spdx_expression, SpdxChecksum, SpdxCreationInfo, SpdxDocument, SpdxError,
    SpdxExpression, SpdxFile, SpdxFileEntry, SpdxPackage, SpdxPackageInput, SpdxRelationship,
};
pub use tuf::{
    parse_rfc3339_utc, verify_target_bytes, verify_tuf_chain, verify_tuf_root,
    verify_tuf_target_artifact, TufError, TufKey, TufKeyVal, TufMetaFile, TufRoleMeta, TufRoot,
    TufSignature, TufSigned, TufSnapshot, TufTargetDescription, TufTargets, TufTimestamp,
    TufTrustedState, TufVerifiedTarget,
};

#[cfg(test)]
mod supply_chain_tests;
