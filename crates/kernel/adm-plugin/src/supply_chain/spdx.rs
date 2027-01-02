use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub const SPDX_VERSION_2_3: &str = "SPDX-2.3";
pub const SPDX_DATA_LICENSE: &str = "CC0-1.0";
pub const DEFAULT_DETERMINISTIC_CREATED: &str = "1980-01-01T00:00:00Z";

/// Common SPDX License List identifiers accepted without a `LicenseRef-` prefix.
const KNOWN_SPDX_LICENSES: &[&str] = &[
    "0BSD",
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
    "Apache-2.0",
    "Artistic-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC-BY-4.0",
    "CC-BY-SA-4.0",
    "CC0-1.0",
    "CDDL-1.0",
    "EPL-1.0",
    "EPL-2.0",
    "EUPL-1.2",
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "ISC",
    "LGPL-2.1-only",
    "LGPL-2.1-or-later",
    "LGPL-3.0-only",
    "LGPL-3.0-or-later",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "NOASSERTION",
    "NONE",
    "OFL-1.1",
    "PostgreSQL",
    "UPL-1.0",
    "Unlicense",
    "WTFPL",
    "Zlib",
];

const KNOWN_SPDX_EXCEPTIONS: &[&str] = &[
    "Autoconf-exception-3.0",
    "Bison-exception-2.2",
    "Classpath-exception-2.0",
    "Font-exception-2.0",
    "GCC-exception-3.1",
    "LLVM-exception",
    "Universal-FOSS-exception-1.0",
];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpdxError {
    #[error("SPDX license expression cannot be empty")]
    EmptyExpression,
    #[error("Unexpected token '{token}' at position {position}")]
    UnexpectedToken { token: String, position: usize },
    #[error("Unclosed parenthesis in SPDX expression")]
    UnclosedParenthesis,
    #[error("Unknown SPDX license identifier: '{0}'")]
    UnknownLicenseId(String),
    #[error("Unknown SPDX license exception: '{0}'")]
    UnknownExceptionId(String),
    #[error("Invalid SPDX LicenseRef identifier: '{0}'")]
    InvalidLicenseRef(String),
    #[error("Invalid SPDX package input: {0}")]
    InvalidInput(String),
    #[error("Failed to serialize SPDX document: {0}")]
    Serialization(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpdxExpression {
    License {
        id: String,
        or_later: bool,
        exception: Option<String>,
    },
    And(Box<SpdxExpression>, Box<SpdxExpression>),
    Or(Box<SpdxExpression>, Box<SpdxExpression>),
}

/// Returns true if `id` is a recognized SPDX license identifier or valid `LicenseRef-*`.
pub fn is_known_spdx_license(id: &str) -> bool {
    if let Some(rest) = id.strip_prefix("LicenseRef-") {
        return is_valid_idstring(rest);
    }
    KNOWN_SPDX_LICENSES.contains(&id)
}

/// Returns true if `id` is a recognized SPDX exception identifier or valid `AdditionRef-*`.
pub fn is_known_spdx_exception(id: &str) -> bool {
    if let Some(rest) = id.strip_prefix("AdditionRef-") {
        return is_valid_idstring(rest);
    }
    KNOWN_SPDX_EXCEPTIONS.contains(&id)
}

fn is_valid_idstring(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    LParen,
    RParen,
    And,
    Or,
    With,
    Ident(String),
}

fn tokenize(input: &str) -> Result<Vec<(Token, usize)>, SpdxError> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'(' {
            tokens.push((Token::LParen, i));
            i += 1;
            continue;
        }
        if b == b')' {
            tokens.push((Token::RParen, i));
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'('
            && bytes[i] != b')'
        {
            i += 1;
        }
        let word = &input[start..i];
        let tok = match word {
            "AND" => Token::And,
            "OR" => Token::Or,
            "WITH" => Token::With,
            other => Token::Ident(other.to_string()),
        };
        tokens.push((tok, start));
    }

    Ok(tokens)
}

struct Parser {
    tokens: Vec<(Token, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&(Token, usize)> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<(Token, usize)> {
        if self.pos < self.tokens.len() {
            let item = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(item)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Result<SpdxExpression, SpdxError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some((Token::Or, _))) {
            self.next();
            let right = self.parse_and()?;
            left = SpdxExpression::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<SpdxExpression, SpdxError> {
        let mut left = self.parse_primary()?;
        while matches!(self.peek(), Some((Token::And, _))) {
            self.next();
            let right = self.parse_primary()?;
            left = SpdxExpression::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<SpdxExpression, SpdxError> {
        let Some((tok, pos)) = self.next() else {
            return Err(SpdxError::UnexpectedToken {
                token: "<eof>".to_string(),
                position: self.pos,
            });
        };

        match tok {
            Token::LParen => {
                let expr = self.parse_or()?;
                match self.next() {
                    Some((Token::RParen, _)) => Ok(expr),
                    _ => Err(SpdxError::UnclosedParenthesis),
                }
            }
            Token::Ident(raw) => {
                let (base, or_later) = match raw.strip_suffix('+') {
                    Some(stripped) => (stripped, true),
                    None => (raw.as_str(), false),
                };
                if base.starts_with("LicenseRef-") && !is_known_spdx_license(base) {
                    return Err(SpdxError::InvalidLicenseRef(base.to_string()));
                }
                if !is_known_spdx_license(base) {
                    return Err(SpdxError::UnknownLicenseId(base.to_string()));
                }

                let exception = if matches!(self.peek(), Some((Token::With, _))) {
                    self.next();
                    match self.next() {
                        Some((Token::Ident(exc), _)) => {
                            if !is_known_spdx_exception(&exc) {
                                return Err(SpdxError::UnknownExceptionId(exc));
                            }
                            Some(exc)
                        }
                        Some((other, p)) => {
                            return Err(SpdxError::UnexpectedToken {
                                token: format!("{other:?}"),
                                position: p,
                            });
                        }
                        None => {
                            return Err(SpdxError::UnexpectedToken {
                                token: "<eof>".to_string(),
                                position: pos,
                            });
                        }
                    }
                } else {
                    None
                };

                Ok(SpdxExpression::License {
                    id: base.to_string(),
                    or_later,
                    exception,
                })
            }
            other => Err(SpdxError::UnexpectedToken {
                token: format!("{other:?}"),
                position: pos,
            }),
        }
    }
}

/// Parse and validate an SPDX License Expression (e.g., `MIT OR Apache-2.0`).
pub fn validate_spdx_expression(expr: &str) -> Result<SpdxExpression, SpdxError> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err(SpdxError::EmptyExpression);
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return Err(SpdxError::EmptyExpression);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let ast = parser.parse_or()?;
    if let Some((tok, pos)) = parser.peek() {
        return Err(SpdxError::UnexpectedToken {
            token: format!("{tok:?}"),
            position: *pos,
        });
    }
    Ok(ast)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxCreationInfo {
    pub created: String,
    pub creators: Vec<String>,
    pub license_list_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxChecksum {
    pub algorithm: String,
    pub checksum_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxPackage {
    #[serde(rename = "SPDXID")]
    pub spdx_id: String,
    pub name: String,
    pub version_info: String,
    pub download_location: String,
    pub files_analyzed: bool,
    pub license_concluded: String,
    pub license_declared: String,
    pub copyright_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxFile {
    #[serde(rename = "SPDXID")]
    pub spdx_id: String,
    pub file_name: String,
    pub checksums: Vec<SpdxChecksum>,
    pub license_concluded: String,
    pub copyright_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxRelationship {
    pub spdx_element_id: String,
    pub relationship_type: String,
    pub related_spdx_element: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpdxDocument {
    pub spdx_version: String,
    pub data_license: String,
    #[serde(rename = "SPDXID")]
    pub spdx_id: String,
    pub name: String,
    pub document_namespace: String,
    pub creation_info: SpdxCreationInfo,
    pub packages: Vec<SpdxPackage>,
    pub files: Vec<SpdxFile>,
    pub relationships: Vec<SpdxRelationship>,
}

#[derive(Debug, Clone)]
pub struct SpdxFileEntry {
    pub relative_path: String,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct SpdxPackageInput {
    pub plugin_id: String,
    pub name: String,
    pub version: String,
    pub license: String,
    pub author: String,
    pub homepage: Option<String>,
    pub created_rfc3339: Option<String>,
    pub files: Vec<SpdxFileEntry>,
}

/// Generate a deterministic SPDX 2.3 SBOM document for a plugin package.
pub fn generate_sbom(input: &SpdxPackageInput) -> Result<SpdxDocument, SpdxError> {
    if input.plugin_id.trim().is_empty() || input.version.trim().is_empty() {
        return Err(SpdxError::InvalidInput(
            "plugin_id and version must be non-empty".to_string(),
        ));
    }
    validate_spdx_expression(&input.license)?;

    let pkg_spdx_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(&input.plugin_id));
    let created = input
        .created_rfc3339
        .clone()
        .unwrap_or_else(|| DEFAULT_DETERMINISTIC_CREATED.to_string());

    let mut sorted_files: BTreeMap<String, String> = BTreeMap::new();
    for entry in &input.files {
        sorted_files.insert(entry.relative_path.clone(), entry.sha256.to_ascii_lowercase());
    }

    let mut spdx_files = Vec::with_capacity(sorted_files.len());
    let mut relationships = vec![SpdxRelationship {
        spdx_element_id: "SPDXRef-DOCUMENT".to_string(),
        relationship_type: "DESCRIBES".to_string(),
        related_spdx_element: pkg_spdx_id.clone(),
    }];

    for (idx, (rel_path, digest)) in sorted_files.into_iter().enumerate() {
        let file_id = format!("SPDXRef-File-{idx:04}");
        spdx_files.push(SpdxFile {
            spdx_id: file_id.clone(),
            file_name: format!("./{rel_path}"),
            checksums: vec![SpdxChecksum {
                algorithm: "SHA256".to_string(),
                checksum_value: digest,
            }],
            license_concluded: input.license.clone(),
            copyright_text: "NOASSERTION".to_string(),
        });
        relationships.push(SpdxRelationship {
            spdx_element_id: pkg_spdx_id.clone(),
            relationship_type: "CONTAINS".to_string(),
            related_spdx_element: file_id,
        });
    }

    let supplier = if input.author.trim().is_empty() {
        None
    } else {
        Some(format!("Organization: {}", input.author.trim()))
    };

    let package = SpdxPackage {
        spdx_id: pkg_spdx_id,
        name: if input.name.trim().is_empty() {
            input.plugin_id.clone()
        } else {
            input.name.clone()
        },
        version_info: input.version.clone(),
        download_location: "NOASSERTION".to_string(),
        files_analyzed: !spdx_files.is_empty(),
        license_concluded: input.license.clone(),
        license_declared: input.license.clone(),
        copyright_text: "NOASSERTION".to_string(),
        supplier,
        homepage: input.homepage.clone(),
    };

    let namespace = format!(
        "https://adm.dev/spdx/{}/{}",
        input.plugin_id, input.version
    );

    Ok(SpdxDocument {
        spdx_version: SPDX_VERSION_2_3.to_string(),
        data_license: SPDX_DATA_LICENSE.to_string(),
        spdx_id: "SPDXRef-DOCUMENT".to_string(),
        name: format!("{}@{}", input.plugin_id, input.version),
        document_namespace: namespace,
        creation_info: SpdxCreationInfo {
            created,
            creators: vec!["Tool: adm-plugin-packager".to_string()],
            license_list_version: "3.24".to_string(),
        },
        packages: vec![package],
        files: spdx_files,
        relationships,
    })
}

/// Render an `SpdxDocument` as deterministic pretty-printed JSON.
pub fn render_sbom_json(doc: &SpdxDocument) -> Result<String, SpdxError> {
    serde_json::to_string_pretty(doc).map_err(|e| SpdxError::Serialization(e.to_string()))
}

fn sanitize_spdx_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect()
}
