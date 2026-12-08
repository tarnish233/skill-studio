//! Reconcile the project's shared Skill directories and their ownership records together.
use super::{
    linker, scanner,
    studio::{SkillView, Studio},
    transaction::{self, Transaction},
};
use crate::{
    fs::paths,
    models::{
        agent::AGENTS,
        config::AppConfig,
        group::UntouchedCopy,
        project::{
            ProjectBinding, ProjectDeployment, ProjectEntry, ProjectSelection,
            PROJECT_DEPLOYMENT_DIRS,
        },
        skill::{LinkMode, LinkReport, LinkResult, LinkStatus, Skill},
    },
    Error, Result,
};
use std::{
    collections::{hash_map::Entry, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

struct Write<'a> {
    entry: ProjectEntry,
    previous: Option<&'a ProjectEntry>,
    name: String,
    scope: &'static str,
}

impl Studio {
    pub fn write_project(
        &self,
        config: &mut AppConfig,
        id: &str,
        selection: Option<ProjectSelection>,
    ) -> Result<LinkReport> {
        self.reconcile_project(config, id, selection, true)
    }

    pub fn set_project_enabled(
        &self,
        config: &mut AppConfig,
        id: &str,
        enabled: bool,
    ) -> Result<LinkReport> {
        self.reconcile_project(config, id, None, enabled)
    }

    pub(super) fn project_protected_roots(&self, config: &AppConfig) -> Vec<PathBuf> {
        AGENTS
            .iter()
            .flat_map(|agent| agent.resolved_global_roots(&config.settings.agent_dir_overrides))
            .chain(std::iter::once(self.store().hub_dir(config)))
            .collect()
    }

    fn reconcile_project(
        &self,
        config: &mut AppConfig,
        id: &str,
        selection: Option<ProjectSelection>,
        enabled: bool,
    ) -> Result<LinkReport> {
        let mut next = config.clone();
        let project = next
            .project_mut(id)
            .ok_or_else(|| Error::NotFound(format!("项目 {id}")))?;
        if let Some(selection) = selection {
            selection.store_in(project);
        }
        let project = project.clone();
        if !project.root.is_dir() {
            return Err(Error::invalid("项目目录不存在"));
        }
        let globals = self.project_protected_roots(config);
        let mut ids = Vec::new();
        if enabled {
            ids.clone_from(&project.skill_ids);
            for gid in &project.group_ids {
                let group = config
                    .group(gid)
                    .ok_or_else(|| Error::NotFound(format!("分组 {gid}")))?;
                ids.extend(group.skill_ids.iter().cloned());
            }
            if ids.is_empty() && !project.is_enabled() {
                return Err(Error::invalid("项目还没有选择 skill"));
            }
        }
        let mut plan = Vec::new();
        let mut borrowed = Vec::new();
        let mut targets = HashSet::new();
        let mut kept = Vec::new();
        let mut untouched = Vec::new();
        if !ids.is_empty() {
            let views = self.scan_skills(config)?;
            let backups = self.skill_backups()?;
            let roots = PROJECT_DEPLOYMENT_DIRS.map(|(rel, scope)| (project.root.join(rel), scope));
            for (root, _) in &roots {
                check_deployment_root(&project.root, root, &globals)?;
            }
            for skill in resolve_sources(config, &project, &ids, &views)? {
                let sid = &skill.id;
                let source = skill
                    .source_path
                    .canonicalize()
                    .map_err(|e| Error::io(&skill.source_path, e))?;
                for (root, scope) in &roots {
                    let dest = root.join(&skill.name);
                    if backups
                        .iter()
                        .any(|r| r.disabled && r.original_path == dest)
                    {
                        return Err(Error::invalid(format!(
                            "目标存在已停用的项目手动 skill，请先恢复或删除该项：{}",
                            dest.display()
                        )));
                    }
                    if !targets.insert(dest.clone()) {
                        return Err(Error::invalid("项目包含同目录名的多个 skill"));
                    }
                    linker::ensure_distinct_entry(&source, &dest)?;
                    let previous = project
                        .managed_entries
                        .iter()
                        .find(|e| e.target_path == dest);
                    if exists(&dest)? {
                        let Some(previous) = previous else {
                            // Collection deliberately leaves its original entry in
                            // place. It is never a project-owned deployment.
                            if collected_backlink(config, sid, &source, &dest) {
                                borrowed.push((dest, source.clone()));
                                continue;
                            }
                            return Err(Error::invalid(format!(
                                "目标已有手动 skill 或其他部署，不会覆盖：{}",
                                dest.display()
                            )));
                        };
                        if !is_owned(previous) {
                            untouched.push(untouched_entry(previous, true));
                            kept.push(previous.clone());
                            continue;
                        }
                    }
                    plan.push(Write {
                        entry: ProjectEntry {
                            skill_id: sid.clone(),
                            source_path: source.clone(),
                            target_path: dest,
                        },
                        previous,
                        name: skill.name.clone(),
                        scope,
                    });
                }
            }
        }
        let mut removals = Vec::new();
        for entry in &project.managed_entries {
            if targets.contains(&entry.target_path) {
                continue;
            }
            let parent = entry
                .target_path
                .parent()
                .ok_or_else(|| Error::invalid("无效的项目部署路径"))?;
            check_deployment_root(&project.root, parent, &globals)?;
            if !exists(&entry.target_path)? {
                continue;
            }
            if is_owned(entry) {
                removals.push(entry);
            } else {
                // Modified/replaced former deployments are handed back to the user.
                untouched.push(untouched_entry(entry, false));
            }
        }
        let mut tx = Transaction::begin(self.store().dir().join("project-write.json"))?;
        let operation = (|| -> Result<LinkReport> {
            for entry in removals {
                let dest = &entry.target_path;
                check_deployment_root(&project.root, dest.parent().unwrap(), &globals)?;
                if exists(dest)? {
                    verify_destination(dest, Some(entry))?;
                    tx.reserve(dest)?;
                }
            }
            let mut entries = kept;
            let mut report = LinkReport {
                untouched,
                ..LinkReport::default()
            };
            let mut revisions = HashMap::new();
            for Write {
                entry,
                previous,
                name,
                scope,
            } in plan
            {
                let dest = &entry.target_path;
                let source = &entry.source_path;
                let parent = dest.parent().unwrap();
                check_deployment_root(&project.root, parent, &globals)?;
                fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
                check_deployment_root(&project.root, parent, &globals)?;
                verify_destination(dest, previous)?;
                let real_dir = dest.is_dir() && !scanner::is_symlink_or_junction(dest);
                let stage = transaction::sibling(dest, "staging");
                tx.reserve(&stage)?;
                let linked = if project.link_mode == LinkMode::Copy
                    || (project.link_mode == LinkMode::Auto && real_dir)
                {
                    false
                } else {
                    match linker::create_symlink(source, &stage) {
                        Ok(()) => true,
                        Err(e) if project.link_mode == LinkMode::Symlink => return Err(e),
                        Err(_) => false,
                    }
                };
                if !linked {
                    let hash = linker::copy_skill(source, &stage, &entry.skill_id)?;
                    remember_copy_revision(&mut revisions, source, hash)?;
                }
                check_deployment_root(&project.root, parent, &globals)?;
                verify_destination(dest, previous)?;
                tx.reserve(dest)?;
                transaction::rename(&stage, dest)?;
                report.push_ok(LinkResult {
                    skill_id: entry.skill_id.clone(),
                    skill_name: name,
                    agent_id: scope.into(),
                    status: if linked {
                        LinkStatus::Linked
                    } else {
                        LinkStatus::Copied
                    },
                    message: None,
                });
                entries.push(entry);
            }
            for (dest, source) in borrowed {
                check_deployment_root(&project.root, dest.parent().unwrap(), &globals)?;
                if !matches_backlink(&source, &dest) {
                    return Err(Error::invalid(format!(
                        "已收录的原入口发生变化：{}",
                        dest.display()
                    )));
                }
            }
            next.project_mut(id).unwrap().managed_entries = entries;
            self.store().save_in_transaction(&mut tx, &next)?;
            Ok(report)
        })();
        match operation {
            Ok(report) => {
                tx.commit()?;
                *config = next;
                Ok(report)
            }
            Err(e) => {
                tx.rollback()?;
                Err(e)
            }
        }
    }
}

/// Resolve the effective payloads without rewriting any of the saved references.
fn resolve_sources(
    config: &AppConfig,
    project: &ProjectBinding,
    ids: &[String],
    views: &[SkillView],
) -> Result<Vec<Skill>> {
    let views_by_id: HashMap<_, _> = views.iter().map(|v| (v.skill.id.as_str(), v)).collect();
    let mut selected: Vec<&SkillView> = Vec::new();
    let mut by_name = HashMap::new();
    let mut seen = HashSet::new();
    for id in ids.iter().filter(|id| seen.insert(*id)) {
        let view = *views_by_id
            .get(id.as_str())
            .ok_or_else(|| Error::NotFound(format!("skill {id}")))?;
        match by_name.entry(view.skill.name.as_str()) {
            Entry::Vacant(index) => {
                index.insert(selected.len());
                selected.push(view);
            }
            Entry::Occupied(index) => {
                let previous = &mut selected[*index.get()];
                if previous.catalog_key() != view.catalog_key() {
                    return Err(Error::invalid(format!(
                        "项目包含同目录名的多个 skill：{}（内容不同或无法安全合并）",
                        view.skill.name
                    )));
                }
                if source_priority(config, project, &view.skill)
                    > source_priority(config, project, &previous.skill)
                {
                    *previous = view;
                }
            }
        }
    }
    selected
        .into_iter()
        .map(|view| super::variants::for_project(config, &view.skill))
        .collect()
}

fn source_priority(config: &AppConfig, project: &ProjectBinding, skill: &Skill) -> u8 {
    // A collected original can be reused only by its own, still-valid source.
    if PROJECT_DEPLOYMENT_DIRS.iter().any(|(root, _)| {
        collected_backlink(
            config,
            &skill.id,
            &skill.source_path,
            &project.root.join(root).join(&skill.name),
        )
    }) {
        3
    } else if project.skill_ids.contains(&skill.id) {
        // An explicit choice wins over the deployed source inherited from a group.
        2
    } else {
        u8::from(
            project
                .managed_entries
                .iter()
                .any(|e| e.skill_id == skill.id),
        )
    }
}

pub(super) fn collected_backlink(
    config: &AppConfig,
    skill_id: &str,
    source: &Path,
    target: &Path,
) -> bool {
    config.skill_provenance.get(skill_id).is_some_and(|record| {
        paths::is_same_path(
            &paths::physical_entry_path(&record.original_path),
            &paths::physical_entry_path(target),
        ) && matches_backlink(source, target)
    })
}

/// Only mutate known, non-redirected project directories; never touch global or Hub roots.
fn check_deployment_root(project: &Path, root: &Path, globals: &[PathBuf]) -> Result<()> {
    if !PROJECT_DEPLOYMENT_DIRS
        .iter()
        .any(|(relative, _)| project.join(relative) == root)
    {
        return Err(Error::invalid("项目部署路径不属于此项目"));
    }
    if scanner::is_symlink_or_junction(root)
        || root.parent().is_some_and(scanner::is_symlink_or_junction)
    {
        return Err(Error::invalid(format!(
            "项目 Skill 目录被重定向：{}",
            root.display()
        )));
    }
    linker::ensure_distinct_roots(root, globals)
}

fn matches_backlink(source: &Path, target: &Path) -> bool {
    scanner::is_symlink_or_junction(target)
        && target.join(scanner::SKILL_FILE).is_file()
        && paths::paths_alias(source, target)
}

fn remember_copy_revision(
    revisions: &mut HashMap<PathBuf, String>,
    source: &Path,
    hash: String,
) -> Result<()> {
    match revisions.entry(source.to_path_buf()) {
        Entry::Vacant(entry) => {
            entry.insert(hash);
        }
        Entry::Occupied(entry) if entry.get() == &hash => {}
        Entry::Occupied(_) => {
            return Err(Error::invalid(format!(
                "Skill 来源在写入两个项目入口之间发生变化，请重试：{}",
                source.display()
            )))
        }
    }
    Ok(())
}

fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn is_owned(entry: &ProjectEntry) -> bool {
    let path = &entry.target_path;
    if scanner::is_symlink_or_junction(path) {
        return scanner::link_destination(path)
            .is_ok_and(|source| paths::paths_alias(&source, &entry.source_path));
    }
    scanner::read_copy_sidecar(path).is_some_and(|meta| {
        meta.skill_id == entry.skill_id
            && paths::paths_alias(&meta.source_path, &entry.source_path)
            && scanner::dir_content_hash(path).is_ok_and(|h| h == meta.source_hash)
    })
}

fn verify_destination(path: &Path, previous: Option<&ProjectEntry>) -> Result<()> {
    if exists(path)? && !previous.is_some_and(is_owned) {
        return Err(Error::invalid(format!(
            "目标发生变化，请刷新后重试：{}",
            path.display()
        )));
    }
    Ok(())
}

fn name(entry: &ProjectEntry) -> String {
    entry
        .target_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| entry.skill_id.clone())
}

