#[path = "support.rs"]
mod support;
use serial_test::serial;
use skill_studio_core::{
    models::{
        project::{ProjectBinding, ProjectSelection},
        skill::{skill_id_for, LinkMode},
    },
    services::{project_write::project_deployment, scanner},
};
use std::fs;
use support::Env;
fn selection(ids: Vec<String>, groups: &[&str]) -> ProjectSelection {
    ProjectSelection {
        skill_ids: ids,
        group_ids: groups.iter().map(|id| (*id).into()).collect(),
        link_mode: LinkMode::Copy,
    }
}

#[test]
#[serial]
fn selection_and_files_commit_together_and_deselection_removes_only_owned_copies() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    studio.save_config(&c).unwrap();
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    let manual = env.write_simple_skill(&root.join(".agents/skills"), "manual");
    studio
        .write_project(&mut c, "p", Some(selection(vec![id.clone()], &[])))
        .unwrap();
    assert_eq!(
        studio.load_config().unwrap().projects[0].skill_ids,
        vec![id]
    );
    assert!(root.join(".agents/skills/demo/SKILL.md").is_file());
    assert!(root.join(".claude/skills/demo/SKILL.md").is_file());
    assert!(!root.join(".codex/skills/demo").exists());
    assert_eq!(c.projects[0].managed_entries.len(), 2);
    studio
        .write_project(&mut c, "p", Some(selection(vec![], &[])))
        .unwrap();
    assert!(!root.join(".agents/skills/demo").exists());
    assert!(manual.exists());
    assert!(studio.load_config().unwrap().projects[0]
        .skill_ids
        .is_empty());
}

#[test]
#[serial]
fn conflict_does_not_save_selection_or_touch_existing_files() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    studio.save_config(&c).unwrap();
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    let foreign = env.write_simple_skill(&root.join(".claude/skills"), "demo");
    let hash = scanner::dir_content_hash(&foreign).unwrap();
    let before = fs::read(studio.store().config_path()).unwrap();
    assert!(studio
        .write_project(&mut c, "p", Some(selection(vec![id], &[])))
        .is_err());
    assert!(c.projects[0].skill_ids.is_empty());
    assert_eq!(before, fs::read(studio.store().config_path()).unwrap());
    assert_eq!(hash, scanner::dir_content_hash(&foreign).unwrap());
    assert!(!root.join(".agents/skills/demo").exists());
}

#[test]
#[serial]
fn a_modified_owned_copy_is_left_in_place_on_deselection_and_refresh() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    let source = env.write_simple_skill(&env.hub(), "demo");
    env.write_simple_skill(&env.hub(), "other");
    let views = studio.scan_skills(&c).unwrap();
    let id = |name: &str| {
        views
            .iter()
            .find(|v| v.skill.name == name)
            .unwrap()
            .skill
            .id
            .clone()
    };
    studio
        .write_project(&mut c, "p", Some(selection(vec![id("demo")], &[])))
        .unwrap();
    let dest = root.join(".agents/skills/demo/SKILL.md");
    fs::write(&dest, "local edits").unwrap();
    // 源也变了、又加了新成员：被改过的副本不覆盖，仍归项目管理；其余照常写入
    fs::write(source.join("SKILL.md"), "source edits").unwrap();
    let report = studio
        .write_project(
            &mut c,
            "p",
            Some(selection(vec![id("demo"), id("other")], &[])),
        )
        .unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), "local edits");
    assert!(root.join(".agents/skills/other/SKILL.md").is_file());
    assert_eq!(
        report
            .untouched
            .iter()
            .map(|u| (u.name.as_str(), u.reason.as_str(), u.tracked))
            .collect::<Vec<_>>(),
        [("demo", "副本已被修改", true)]
    );
    assert_eq!(c.projects[0].managed_entries.len(), 4);
    // 取消选择：不删，交还给用户，不再记为项目的部署
    let report = studio
        .write_project(&mut c, "p", Some(selection(vec![id("other")], &[])))
        .unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), "local edits");
    assert_eq!(
        report
            .untouched
            .iter()
            .map(|u| (u.name.as_str(), u.tracked))
            .collect::<Vec<_>>(),
        [("demo", false)]
    );
    assert_eq!(
        c.projects[0]
            .managed_entries
            .iter()
            .map(|e| e.skill_id.clone())
            .collect::<Vec<_>>(),
        [id("other"), id("other")]
    );
}

