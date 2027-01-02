pub mod semver;

#[cfg(test)]
mod tests;

use adm_ipc::PluginStatus;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use semver::{satisfies, SemVer, SemVerError, VersionReq};

/// Declared dependency on another plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencySpec {
    pub id: String,
    pub version_req: String,
    #[serde(default)]
    pub optional: bool,
}

/// Input node representing a discovered plugin participating in dependency resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyNode {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub engines_adm: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<DependencySpec>,
}

/// Resolution result for a single plugin node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginResolutionOutcome {
    Resolved,
    DependencyError(String),
}

impl PluginResolutionOutcome {
    pub fn status(&self) -> PluginStatus {
        match self {
            Self::Resolved => PluginStatus::Resolved,
            Self::DependencyError(_) => PluginStatus::DependencyError,
        }
    }

    pub fn is_resolved(&self) -> bool {
        matches!(self, Self::Resolved)
    }

    pub fn error_reason(&self) -> Option<&str> {
        match self {
            Self::Resolved => None,
            Self::DependencyError(reason) => Some(reason.as_str()),
        }
    }
}

/// Full resolution report containing per-plugin outcomes, topological activation order,
/// and any detected dependency cycles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DependencyResolutionReport {
    pub outcomes: BTreeMap<String, PluginResolutionOutcome>,
    /// Topological activation order (dependencies before dependents) for all resolved plugins.
    pub activation_order: Vec<String>,
    /// Concrete cycle paths such as `["a", "b", "a"]`.
    pub cycles: Vec<Vec<String>>,
}

