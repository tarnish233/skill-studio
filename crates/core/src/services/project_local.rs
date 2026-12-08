use super::{project_write::collected_backlink, scanner, studio::Studio};
use crate::{
    fs::paths,
    models::{
        config::AppConfig,
        project::{scan_roots, ProjectBinding, PROJECT_DEPLOYMENT_DIRS},
        skill::{skill_id_for, Skill},
    },
    Error, Result,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLocalSkill {
    #[serde(flatten)]
    pub entry: scanner::ScannedEntry,
    pub collected: bool,
    pub managed: bool,
    /// Identity from a deployment record or a verified collection backlink, never inferred by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_skill_id: Option<String>,
    pub disabled: bool,
    pub storage_path: PathBuf,
    pub tokens: crate::models::skill::TokenEstimate,
}

impl Studio {
    pub fn project_local_skills(
        &self,
        config: &AppConfig,
        project: &ProjectBinding,
    ) -> Result<Vec<ProjectLocalSkill>> {
        let mut entries = self.scan_project_locals(config, project)?;
        let deployment_roots = PROJECT_DEPLOYMENT_DIRS.map(|(dir, _)| project.root.join(dir));
        for item in &mut entries {
            if item.collected
                && !item.managed
                && !item.disabled
                && deployment_roots.contains(&item.entry.root)
                && matches!(item.entry.kind, scanner::EntryKind::Link { .. })
            {
                item.source_skill_id =
                    scanner::link_destination(&item.entry.path)
                        .ok()
                        .and_then(|target| {
                            let id = skill_id_for(&target);
                            collected_backlink(config, &id, &target, &item.entry.path).then_some(id)
                        });
            }
            item.tokens = super::tokens::estimate_skill(&item.storage_path);
        }
        Ok(entries)
    }

    pub fn project_uncollected_skill_count(
        &self,
        config: &AppConfig,
        project: &ProjectBinding,
    ) -> Result<usize> {
        Ok(self
            .scan_project_locals(config, project)?
            .iter()
            .filter(|s| !s.collected && !s.managed && s.entry.frontmatter.is_some())
            .count())
    }

    fn scan_project_locals(
        &self,
        config: &AppConfig,
        project: &ProjectBinding,
    ) -> Result<Vec<ProjectLocalSkill>> {
        let hub = self.store().hub_dir(config).canonicalize().ok();
        let mut entries = scanner::scan_project(&project.root)?;
        let scope = format!("project:{}", project.id);
        let suspended: Vec<_> = self
            .skill_backups()?
            .into_iter()
            .filter(|r| r.disabled && r.scope == scope)
            .collect();
        let roots: Vec<_> = scan_roots(&project.root).collect();
        for r in &suspended {
            let Some(root) = roots
                .iter()
                .find(|root| Some(root.path.as_path()) == r.original_path.parent())
            else {
                continue;
            };
            let payload = self.backup_payload(r);
            let document = payload.join(scanner::SKILL_FILE);
            entries.push(scanner::ScannedEntry {
                name: r.name.clone(),
                path: r.original_path.clone(),
                root: root.path.clone(),
                agent_id: root.source().into(),
                kind: scanner::classify_entry(&payload),
                frontmatter: document
                    .is_file()
                    .then(|| scanner::parse_frontmatter(&document)),
            });
        }
        let entry_key = |p: &Path| paths::comparable_path_key(&paths::physical_entry_path(p));
        let owned: HashMap<_, _> = project
            .managed_entries
            .iter()
            .map(|e| (entry_key(&e.target_path), &e.skill_id))
            .collect();
        Ok(entries
            .into_iter()
            .map(|entry| {
                let deployed_id = owned.get(&entry_key(&entry.path)).copied();
                let source = match &entry.kind {
                    scanner::EntryKind::Link { .. } => Some(entry.path.as_path()),
                    scanner::EntryKind::ManagedCopy { source_path, .. } => {
                        Some(source_path.as_path())
                    }
                    _ => None,
                };
                let collected = hub.as_ref().zip(source).is_some_and(|(hub, source)| {
                    source
                        .canonicalize()
                        .is_ok_and(|path| paths::path_is_within(hub, &path))
                });
                let record = suspended.iter().find(|r| r.original_path == entry.path);
                let storage_path = record
                    .map(|r| self.backup_payload(r))
                    .unwrap_or_else(|| entry.path.clone());
                ProjectLocalSkill {
                    tokens: Default::default(),
                    disabled: record.is_some(),
                    storage_path,
                    entry,
                    collected,
                    managed: deployed_id.is_some(),
                    source_skill_id: deployed_id.cloned(),
                }
            })
            .collect())
    }

    /// Project collection shares the same relocation journal as global/local
    /// collection. A stashed disabled file is a backup, not an active source.
    pub fn collect_project_skill(
        &self,
        config: &mut AppConfig,
        project_id: &str,
        path: &Path,
    ) -> Result<Skill> {
        self.checked_skill_path(config, &format!("project:{project_id}"), path)?;
        let project = config
            .project(project_id)
            .ok_or_else(|| Error::NotFound("项目不存在".into()))?;
        let entry = self
            .scan_project_locals(config, project)?
            .into_iter()
            .find(|entry| entry.entry.path == path)
            .ok_or_else(|| Error::invalid("项目 skill 已变化，请刷新后重试"))?;
        if entry.managed {
            return Err(Error::invalid("这是项目部署副本，请管理其 Hub 来源"));
        }
        if entry.disabled {
            return Err(Error::invalid(
                "项目原件已移出目录停用，请先恢复原入口再迁移收录；不会复制停用备份",
            ));
        }
        Ok(self.import_local_skill(config, path)?.skill)
    }

    pub fn delete_project_local_skill(
        &self,
        config: &AppConfig,
        project_id: &str,
        path: &Path,
    ) -> Result<()> {
        self.stash_skill(config, &format!("project:{project_id}"), path, false)
    }
}
