//! Compose the catalog once for the desktop, project/group pickers and CLI.
use super::{Binding, Catalog, Entry};
use crate::{discovery, native};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub entry: Entry,
    pub managed: bool,
    pub sources: Vec<discovery::Source>,
}

type Location<'a> = (&'a str, &'a Path, &'a str, Option<&'a str>);

fn binding_location(binding: &Binding) -> Location<'_> {
    (
        &binding.agent,
        &binding.path,
        &binding.key,
        binding.project.as_deref(),
    )
}

fn source_location(source: &discovery::Source) -> Location<'_> {
    (
        &source.agent,
        &source.path,
        &source.key,
        source.project.as_deref(),
    )
}

pub fn catalog_rows(catalog: &Catalog, discovered: &[discovery::Discovered]) -> Vec<CatalogRow> {
    let mut rows: Vec<_> = catalog
        .entries
        .iter()
        .map(|entry| CatalogRow {
            entry: entry.clone(),
            managed: true,
            sources: Vec::new(),
        })
        .collect();
    let managed_ids: HashMap<_, _> = catalog
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();
    let mut owners = HashMap::new();
    for (index, entry) in catalog.entries.iter().enumerate() {
        for binding in &entry.bindings {
            owners.entry(binding_location(binding)).or_insert(index);
        }
    }
    let owned: Vec<_> = catalog.owned_bindings().collect();
    for binding in &owned {
        if let Some(&index) = managed_ids.get(binding.id.as_str()) {
            owners.entry(binding_location(binding)).or_insert(index);
        }
    }
    let references: Vec<_> = catalog
        .groups
        .iter()
        .flat_map(|g| &g.references)
        .chain(catalog.projects.values().flat_map(|p| &p.references))
        .collect();
    // Templates with distinct managed IDs remain independent, even when their connection is equal.
    let direct: Vec<_> = catalog
        .entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            if entry.mode != "direct"
                || entry.oauth
                || entry.client_id.is_some()
                || !entry.scopes.is_empty()
            {
                return None;
            }
            let key = native::connection_key(&entry.definition, "claude");
            (!key.contextual).then_some((index, key.definition))
        })
        .collect();
    let discovered_ids: HashSet<_> = discovered
        .iter()
        .flat_map(|found| found.sources.iter().map(discovery::Source::discovery_id))
        .collect();

    for found in discovered {
        let mut originals = Vec::new();
        for source in &found.sources {
            // Resolve ownership per location, not per connection. Two equivalent sources
            // can have been explicitly bound to different managed entries.
            let index = owners.get(&source_location(source)).copied().or_else(|| {
                if !source.gateway {
                    return None;
                }
                let index = *managed_ids.get(found.managed_id.as_deref()?)?;
                (catalog.entries[index].mode == "gateway").then_some(index)
            });
            if let Some(index) = index {
                rows[index].sources.push(source.clone());
            } else {
                originals.push(source);
            }
        }
        if originals.is_empty() {
            continue;
        }
        let has_location = |binding: &Binding| {
            originals
                .iter()
                .any(|s| binding_location(binding) == source_location(s))
        };
        let has_id = |id: &str| originals.iter().any(|s| s.discovery_id() == id);
        let reference = references.iter().copied().find(|entry| {
            (has_id(&entry.id)
                || entry.bindings.iter().any(&has_location)
                || owned.iter().any(|b| b.id == entry.id && has_location(b)))
                && (has_id(&entry.id) || !discovered_ids.contains(entry.id.as_str()))
                && !rows.iter().any(|row| row.entry.id == entry.id)
        });
        let primary = reference
            .and_then(|entry| {
                originals.iter().position(|s| {
                    entry
                        .bindings
                        .iter()
                        .any(|b| binding_location(b) == source_location(s))
                })
            })
            .unwrap_or(0);
        originals.swap(0, primary);
        // Row definition, name and write-time identity all come from this actual source.
        let source = originals[0];
        if reference.is_none() && !originals.iter().any(|s| s.gateway) {
            let key = native::connection_key(&source.definition, &source.agent);
            if !key.contextual {
                let mut equivalent = direct
                    .iter()
                    .filter(|(_, definition)| *definition == key.definition);
                if let Some((index, _)) = equivalent.next() {
                    if equivalent.next().is_none() {
                        rows[*index].sources.extend(originals.into_iter().cloned());
                        continue;
                    }
                }
            }
        }
        rows.push(CatalogRow {
            entry: Entry {
                id: reference.map_or_else(|| source.discovery_id().into(), |r| r.id.clone()),
                name: source.key.clone(),
                mode: "direct".into(),
                definition: native::canonical(&source.definition, &source.agent),
                ..Entry::default()
            },
            managed: false,
            sources: originals.into_iter().cloned().collect(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn native_file(path: &Path, scope: &str, config: serde_json::Value) -> discovery::ScanFile {
        fs::write(path, config.to_string()).unwrap();
        discovery::ScanFile {
            agent: "claude".into(),
            path: path.into(),
            scope: scope.into(),
        }
    }

    fn template(id: &str) -> Entry {
        Entry {
            id: id.into(),
            name: "sample".into(),
            mode: "direct".into(),
            definition: json!({"type":"stdio","command":"test-app"}),
            ..Entry::default()
        }
    }

    #[test]
    fn direct_catalog_uses_connection_identity_not_the_native_enabled_flag() {
        let dir = tempfile::tempdir().unwrap();
        let file = native_file(
            &dir.path().join("file.json"),
            "用户全局",
            json!({"mcpServers": {
                "same": {"command":"test-app","args":[],"enabled":false},
                "different": {"command":"test-app","args":["different"]}
            }}),
        );
        let scanned = discovery::scan(&[file], &[], dir.path());
        let rows = catalog_rows(
            &Catalog {
                entries: vec![template("hub")],
                ..Catalog::default()
            },
            &scanned.discovered,
        );
        assert_eq!(rows.len(), 2);
        assert!(rows[0].managed);
        assert_eq!(rows[0].sources.len(), 1);
        assert!(!rows[0].sources[0].enabled);
        assert_eq!(rows[1].sources[0].key, "different");
    }

    #[test]
    fn native_extension_values_participate_in_direct_equivalence() {
        let dir = tempfile::tempdir().unwrap();
        let file = native_file(
            &dir.path().join("file.json"),
            "用户全局",
            json!({"mcpServers": {
                "same": {"command":"test-app","startup_timeout_sec":120,"enabled":true},
                "different": {"command":"test-app","startup_timeout_sec":60}
            }}),
        );
        let mut entry = template("hub");
        entry.definition["startup_timeout_sec"] = json!(120);
        let scanned = discovery::scan(&[file], &[], dir.path());
        assert!(scanned.discovered.iter().all(|d| d.server.is_none()));
        let rows = catalog_rows(
            &Catalog {
                entries: vec![entry],
                ..Catalog::default()
            },
            &scanned.discovered,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].sources[0].key, "same");
        assert_eq!(rows[1].sources[0].key, "different");
    }

    #[test]
    fn relative_working_directories_stay_in_their_project_contexts() {
        let dir = tempfile::tempdir().unwrap();
        let value = json!({"mcpServers":{"sample":{"command":"test-app","cwd":"./tools"}}});
        let a = native_file(&dir.path().join("a.json"), "项目 · A", value.clone());
        let b = native_file(&dir.path().join("b.json"), "项目 · B", value);
        let scanned = discovery::scan(&[a, b], &[], dir.path());
        let rows = catalog_rows(&Catalog::default(), &scanned.discovered);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.sources.len() == 1));
    }

    #[test]
    fn saved_reference_keeps_its_identity_and_primary_source_when_scan_order_changes() {
        let dir = tempfile::tempdir().unwrap();
        let a = native_file(
            &dir.path().join("a.json"),
            "用户全局",
            json!({"mcpServers":{"a": {"command":"test-app","enabled":true}}}),
        );
        let b = native_file(
            &dir.path().join("b.json"),
            "用户全局",
            json!({"mcpServers":{"b": {"command":"test-app"}}}),
        );
        let path = b.path.clone();
        let scanned = discovery::scan(&[a, b], &[], dir.path());
        assert_eq!(scanned.discovered[0].sources.len(), 2);
        let reference = Entry {
            bindings: vec![Binding {
                id: "old-location".into(),
                agent: "claude".into(),
                path,
                project: None,
                key: "b".into(),
                original: None,
                installed: json!({"command":"test-app"}),
            }],
            ..template("saved-reference")
        };
        let catalog = Catalog {
            groups: vec![super::super::groups::Group {
                id: "g".into(),
                name: "Group".into(),
                entry_ids: vec![reference.id.clone()],
                references: vec![reference],
                sort_order: 0,
            }],
            ..Catalog::default()
        };
        let rows = catalog_rows(&catalog, &scanned.discovered);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].entry.id, "saved-reference");
        assert_eq!(rows[0].entry.name, "b");
        assert_eq!(rows[0].sources[0].key, "b");
        assert!(rows[0].entry.definition.get("enabled").is_none());
    }

    #[test]
    fn group_and_project_deployment_locations_remain_owned_after_native_edits() {
        use super::super::{
            groups::ActiveGroup,
            projects::{Deployment, Project},
        };
        let dir = tempfile::tempdir().unwrap();
        let settings = json!({"mcpServers":{"edit":{"command":"edited-app"}}});
        let global = native_file(
            &dir.path().join("global.json"),
            "用户全局",
            settings.clone(),
        );
        let project = native_file(&dir.path().join("project.json"), "项目 · p", settings);
        let entry = template("hub");
        let binding = |file: &discovery::ScanFile| Binding {
            id: entry.id.clone(),
            agent: file.agent.clone(),
            path: file.path.clone(),
            project: None,
            key: "edit".into(),
            original: None,
            installed: entry.definition.clone(),
        };
        let catalog = Catalog {
            active_groups: [(
                "claude".into(),
                vec![ActiveGroup {
                    group_id: "g".into(),
                    entries: vec![entry.clone()],
                    bindings: vec![binding(&global)],
                }],
            )]
            .into(),
            projects: [(
                "p".into(),
                Project {
                    active: [(
                        "claude".into(),
                        Deployment {
                            entries: vec![entry.clone()],
                            bindings: vec![binding(&project)],
                        },
                    )]
                    .into(),
                    ..Default::default()
                },
            )]
            .into(),
            entries: vec![entry],
            ..Catalog::default()
        };
        let scanned = discovery::scan(&[global, project], &[], dir.path());
        let rows = catalog_rows(&catalog, &scanned.discovered);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].managed);
        assert_eq!(rows[0].sources.len(), 2);
    }

    #[test]
    fn exact_bindings_win_over_equivalence_and_ambiguous_originals_keep_their_row() {
        let dir = tempfile::tempdir().unwrap();
        let definition = json!({"command":"test-app"});
        let path = dir.path().join("file.json");
        let file = native_file(
            &path,
            "用户全局",
            json!({"mcpServers": {"a": definition, "b": definition, "other": definition}}),
        );
        let scanned = discovery::scan(&[file], &[], dir.path());
        assert_eq!(scanned.discovered.len(), 1);
        let entries = ["a", "b"].map(|key| Entry {
            bindings: vec![Binding {
                id: format!("binding-{key}"),
                agent: "claude".into(),
                path: path.clone(),
                project: None,
                key: key.into(),
                original: None,
                installed: definition.clone(),
            }],
            ..template(key)
        });
        let rows = catalog_rows(
            &Catalog {
                entries: entries.to_vec(),
                ..Catalog::default()
            },
            &scanned.discovered,
        );
        assert_eq!(rows.len(), 3);
        for (row, key) in rows.iter().zip(["a", "b", "other"]) {
            assert_eq!(row.sources.len(), 1);
            assert_eq!(row.sources[0].key, key);
        }
        assert!(!rows[2].managed);
        assert_eq!(rows[2].entry.name, "other");
        assert_eq!(rows[2].entry.id, rows[2].sources[0].discovery_id());
    }
}