fn untouched_entry(entry: &ProjectEntry, tracked: bool) -> UntouchedCopy {
    let reason = changed_reason(linker::link_status(&entry.source_path, &entry.target_path));
    UntouchedCopy {
        skill_id: entry.skill_id.clone(),
        name: name(entry),
        path: entry.target_path.clone(),
        reason: reason.into(),
        tracked,
    }
}

fn changed_reason(status: LinkStatus) -> &'static str {
    match status {
        LinkStatus::CopyModified | LinkStatus::CopyConflict => "副本已被修改",
        LinkStatus::CopyDamaged => "副本已损坏",
        _ => "已被替换",
    }
}

pub fn project_deployment(project: &ProjectBinding) -> Option<ProjectDeployment> {
    if !project.is_enabled() {
        return None;
    }
    let mut skill_ids = Vec::new();
    let mut stale = false;
    let mut problems = Vec::new();
    let mut accounted: HashSet<_> = project
        .managed_entries
        .iter()
        .map(|e| e.target_path.clone())
        .collect();
    for entry in &project.managed_entries {
        if let Some(folder) = entry.target_path.file_name() {
            for (relative, _) in PROJECT_DEPLOYMENT_DIRS {
                let target = project.root.join(relative).join(folder);
                if accounted.insert(target.clone())
                    && !matches_backlink(&entry.source_path, &target)
                {
                    problems.push(format!(
                        "{}：原入口已失效",
                        target
                            .strip_prefix(&project.root)
                            .unwrap_or(&target)
                            .display()
                    ));
                }
            }
        }
        if !skill_ids.contains(&entry.skill_id) {
            skill_ids.push(entry.skill_id.clone());
        }
        let status = linker::link_status(&entry.source_path, &entry.target_path);
        match status {
            LinkStatus::Linked if entry.target_path.join(scanner::SKILL_FILE).is_file() => {}
            LinkStatus::Copied => {}
            LinkStatus::CopyStale => stale = true,
            status => {
                let reason = if status == LinkStatus::NotLinked {
                    "已不存在"
                } else {
                    changed_reason(status)
                };
                problems.push(format!(
                    "{}：{reason}",
                    entry
                        .target_path
                        .strip_prefix(&project.root)
                        .unwrap_or(&entry.target_path)
                        .display()
                ));
            }
        }
    }
    Some(ProjectDeployment {
        skill_ids,
        stale,
        issue: (!problems.is_empty()).then(|| problems.join("；")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_from_the_same_source_must_have_the_same_revision() {
        let mut revisions = HashMap::new();
        let source = Path::new("skill");
        remember_copy_revision(&mut revisions, source, "first".into()).unwrap();
        remember_copy_revision(&mut revisions, Path::new("another"), "second".into()).unwrap();
        remember_copy_revision(&mut revisions, source, "first".into()).unwrap();
        assert!(remember_copy_revision(&mut revisions, source, "second".into()).is_err());
    }
}
