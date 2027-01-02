use super::*;
use adm_ipc::PluginStatus;

fn node(
    id: &str,
    version: &str,
    engines_adm: Option<&str>,
    deps: Vec<(&str, &str, bool)>,
) -> DependencyNode {
    DependencyNode {
        id: id.to_string(),
        version: version.to_string(),
        engines_adm: engines_adm.map(str::to_string),
        dependencies: deps
            .into_iter()
            .map(|(dep_id, req, optional)| DependencySpec {
                id: dep_id.to_string(),
                version_req: req.to_string(),
                optional,
            })
            .collect(),
    }
}

#[test]
fn semver_parsing_and_ordering() {
    let a = SemVer::parse("1.2.3-alpha.1").unwrap();
    let b = SemVer::parse("1.2.3-alpha.2").unwrap();
    let c = SemVer::parse("1.2.3-beta").unwrap();
    let d = SemVer::parse("v1.2.3+build.42").unwrap();

    assert!(a < b);
    assert!(b < c);
    assert!(c < d);
    assert_eq!(d.to_string(), "1.2.3");
    assert!(SemVer::parse("1.2").is_err());
    assert!(SemVer::parse("1.2.x").is_err());
    assert!(SemVer::parse("1.2.3-").is_err());
}

#[test]
fn semver_requirements_operators_and_ranges() {
    assert!(satisfies("1.5.2", "^1.2.3").unwrap());
    assert!(!satisfies("2.0.0", "^1.2.3").unwrap());
    assert!(satisfies("0.2.9", "^0.2.3").unwrap());
    assert!(!satisfies("0.3.0", "^0.2.3").unwrap());
    assert!(satisfies("0.0.3", "^0.0.3").unwrap());
    assert!(!satisfies("0.0.4", "^0.0.3").unwrap());

    assert!(satisfies("1.2.9", "~1.2.3").unwrap());
    assert!(!satisfies("1.3.0", "~1.2.3").unwrap());

    assert!(satisfies("1.4.0", ">=1.2.0, <2.0.0").unwrap());
    assert!(!satisfies("2.0.0", ">=1.2.0, <2.0.0").unwrap());
    assert!(satisfies("1.2.0", "<=1.2.0, >1.1.9").unwrap());
    assert!(satisfies("1.2.3", "=1.2.3").unwrap());
    assert!(satisfies("9.9.9", "*").unwrap());
    assert!(satisfies("1.9.0", "1.*").unwrap());
    assert!(!satisfies("2.0.0", "1.*").unwrap());
}

#[test]
fn resolves_linear_and_diamond_dependencies_in_topological_order() {
    let nodes = vec![
        node(
            "com.app.top",
            "1.0.0",
            Some(">=0.1.0, <1.0.0"),
            vec![("com.app.left", "^1.0.0", false), ("com.app.right", "~2.1.0", false)],
        ),
        node(
            "com.app.left",
            "1.2.0",
            None,
            vec![("com.app.core", ">=1.0.0", false)],
        ),
        node(
            "com.app.right",
            "2.1.5",
            None,
            vec![("com.app.core", "^1.0.0", false)],
        ),
        node("com.app.core", "1.3.0", Some("*"), vec![]),
    ];

    let report = resolve_dependencies(&nodes, "0.1.1");
    assert!(report.cycles.is_empty());
    assert!(report.outcomes.values().all(|o| o.is_resolved()));

    let pos = |id: &str| {
        report
            .activation_order
            .iter()
            .position(|x| x == id)
            .expect("node must be in activation_order")
    };
    assert!(pos("com.app.core") < pos("com.app.left"));
    assert!(pos("com.app.core") < pos("com.app.right"));
    assert!(pos("com.app.left") < pos("com.app.top"));
    assert!(pos("com.app.right") < pos("com.app.top"));
}