/// Resolve plugin dependencies against the host ADM version, checking:
/// 1. `engines.adm` compatibility with `host_version`;
/// 2. Missing required dependencies and SemVer incompatibility;
/// 3. Circular dependencies (recording exact cycle paths);
/// 4. Transitive dependency failures;
/// 5. Deterministic topological activation order for all cleanly resolved plugins.
pub fn resolve_dependencies(
    nodes: &[DependencyNode],
    host_version: &str,
) -> DependencyResolutionReport {
    let parsed_host = SemVer::parse(host_version);

    // Index nodes deterministically by id.
    let mut node_map: BTreeMap<&str, &DependencyNode> = BTreeMap::new();
    let mut parsed_versions: BTreeMap<&str, Result<SemVer, SemVerError>> = BTreeMap::new();
    let mut errors: BTreeMap<String, String> = BTreeMap::new();

    for node in nodes {
        if node_map.insert(node.id.as_str(), node).is_some() {
            errors.insert(
                node.id.clone(),
                format!("duplicate plugin id '{}' in dependency graph", node.id),
            );
        }
        parsed_versions.insert(node.id.as_str(), SemVer::parse(&node.version));
    }

    // Adjacency lists: `deps[u]` = required/active dependencies of `u`.
    let mut active_deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut required_deps: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (&id, node) in &node_map {
        active_deps.entry(id.to_string()).or_default();
        required_deps.entry(id.to_string()).or_default();

        if errors.contains_key(id) {
            continue;
        }

        if let Err(err) = &parsed_versions[id] {
            errors.insert(id.to_string(), format!("invalid plugin version: {err}"));
            continue;
        }

        if let Some(engine_req_str) = &node.engines_adm {
            match (&parsed_host, VersionReq::parse(engine_req_str)) {
                (Err(host_err), _) => {
                    errors.insert(
                        id.to_string(),
                        format!("invalid host ADM version '{host_version}': {host_err}"),
                    );
                    continue;
                }
                (_, Err(req_err)) => {
                    errors.insert(
                        id.to_string(),
                        format!("invalid engines.adm requirement '{engine_req_str}': {req_err}"),
                    );
                    continue;
                }
                (Ok(host_ver), Ok(req)) if !req.matches(host_ver) => {
                    errors.insert(
                        id.to_string(),
                        format!(
                            "incompatible host ADM version: requires engines.adm '{engine_req_str}', host is '{host_ver}'"
                        ),
                    );
                    continue;
                }
                (Ok(_), Ok(_)) => {}
            }
        }

        for dep in &node.dependencies {
            if dep.id == id {
                let cycle_msg = format!("circular dependency detected: {id} -> {id}");
                errors.insert(id.to_string(), cycle_msg);
                active_deps.entry(id.to_string()).or_default().push(dep.id.clone());
                break;
            }

            let req = match VersionReq::parse(&dep.version_req) {
                Ok(r) => r,
                Err(err) => {
                    if !dep.optional {
                        errors.insert(
                            id.to_string(),
                            format!(
                                "invalid version requirement '{}' for dependency '{}': {err}",
                                dep.version_req, dep.id
                            ),
                        );
                        break;
                    }
                    continue;
                }
            };

            let Some(dep_node) = node_map.get(dep.id.as_str()) else {
                if !dep.optional {
                    errors.insert(
                        id.to_string(),
                        format!("missing required dependency '{}'", dep.id),
                    );
                    break;
                }
                continue;
            };

            let Ok(dep_ver) = &parsed_versions[dep.id.as_str()] else {
                if !dep.optional {
                    errors.insert(
                        id.to_string(),
                        format!(
                            "required dependency '{}' has invalid version '{}'",
                            dep.id, dep_node.version
                        ),
                    );
                    break;
                }
                continue;
            };

            if !req.matches(dep_ver) {
                if !dep.optional {
                    errors.insert(
                        id.to_string(),
                        format!(
                            "incompatible dependency '{}': requires '{}', found '{}'",
                            dep.id, dep.version_req, dep_ver
                        ),
                    );
                    break;
                }
                continue;
            }

            active_deps
                .entry(id.to_string())
                .or_default()
                .push(dep.id.clone());
            if !dep.optional {
                required_deps
                    .entry(id.to_string())
                    .or_default()
                    .push(dep.id.clone());
            }
        }
    }

    // Detect cycles across all active dependency edges (deterministic order).
    let cycles = detect_cycles(&active_deps);
    for cycle in &cycles {
        let rendered = cycle.join(" -> ");
        let msg = format!("circular dependency detected: {rendered}");
        for member in cycle {
            errors.entry(member.clone()).or_insert_with(|| msg.clone());
        }
    }

    // Propagate required dependency failures transitively.
    loop {
        let mut changed = false;
        let candidates: Vec<String> = node_map
            .keys()
            .filter(|id| !errors.contains_key(**id))
            .map(|id| (*id).to_string())
            .collect();

        for id in candidates {
            if let Some(deps) = required_deps.get(&id) {
                for dep_id in deps {
                    if let Some(dep_reason) = errors.get(dep_id).cloned() {
                        errors.insert(
                            id.clone(),
                            format!("dependency '{dep_id}' failed to resolve: {dep_reason}"),
                        );
                        changed = true;
                        break;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut outcomes = BTreeMap::new();
    let mut resolved_set = BTreeSet::new();
    for &id in node_map.keys() {
        if let Some(reason) = errors.get(id) {
            outcomes.insert(
                id.to_string(),
                PluginResolutionOutcome::DependencyError(reason.clone()),
            );
        } else {
            outcomes.insert(id.to_string(), PluginResolutionOutcome::Resolved);
            resolved_set.insert(id.to_string());
        }
    }

    let activation_order = topological_sort(&resolved_set, &active_deps);

    DependencyResolutionReport {
        outcomes,
        activation_order,
        cycles,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

fn detect_cycles(graph: &BTreeMap<String, Vec<String>>) -> Vec<Vec<String>> {
    let mut state: BTreeMap<&str, VisitState> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut cycles: Vec<Vec<String>> = Vec::new();
    let mut seen_signatures: BTreeSet<String> = BTreeSet::new();

    for start in graph.keys() {
        if !state.contains_key(start.as_str()) {
            dfs_cycles(
                start.as_str(),
                graph,
                &mut state,
                &mut stack,
                &mut cycles,
                &mut seen_signatures,
            );
        }
    }
    cycles
}

fn dfs_cycles<'a>(
    node: &'a str,
    graph: &'a BTreeMap<String, Vec<String>>,
    state: &mut BTreeMap<&'a str, VisitState>,
    stack: &mut Vec<String>,
    cycles: &mut Vec<Vec<String>>,
    seen_signatures: &mut BTreeSet<String>,
) {
    state.insert(node, VisitState::Visiting);
    stack.push(node.to_string());

    if let Some(neighbors) = graph.get(node) {
        for next in neighbors {
            match state.get(next.as_str()).copied() {
                None => {
                    if graph.contains_key(next.as_str()) {
                        dfs_cycles(
                            next.as_str(),
                            graph,
                            state,
                            stack,
                            cycles,
                            seen_signatures,
                        );
                    }
                }
                Some(VisitState::Visiting) => {
                    if let Some(pos) = stack.iter().position(|n| n == next) {
                        let mut cycle: Vec<String> = stack[pos..].to_vec();
                        cycle.push(next.clone());
                        let sig = canonical_cycle_signature(&cycle);
                        if seen_signatures.insert(sig) {
                            cycles.push(cycle);
                        }
                    }
                }
                Some(VisitState::Visited) => {}
            }
        }
    }

    stack.pop();
    state.insert(node, VisitState::Visited);
}

fn canonical_cycle_signature(cycle: &[String]) -> String {
    if cycle.len() <= 1 {
        return cycle.join("->");
    }
    let body = &cycle[..cycle.len() - 1];
    let min_idx = body
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.cmp(b))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mut rotated = Vec::with_capacity(body.len());
    rotated.extend_from_slice(&body[min_idx..]);
    rotated.extend_from_slice(&body[..min_idx]);
    rotated.join("->")
}

/// Kahn's algorithm producing deterministic activation order (dependencies first).
fn topological_sort(
    resolved: &BTreeSet<String>,
    deps_by_node: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for id in resolved {
        in_degree.insert(id.clone(), 0);
        dependents.entry(id.clone()).or_default();
    }

    for id in resolved {
        let mut unique_deps = BTreeSet::new();
        if let Some(deps) = deps_by_node.get(id) {
            for dep in deps {
                if resolved.contains(dep) && dep != id && unique_deps.insert(dep.as_str()) {
                    *in_degree.entry(id.clone()).or_insert(0) += 1;
                    dependents.entry(dep.clone()).or_default().push(id.clone());
                }
            }
        }
    }

    let mut ready: BTreeSet<String> = in_degree
        .iter()
        .filter(|&(_, &deg)| deg == 0)
        .map(|(id, _)| id.clone())
        .collect();

    let mut order = Vec::with_capacity(resolved.len());
    while let Some(next) = ready.pop_first() {
        order.push(next.clone());
        if let Some(children) = dependents.get(&next) {
            for child in children {
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(child.clone());
                    }
                }
            }
        }
    }
    order
}

/// OSGi-style lifecycle state transition guard.
///
/// Self-transitions (`from == to`) return `false` to enforce explicit state progression.
pub fn can_transition(from: PluginStatus, to: PluginStatus) -> bool {
    if from == to {
        return false;
    }
    match from {
        PluginStatus::PendingApproval => matches!(
            to,
            PluginStatus::Resolved
                | PluginStatus::Disabled
                | PluginStatus::DependencyError
                | PluginStatus::Invalid
        ),
        PluginStatus::DependencyError => matches!(
            to,
            PluginStatus::Resolved
                | PluginStatus::PendingApproval
                | PluginStatus::Disabled
                | PluginStatus::Invalid
        ),
        PluginStatus::Resolved => matches!(
            to,
            PluginStatus::Starting
                | PluginStatus::Disabled
                | PluginStatus::PendingApproval
                | PluginStatus::DependencyError
                | PluginStatus::Invalid
        ),
        PluginStatus::Starting => matches!(
            to,
            PluginStatus::Active
                | PluginStatus::Stopping
                | PluginStatus::Faulted
                | PluginStatus::Invalid
        ),
        PluginStatus::Active => matches!(
            to,
            PluginStatus::Stopping
                | PluginStatus::Faulted
                | PluginStatus::PendingApproval
                | PluginStatus::DependencyError
                | PluginStatus::Invalid
        ),
        PluginStatus::Stopping => matches!(
            to,
            PluginStatus::Resolved | PluginStatus::Disabled | PluginStatus::Faulted
        ),
        PluginStatus::Disabled => matches!(
            to,
            PluginStatus::Resolved
                | PluginStatus::Starting
                | PluginStatus::PendingApproval
                | PluginStatus::DependencyError
                | PluginStatus::Invalid
        ),
        PluginStatus::Faulted => matches!(
            to,
            PluginStatus::Resolved
                | PluginStatus::Starting
                | PluginStatus::Disabled
                | PluginStatus::DependencyError
                | PluginStatus::Invalid
        ),
        PluginStatus::Invalid => matches!(
            to,
            PluginStatus::Resolved
                | PluginStatus::PendingApproval
                | PluginStatus::Disabled
                | PluginStatus::DependencyError
        ),
    }
}
