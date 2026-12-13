use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{ExportDefaultDeclarationKind, Statement};
use oxc_codegen::Codegen;
use oxc_parser::Source;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{TransformOptions, Transformer};

use crate::{PluginError, Result};

/// Transpile a single-file TypeScript plugin entry into standard ECMAScript executable by
/// `boa_engine` in script mode. Runs eagerly at plugin load/reload time so syntax errors fail fast
/// as `PluginStatus::Invalid` and hook execution incurs zero transpilation overhead.
pub fn transpile_typescript(entry_name: &str, source: &str) -> Result<String> {
    let allocator = Allocator::default();
    let source_type = SourceType::ts();
    let parsed = Source::from_str(source, source_type, &allocator).parse();
    if !parsed.diagnostics.is_empty() {
        let details = format_diagnostics(&parsed.diagnostics);
        return Err(PluginError::InvalidPackage(format!(
            "TypeScript parse error in '{entry_name}': {details}"
        )));
    }

    let mut program = parsed.program;
    let semantic_ret = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .with_enum_eval(true)
        .build(&program);
    if !semantic_ret.diagnostics.is_empty() {
        let details = format_diagnostics(&semantic_ret.diagnostics);
        return Err(PluginError::InvalidPackage(format!(
            "TypeScript semantic error in '{entry_name}': {details}"
        )));
    }

    let mut options = TransformOptions::default();
    options.typescript.optimize_const_enums = true;

    let scoping = semantic_ret.semantic.into_scoping();
    let transform_ret = Transformer::new(&allocator, Path::new(entry_name), &options)
        .build_with_scoping(scoping, &mut program);
    if !transform_ret.diagnostics.is_empty() {
        let details = format_diagnostics(&transform_ret.diagnostics);
        return Err(PluginError::InvalidPackage(format!(
            "TypeScript transform error in '{entry_name}': {details}"
        )));
    }

    normalize_module_statements(entry_name, &mut program.body)?;

    Ok(Codegen::new().build(&program).code)
}

/// Validate standard ECMAScript syntax for a JS plugin entry using Oxc's parser (script mode).
pub fn validate_javascript_syntax(entry_name: &str, source: &str) -> Result<()> {
    let allocator = Allocator::default();
    let source_type = SourceType::cjs().with_script(true);
    let parsed = Source::from_str(source, source_type, &allocator).parse();
    if !parsed.diagnostics.is_empty() {
        let details = format_diagnostics(&parsed.diagnostics);
        return Err(PluginError::InvalidPackage(format!(
            "JavaScript syntax error in '{entry_name}': {details}"
        )));
    }
    Ok(())
}

fn format_diagnostics<T: std::fmt::Display>(diagnostics: &[T]) -> String {
    diagnostics
        .iter()
        .take(5)
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

/// Unwrap single-file `export` declarations into top-level script declarations so TS plugins can
/// use standard module syntax (`export function on_capture_enrich`, `import type`, `export {}`)
/// without colliding in IDE workspaces, while rejecting cross-file runtime imports/re-exports.
fn normalize_module_statements<'a>(
    entry_name: &str,
    body: &mut oxc_allocator::Vec<'a, Statement<'a>>,
) -> Result<()> {
    let mut normalized = Vec::with_capacity(body.len());

    for stmt in body.drain(..) {
        match stmt {
            Statement::ImportDeclaration(imp) => {
                let spec = imp.source.value.as_str().unwrap_or("<non-utf8>");
                return Err(PluginError::InvalidPackage(format!(
                    "TypeScript plugin '{entry_name}' uses runtime import from '{spec}'; ADM single-file TS plugins only support type-only imports (`import type`)"
                )));
            }
            Statement::ExportDeclaration(export_decl) => {
                normalized.push(Statement::from(export_decl.unbox().declaration));
            }
            Statement::ExportNamedDeclaration(export_named) => {
                for spec in &export_named.specifiers {
                    if spec.local.name() != spec.exported.name() {
                        return Err(PluginError::InvalidPackage(format!(
                            "TypeScript plugin '{entry_name}' uses renamed export `{} as {}`; declare hook functions directly with their canonical names instead",
                            spec.local.name(),
                            spec.exported.name()
                        )));
                    }
                }
                // `export {}` or `export { on_capture_enrich }` only exposes local bindings
                // already declared at top-level; dropping the export clause leaves them intact.
            }
            Statement::ExportDefaultDeclaration(export_default) => {
                match export_default.unbox().declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(func)
                        if func.id.is_some() =>
                    {
                        normalized.push(Statement::FunctionDeclaration(func));
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(cls) if cls.id.is_some() => {
                        normalized.push(Statement::ClassDeclaration(cls));
                    }
                    _ => {
                        return Err(PluginError::InvalidPackage(format!(
                            "TypeScript plugin '{entry_name}' uses anonymous `export default`; declare named hook functions (e.g. `export function on_capture_enrich(req)`)"
                        )));
                    }
                }
            }
            Statement::ExportFromDeclaration(export_from) => {
                let spec = export_from.source.value.as_str().unwrap_or("<non-utf8>");
                return Err(PluginError::InvalidPackage(format!(
                    "TypeScript plugin '{entry_name}' uses re-export from '{spec}'; ADM single-file TS plugins do not support cross-file exports"
                )));
            }
            Statement::ExportAllDeclaration(export_all) => {
                let spec = export_all.source.value.as_str().unwrap_or("<non-utf8>");
                return Err(PluginError::InvalidPackage(format!(
                    "TypeScript plugin '{entry_name}' uses `export * from '{spec}'`; ADM single-file TS plugins do not support cross-file exports"
                )));
            }
            Statement::TSExportAssignment(_) | Statement::TSNamespaceExportDeclaration(_) => {
                return Err(PluginError::InvalidPackage(format!(
                    "TypeScript plugin '{entry_name}' uses unsupported TypeScript module export syntax; use standard `export function` or top-level declarations"
                )));
            }
            other => normalized.push(other),
        }
    }

    body.extend(normalized);
    Ok(())
}

#[cfg(test)]
#[path = "ts_tests.rs"]
mod tests;
