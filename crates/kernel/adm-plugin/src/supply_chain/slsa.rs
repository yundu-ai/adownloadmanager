use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;

pub const IN_TOTO_STATEMENT_V1: &str = "https://in-toto.io/Statement/v1";
pub const SLSA_PROVENANCE_V1: &str = "https://slsa.dev/provenance/v1";

#[derive(Debug, Error)]
pub enum SlsaError {
    #[error("Failed to parse SLSA provenance JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("Invalid in-toto statement type: expected '{expected}', got '{actual}'")]
    InvalidStatementType {
        expected: &'static str,
        actual: String,
    },
    #[error("Invalid SLSA predicateType: expected '{expected}', got '{actual}'")]
    InvalidPredicateType {
        expected: &'static str,
        actual: String,
    },
    #[error("SLSA provenance statement contains no subjects")]
    EmptySubjects,
    #[error("No subject matched expected SHA-256 digest '{expected_sha256}'")]
    SubjectDigestMismatch { expected_sha256: String },
    #[error("Untrusted SLSA buildType: '{0}'")]
    UntrustedBuildType(String),
    #[error("Untrusted SLSA builder id: '{0}'")]
    UntrustedBuilderId(String),
    #[error("SLSA verification policy requires non-empty allowlist for '{0}'")]
    EmptyPolicyAllowlist(&'static str),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InTotoStatement {
    #[serde(rename = "_type")]
    pub statement_type: String,
    pub subject: Vec<SlsaSubject>,
    #[serde(rename = "predicateType")]
    pub predicate_type: String,
    pub predicate: SlsaProvenancePredicate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlsaSubject {
    pub name: String,
    pub digest: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaProvenancePredicate {
    pub build_definition: SlsaBuildDefinition,
    pub run_details: SlsaRunDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaBuildDefinition {
    pub build_type: String,
    #[serde(default)]
    pub external_parameters: Value,
    #[serde(default)]
    pub internal_parameters: Option<Value>,
    #[serde(default)]
    pub resolved_dependencies: Vec<SlsaResourceDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaResourceDescriptor {
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub digest: BTreeMap<String, String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaRunDetails {
    pub builder: SlsaBuilder,
    #[serde(default)]
    pub metadata: Option<SlsaBuildMetadata>,
    #[serde(default)]
    pub byproducts: Vec<SlsaResourceDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaBuilder {
    pub id: String,
    #[serde(default)]
    pub version: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SlsaBuildMetadata {
    #[serde(default)]
    pub invocation_id: Option<String>,
    #[serde(default)]
    pub started_on: Option<String>,
    #[serde(default)]
    pub finished_on: Option<String>,
}

/// Policy defining trusted SLSA build types and builder identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlsaVerificationPolicy {
    pub allowed_build_types: Vec<String>,
    pub allowed_builder_ids: Vec<String>,
    pub expected_subject_name: Option<String>,
}

impl SlsaVerificationPolicy {
    /// Default policy for official ADM plugin builds produced on GitHub Actions.
    pub fn default_github_actions() -> Self {
        Self {
            allowed_build_types: vec![
                "https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1".to_string(),
                "https://adm.dev/buildtypes/plugin-package/v1".to_string(),
            ],
            allowed_builder_ids: vec![
                "https://github.com/actions/runner/github-hosted".to_string(),
                "https://github.com/slsa-framework/slsa-github-generator/.github/workflows/generator_generic_slsa3.yml@refs/tags/v2.0.0".to_string(),
            ],
            expected_subject_name: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlsaVerificationResult {
    pub subject_name: String,
    pub sha256: String,
    pub build_type: String,
    pub builder_id: String,
    pub invocation_id: Option<String>,
}

/// Parse an in-toto v1 SLSA v1.0 provenance JSON string.
pub fn parse_slsa_provenance(json_str: &str) -> Result<InTotoStatement, SlsaError> {
    Ok(serde_json::from_str(json_str)?)
}

/// Verify an SLSA v1.0 provenance statement against an `.admpkg` SHA-256 digest and allowlist policy.
pub fn verify_slsa_provenance(
    statement: &InTotoStatement,
    expected_pkg_sha256: &str,
    policy: &SlsaVerificationPolicy,
) -> Result<SlsaVerificationResult, SlsaError> {
    if policy.allowed_build_types.is_empty() {
        return Err(SlsaError::EmptyPolicyAllowlist("allowed_build_types"));
    }
    if policy.allowed_builder_ids.is_empty() {
        return Err(SlsaError::EmptyPolicyAllowlist("allowed_builder_ids"));
    }

    if statement.statement_type != IN_TOTO_STATEMENT_V1 {
        return Err(SlsaError::InvalidStatementType {
            expected: IN_TOTO_STATEMENT_V1,
            actual: statement.statement_type.clone(),
        });
    }

    if statement.predicate_type != SLSA_PROVENANCE_V1 {
        return Err(SlsaError::InvalidPredicateType {
            expected: SLSA_PROVENANCE_V1,
            actual: statement.predicate_type.clone(),
        });
    }

    if statement.subject.is_empty() {
        return Err(SlsaError::EmptySubjects);
    }

    let expected_lower = expected_pkg_sha256.trim().to_ascii_lowercase();
    let matched_subject = statement.subject.iter().find(|subj| {
        let name_ok = policy
            .expected_subject_name
            .as_deref()
            .is_none_or(|expected| subj.name == expected);
        let digest_ok = subj
            .digest
            .get("sha256")
            .is_some_and(|d| d.trim().eq_ignore_ascii_case(&expected_lower));
        name_ok && digest_ok
    });

    let Some(subject) = matched_subject else {
        return Err(SlsaError::SubjectDigestMismatch {
            expected_sha256: expected_lower,
        });
    };

    let build_type = &statement.predicate.build_definition.build_type;
    if !policy.allowed_build_types.iter().any(|allowed| allowed == build_type) {
        return Err(SlsaError::UntrustedBuildType(build_type.clone()));
    }

    let builder_id = &statement.predicate.run_details.builder.id;
    if !policy.allowed_builder_ids.iter().any(|allowed| allowed == builder_id) {
        return Err(SlsaError::UntrustedBuilderId(builder_id.clone()));
    }

    let invocation_id = statement
        .predicate
        .run_details
        .metadata
        .as_ref()
        .and_then(|m| m.invocation_id.clone());

    Ok(SlsaVerificationResult {
        subject_name: subject.name.clone(),
        sha256: expected_lower,
        build_type: build_type.clone(),
        builder_id: builder_id.clone(),
        invocation_id,
    })
}

/// Convenience helper that parses and verifies SLSA v1.0 provenance JSON in one step.
pub fn verify_slsa_provenance_json(
    json_str: &str,
    expected_pkg_sha256: &str,
    policy: &SlsaVerificationPolicy,
) -> Result<SlsaVerificationResult, SlsaError> {
    let statement = parse_slsa_provenance(json_str)?;
    verify_slsa_provenance(&statement, expected_pkg_sha256, policy)
}