#[test]
#[serial]
fn interrupted_project_write_restores_configuration_and_deployments() {
    let env = Env::new();
    let studio = env.studio();
    let c = studio.load_config().unwrap();
    studio.save_config(&c).unwrap();
    let before = fs::read(studio.store().config_path()).unwrap();
    let dest = env.path().join("project/skill");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("SKILL.md"), "old").unwrap();
    let backup = dest.with_extension("backup");
    fs::rename(&dest, &backup).unwrap();
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("SKILL.md"), "new").unwrap();
    let config_path = studio.store().config_path();
    let config_backup = config_path.with_extension("backup");
    fs::rename(&config_path, &config_backup).unwrap();
    fs::write(&config_path, "bad").unwrap();
    let journal = studio.store().dir().join("project-write.json");
    fs::write(
        &journal,
        serde_json::to_vec(&serde_json::json!({
            "journal": journal, "committed": false,
            "entries": [
                {"target": dest, "backup": backup, "existed": true},
                {"target": config_path, "backup": config_backup, "existed": true}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    studio.load_config().unwrap();
    assert_eq!(fs::read(studio.store().config_path()).unwrap(), before);
    assert_eq!(fs::read_to_string(dest.join("SKILL.md")).unwrap(), "old");
}

#[test]
#[serial]
fn project_toggle_preserves_selection_and_manual_files_and_leaves_modified_deployments() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    let manual = env.write_simple_skill(&root.join(".agents/skills"), "manual");
    let selected = selection(vec![id.clone()], &[]);
    studio.write_project(&mut c, "p", Some(selected)).unwrap();
    for _ in 0..2 {
        studio.set_project_enabled(&mut c, "p", false).unwrap();
        c = studio.load_config().unwrap();
        assert!(c.projects[0].managed_entries.is_empty());
        assert_eq!(c.projects[0].skill_ids, vec![id.clone()]);
        assert!(manual.join("SKILL.md").exists());
        assert!(!root.join(".agents/skills/demo").exists());
        assert!(!root.join(".claude/skills/demo").exists());
        studio.set_project_enabled(&mut c, "p", true).unwrap();
        assert_eq!(c.projects[0].managed_entries.len(), 2);
    }
    let modified = root.join(".claude/skills/demo/SKILL.md");
    fs::write(&modified, "user changes").unwrap();
    // 被改过的副本不再拦住停用：原样留下并报告，其余照常撤回
    let report = studio.set_project_enabled(&mut c, "p", false).unwrap();
    assert_eq!(fs::read_to_string(modified).unwrap(), "user changes");
    assert!(!root.join(".agents/skills/demo").exists());
    assert!(c.projects[0].managed_entries.is_empty());
    assert_eq!(
        report
            .untouched
            .iter()
            .map(|u| (u.reason.as_str(), u.tracked))
            .collect::<Vec<_>>(),
        [("副本已被修改", false)]
    );
}

#[test]
#[serial]
fn deployment_status_aggregates_shared_and_claude_entries() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    let source = env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    studio
        .write_project(&mut c, "p", Some(selection(vec![id.clone()], &[])))
        .unwrap();
    let deployed = project_deployment(&c.projects[0]).unwrap();
    assert_eq!(deployed.skill_ids, [id]);
    assert!(!deployed.stale && deployed.issue.is_none());

    fs::write(source.join("SKILL.md"), "newer").unwrap();
    assert!(project_deployment(&c.projects[0]).unwrap().stale);
    fs::write(root.join(".claude/skills/demo/SKILL.md"), "local").unwrap();
    let deployed = project_deployment(&c.projects[0]).unwrap();
    assert!(deployed.stale);
    // Diagnostics use the platform's path display, but the entry and reason must match.
    let modified = deployed.issue.unwrap().replace('\\', "/");
    assert!(
        modified.contains(".claude/skills/demo：副本已被修改"),
        "{modified}"
    );
    fs::remove_dir_all(root.join(".agents/skills/demo")).unwrap();
    let deployed = project_deployment(&c.projects[0]).unwrap();
    let missing = deployed.issue.unwrap().replace('\\', "/");
    assert!(
        missing.contains(".agents/skills/demo：已不存在"),
        "{missing}"
    );
    studio.set_project_enabled(&mut c, "p", false).unwrap();
    assert!(project_deployment(&c.projects[0]).is_none());
}

#[test]
#[serial]
fn shared_enable_does_not_claim_an_existing_manual_skill() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    let manual = env.write_simple_skill(&root.join(".agents/skills"), "demo");
    env.write_simple_skill(&env.hub(), "demo");
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    assert!(studio
        .write_project(&mut c, "p", Some(selection(vec![id], &[])))
        .is_err());
    assert!(manual.join("SKILL.md").is_file());
    assert!(!root.join(".claude/skills/demo").exists());
    assert!(!c.projects[0].is_enabled());
}

#[cfg(unix)]
#[test]
#[serial]
fn shared_deployment_does_not_follow_a_redirected_project_directory() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir_all(&root).unwrap();
    // Even a dangling alias must never redirect project writes.
    std::os::unix::fs::symlink(".codex", root.join(".agents")).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    let error = studio
        .write_project(&mut c, "p", Some(selection(vec![id], &[])))
        .unwrap_err();
    assert!(error.to_string().contains("被重定向"), "{error}");
    assert!(!root.join(".agents/skills/demo").exists());
    assert!(c.projects[0].managed_entries.is_empty());
}

