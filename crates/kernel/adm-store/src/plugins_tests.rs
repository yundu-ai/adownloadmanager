#[cfg(test)]
mod tests {
    use crate::{StoredPluginState, TaskStore, CURRENT_SCHEMA_VERSION};

    #[test]
    fn v17_migration_persists_and_updates_plugin_states() {
        let store = TaskStore::open_in_memory().expect("in-memory store");
        assert_eq!(store.schema_version().expect("version"), CURRENT_SCHEMA_VERSION);
        assert!(store.list_plugin_states().expect("list").is_empty());

        let initial = StoredPluginState {
            plugin_id: "community.sample".into(),
            enabled: true,
            approved_permissions_hash: Some("abc123".into()),
            approved_permissions_json: r#"{"network":{"domains":["example.com"]}}"#.into(),
            settings_json: r#"{"max_len":80}"#.into(),
            last_diagnostic: None,
            updated_at: 100,
        };
        store.upsert_plugin_state(&initial).expect("upsert");

        let loaded = store
            .get_plugin_state("community.sample")
            .expect("get")
            .expect("present");
        assert_eq!(loaded, initial);

        store
            .set_plugin_diagnostic("community.sample", Some("timeout after 500ms"))
            .expect("set diag");
        let after_diag = store
            .get_plugin_state("community.sample")
            .expect("get")
            .expect("present");
        assert_eq!(
            after_diag.last_diagnostic.as_deref(),
            Some("timeout after 500ms")
        );

        assert!(store.delete_plugin_state("community.sample").expect("del"));
        assert!(store
            .get_plugin_state("community.sample")
            .expect("get")
            .is_none());
    }
}