#[test]
fn flags_host_version_missing_and_incompatible_dependencies() {
    let nodes = vec![
        node("com.app.host_bad", "1.0.0", Some(">=2.0.0"), vec![]),
        node(
            "com.app.missing_req",
            "1.0.0",
            None,
            vec![("com.app.absent", "^1.0.0", false)],
        ),
        node(
            "com.app.missing_opt",
            "1.0.0",
            None,
            vec![("com.app.absent", "^1.0.0", true)],
        ),
        node("com.app.lib", "1.0.0", None, vec![]),
        node(
            "com.app.bad_ver",
            "1.0.0",
            None,
            vec![("com.app.lib", "^2.0.0", false)],
        ),
        node(
            "com.app.transitive",
            "1.0.0",
            None,
            vec![("com.app.host_bad", "^1.0.0", false)],
        ),
    ];

    let report = resolve_dependencies(&nodes, "0.1.1");
    assert_eq!(
        report.outcomes["com.app.host_bad"].status(),
        PluginStatus::DependencyError
    );
    assert_eq!(
        report.outcomes["com.app.missing_req"].status(),
        PluginStatus::DependencyError
    );
    assert_eq!(
        report.outcomes["com.app.bad_ver"].status(),
        PluginStatus::DependencyError
    );
    assert_eq!(
        report.outcomes["com.app.transitive"].status(),
        PluginStatus::DependencyError
    );
    assert_eq!(
        report.outcomes["com.app.missing_opt"],
        PluginResolutionOutcome::Resolved
    );
    assert_eq!(
        report.outcomes["com.app.lib"],
        PluginResolutionOutcome::Resolved
    );
    assert_eq!(
        report.activation_order,
        vec!["com.app.lib".to_string(), "com.app.missing_opt".to_string()]
    );
}

#[test]
fn detects_circular_dependencies_with_concrete_cycle_path() {
    let nodes = vec![
        node("com.a", "1.0.0", None, vec![("com.b", "^1.0.0", false)]),
        node("com.b", "1.0.0", None, vec![("com.c", "^1.0.0", false)]),
        node("com.c", "1.0.0", None, vec![("com.a", "^1.0.0", false)]),
        node("com.clean", "1.0.0", None, vec![]),
    ];

    let report = resolve_dependencies(&nodes, "0.1.1");
    assert_eq!(report.cycles.len(), 1);
    assert_eq!(report.cycles[0], vec!["com.a", "com.b", "com.c", "com.a"]);
    for id in ["com.a", "com.b", "com.c"] {
        let reason = report.outcomes[id]
            .error_reason()
            .expect("cycle member must fail");
        assert!(reason.contains("circular dependency"));
    }
    assert_eq!(report.activation_order, vec!["com.clean".to_string()]);
}

#[test]
fn osgi_lifecycle_state_transitions() {
    assert!(can_transition(PluginStatus::PendingApproval, PluginStatus::Resolved));
    assert!(can_transition(PluginStatus::Resolved, PluginStatus::Starting));
    assert!(can_transition(PluginStatus::Starting, PluginStatus::Active));
    assert!(can_transition(PluginStatus::Active, PluginStatus::Stopping));
    assert!(can_transition(PluginStatus::Stopping, PluginStatus::Resolved));
    assert!(can_transition(PluginStatus::Stopping, PluginStatus::Disabled));
    assert!(can_transition(PluginStatus::Active, PluginStatus::Faulted));
    assert!(can_transition(PluginStatus::Faulted, PluginStatus::Resolved));

    // Disallowed transitions
    assert!(!can_transition(PluginStatus::Active, PluginStatus::Active));
    assert!(!can_transition(PluginStatus::PendingApproval, PluginStatus::Active));
    assert!(!can_transition(PluginStatus::DependencyError, PluginStatus::Active));
    assert!(!can_transition(PluginStatus::Invalid, PluginStatus::Active));
    assert!(!can_transition(PluginStatus::Stopping, PluginStatus::Active));
}