#[cfg(unix)]
#[test]
#[serial]
fn project_links_can_be_reapplied_and_replaced_by_copies() {
    for mode in [LinkMode::Symlink, LinkMode::Auto] {
        let env = Env::new();
        let studio = env.studio();
        let mut config = studio.load_config().unwrap();
        let root = env.path().join("project");
        fs::create_dir(&root).unwrap();
        config
            .projects
            .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
        let alpha = env.write_simple_skill(&env.hub(), "alpha");
        env.write_simple_skill(&env.hub(), "beta");
        let views = studio.scan_skills(&config).unwrap();
        let alpha_id = views
            .iter()
            .find(|v| v.skill.name == "alpha")
            .unwrap()
            .skill
            .id
            .clone();
        let mut members = selection(vec![alpha_id], &[]);
        members.link_mode = mode;
        studio
            .write_project(&mut config, "p", Some(members.clone()))
            .unwrap();
        for root_dir in [".agents/skills", ".claude/skills"] {
            assert!(root.join(root_dir).join("alpha").is_symlink());
        }
        studio.write_project(&mut config, "p", None).unwrap();
        members.skill_ids = views.into_iter().map(|view| view.skill.id).collect();
        studio
            .write_project(&mut config, "p", Some(members.clone()))
            .unwrap();
        members.link_mode = LinkMode::Copy;
        studio
            .write_project(&mut config, "p", Some(members))
            .unwrap();
        for root_dir in [".agents/skills", ".claude/skills"] {
            for name in ["alpha", "beta"] {
                let entry = root.join(root_dir).join(name);
                assert!(entry.join("SKILL.md").is_file());
                assert!(!entry.is_symlink());
            }
        }
        assert!(alpha.join("SKILL.md").is_file());
    }
}

#[cfg(unix)]
#[test]
#[serial]
fn project_reuses_a_collected_backlink_without_claiming_it() {
    let env = Env::new();
    let studio = env.studio();
    let mut config = studio.load_config().unwrap();
    let root = env.path().join("project");
    let original = env.write_simple_skill(&root.join(".agents/skills"), "demo");
    config
        .projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    assert_eq!(
        studio
            .project_uncollected_skill_count(&config, &config.projects[0])
            .unwrap(),
        1
    );
    let skill = studio
        .collect_project_skill(&mut config, "p", &original)
        .unwrap();
    assert_eq!(
        studio
            .project_uncollected_skill_count(&config, &config.projects[0])
            .unwrap(),
        0
    );
    let target = root.join(".claude/skills/demo");
    let other_source = env.write_simple_skill(&env.agents_skills(), "demo");
    let mut members = selection(vec![skill_id_for(&other_source), skill.id.clone()], &[]);
    // Prefer the collected source over an equivalent source listed first, without
    // taking ownership of its original entry.
    // With two links to one source, the local scan must still distinguish the original entry.
    members.link_mode = LinkMode::Symlink;
    let report = studio
        .write_project(&mut config, "p", Some(members))
        .unwrap();
    assert_eq!(report.success.len(), 1);
    assert!(original.is_symlink() && target.join("SKILL.md").is_file());
    let project = &config.projects[0];
    assert_eq!(project.managed_entries.len(), 1);
    assert_eq!(project.managed_entries[0].target_path, target);
    assert!(project_deployment(project).unwrap().issue.is_none());
    let entries = studio.project_local_skills(&config, project).unwrap();
    let original_entry = entries.iter().find(|e| e.entry.path == original).unwrap();
    assert!(original_entry.collected && !original_entry.managed);
    assert_eq!(
        original_entry.source_skill_id.as_deref(),
        Some(skill.id.as_str())
    );
    let managed = entries.iter().find(|e| e.entry.path == target).unwrap();
    assert!(managed.managed);
    assert_eq!(managed.source_skill_id, original_entry.source_skill_id);

    fs::remove_file(&original).unwrap();
    let other = env.write_simple_skill(&env.hub(), "other");
    std::os::unix::fs::symlink(&other, &original).unwrap();
    assert!(project_deployment(&config.projects[0])
        .unwrap()
        .issue
        .unwrap()
        .contains(".agents/skills/demo"));
    assert!(studio.write_project(&mut config, "p", None).is_err());
    fs::remove_file(&original).unwrap();
    std::os::unix::fs::symlink(&skill.source_path, &original).unwrap();
    studio.set_project_enabled(&mut config, "p", false).unwrap();
    assert!(original.is_symlink() && original.join("SKILL.md").is_file());
    assert!(!target.exists());
    assert!(project_deployment(&config.projects[0]).is_none());
}

#[cfg(unix)]
#[test]
#[serial]
fn missing_deployment_roots_cannot_be_created_inside_an_aliased_source() {
    let env = Env::new();
    let studio = env.studio();
    let mut config = studio.load_config().unwrap();
    let source = env.write_simple_skill(&env.hub(), "demo");
    let root = env.path().join("project");
    std::os::unix::fs::symlink(&source, &root).unwrap();
    config
        .projects
        .push(ProjectBinding::new("p".into(), "P".into(), root));
    let id = studio.scan_skills(&config).unwrap()[0].skill.id.clone();
    let err = studio
        .write_project(&mut config, "p", Some(selection(vec![id], &[])))
        .unwrap_err();
    assert!(err.to_string().contains("重叠"), "{err}");
    assert!(!source.join(".agents").exists());
    assert!(!source.join(".claude").exists());
}

#[test]
#[serial]
fn disabling_does_not_resolve_groups_that_have_been_deleted() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    studio
        .write_project(&mut c, "p", Some(selection(vec![id], &[])))
        .unwrap();
    c.projects[0].group_ids = vec!["gone-group".into()];
    assert!(studio.write_project(&mut c, "p", None).is_err());
    studio.set_project_enabled(&mut c, "p", false).unwrap();
    assert!(!root.join(".agents/skills/demo").exists());
    assert!(!root.join(".claude/skills/demo").exists());
    assert_eq!(c.projects[0].group_ids, ["gone-group"]);
}

#[test]
#[serial]
fn project_sharing_is_independent_of_global_agent_management() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    env.write_simple_skill(&env.hub(), "demo");
    let id = studio.scan_skills(&c).unwrap()[0].skill.id.clone();
    c.settings.disabled_agents = vec!["codex".into()];
    studio
        .write_project(&mut c, "p", Some(selection(vec![id], &[])))
        .unwrap();
    studio
        .set_agent_management(&mut c, "claude-code", false)
        .unwrap();
    assert!(root.join(".agents/skills/demo/SKILL.md").is_file());
    assert!(root.join(".claude/skills/demo/SKILL.md").is_file());
    assert_eq!(c.projects[0].managed_entries.len(), 2);
}

#[test]
#[serial]
fn equal_sources_from_two_groups_share_one_deployment_until_they_diverge() {
    let env = Env::new();
    let studio = env.studio();
    let mut config = studio.load_config().unwrap();
    let a = env.write_simple_skill(&env.hub(), "demo");
    let b = env.write_simple_skill(&env.agents_skills(), "demo");
    let (id_a, id_b) = (skill_id_for(&a), skill_id_for(&b));
    for (group, id) in [("a", &id_a), ("b", &id_b)] {
        studio
            .save_group(&mut config, group.into(), group, vec![id.clone()])
            .unwrap();
    }
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    config
        .projects
        .push(ProjectBinding::new("p".into(), "P".into(), root.clone()));
    let report = studio
        .write_project(&mut config, "p", Some(selection(vec![], &["a", "b"])))
        .unwrap();
    assert_eq!(report.success.len(), 2);
    assert_eq!(
        project_deployment(&config.projects[0])
            .unwrap()
            .skill_ids
            .as_slice(),
        std::slice::from_ref(&id_a)
    );
    // Implicit group order changes leave the deployment on A.
    studio
        .write_project(&mut config, "p", Some(selection(vec![], &["b", "a"])))
        .unwrap();
    assert_eq!(
        project_deployment(&config.projects[0])
            .unwrap()
            .skill_ids
            .as_slice(),
        std::slice::from_ref(&id_a)
    );
    // A direct source switch wins even if a bound group still uses A.
    let changed = studio
        .write_project(
            &mut config,
            "p",
            Some(selection(vec![id_b.clone()], &["a", "b"])),
        )
        .unwrap();
    assert_eq!(changed.success.len(), 2);
    assert!(changed.success.iter().all(|write| write.skill_id == id_b));
    assert_eq!(
        config.projects[0].skill_ids.as_slice(),
        std::slice::from_ref(&id_b)
    );
    assert_eq!(
        project_deployment(&config.projects[0]).unwrap().skill_ids,
        [id_b]
    );

    let shared = root.join(".agents/skills/demo/SKILL.md");
    let before = fs::read(&shared).unwrap();
    fs::write(a.join("notes.txt"), "different").unwrap();
    let error = studio.write_project(&mut config, "p", None).unwrap_err();
    assert!(error.to_string().contains("内容不同"), "{error}");
    assert_eq!(fs::read(&shared).unwrap(), before);
    assert_eq!(config.projects[0].managed_entries.len(), 2);
}

#[test]
#[serial]
fn project_members_keep_explicit_then_group_order_and_deduplicate() {
    let env = Env::new();
    let studio = env.studio();
    let mut c = studio.load_config().unwrap();
    env.write_simple_skill(&env.hub(), "alpha");
    env.write_simple_skill(&env.hub(), "beta");
    let views = studio.scan_skills(&c).unwrap();
    let id = |name: &str| {
        views
            .iter()
            .find(|v| v.skill.name == name)
            .unwrap()
            .skill
            .id
            .clone()
    };
    let (alpha, beta) = (id("alpha"), id("beta"));
    studio
        .save_group(
            &mut c,
            "g".into(),
            "Group",
            vec![alpha.clone(), beta.clone()],
        )
        .unwrap();
    let root = env.path().join("project");
    fs::create_dir(&root).unwrap();
    c.projects
        .push(ProjectBinding::new("p".into(), "P".into(), root));
    studio
        .write_project(
            &mut c,
            "p",
            Some(selection(
                vec![beta.clone(), alpha.clone(), beta.clone()],
                &["g"],
            )),
        )
        .unwrap();
    let order: Vec<_> = c.projects[0]
        .managed_entries
        .iter()
        .map(|e| e.skill_id.clone())
        .collect();
    assert_eq!(order, vec![beta.clone(), beta, alpha.clone(), alpha]);
}
