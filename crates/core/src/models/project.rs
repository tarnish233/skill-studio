use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    agent::{AgentDescriptor, AGENTS},
    same_members,
    skill::LinkMode,
};

pub const SHARED_SKILL_DIR: &str = ".agents/skills";
pub const CLAUDE_SKILL_DIR: &str = ".claude/skills";
pub const SHARED_SKILL_SOURCE: &str = "agent";

/// Both write destinations expose the same payload, including the Claude compatibility entry.
pub const PROJECT_DEPLOYMENT_DIRS: [(&str, &str); 2] = [
    (SHARED_SKILL_DIR, SHARED_SKILL_SOURCE),
    (CLAUDE_SKILL_DIR, "claude-code"),
];

pub(crate) struct ProjectScanRoot {
    pub path: PathBuf,
    pub agent: Option<&'static AgentDescriptor>,
}

impl ProjectScanRoot {
    pub fn source(&self) -> &'static str {
        self.agent.map_or(SHARED_SKILL_SOURCE, |agent| agent.id)
    }
}

/// Discover project-authored skills in the shared directory and in native Agent roots.
pub(crate) fn scan_roots(project: &Path) -> impl Iterator<Item = ProjectScanRoot> + '_ {
    std::iter::once(ProjectScanRoot {
        path: project.join(SHARED_SKILL_DIR),
        agent: None,
    })
    .chain(AGENTS.iter().filter_map(move |agent| {
        Some(ProjectScanRoot {
            path: agent.project_root(project)?,
            agent: Some(agent),
        })
    }))
}

/// 项目级 skill 绑定：同一组成员供这个项目里的 Agent 共享。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBinding {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    #[serde(default)]
    pub skill_ids: Vec<String>,
    /// 也可以整组绑到项目
    #[serde(default)]
    pub group_ids: Vec<String>,
    /// 项目级**默认 Copy**：项目 skill 通常要进 git 给团队共享，
    /// 而 symlink 进 git 只是一个指向本机绝对路径的文本文件，别人拉下来就是断链。
    #[serde(default = "default_project_link_mode")]
    pub link_mode: LinkMode,
    /// Exact shared deployments owned by this project; never infer ownership from a name alone.
    #[serde(default, rename = "sharedEntries")]
    pub managed_entries: Vec<ProjectEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEntry {
    pub skill_id: String,
    pub source_path: PathBuf,
    pub target_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectSelection {
    pub skill_ids: Vec<String>,
    pub group_ids: Vec<String>,
    pub link_mode: LinkMode,
}

impl ProjectSelection {
    /// Member order is not an edit conflict.
    pub fn matches(&self, project: &ProjectBinding) -> bool {
        same_members(&self.skill_ids, &project.skill_ids)
            && same_members(&self.group_ids, &project.group_ids)
            && self.link_mode == project.link_mode
    }

    pub fn store_in(self, project: &mut ProjectBinding) {
        project.skill_ids = self.skill_ids;
        project.group_ids = self.group_ids;
        project.link_mode = self.link_mode;
    }
}

fn default_project_link_mode() -> LinkMode {
    LinkMode::Copy
}

/// 整个项目的 Skill 部署状态，不包括项目自行维护的文件。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDeployment {
    pub skill_ids: Vec<String>,
    /// 有副本落后于 Hub：重新写入即可。
    pub stale: bool,
    /// 部署出了问题（副本被修改、被替换或已不存在），需要用户处理；Studio 不会覆盖
    pub issue: Option<String>,
}

impl ProjectBinding {
    pub fn new(id: String, name: String, root: PathBuf) -> Self {
        Self {
            id,
            name,
            root,
            skill_ids: Vec::new(),
            group_ids: Vec::new(),
            link_mode: LinkMode::Copy,
            managed_entries: Vec::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        !self.managed_entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_defaults_to_copy_mode() {
        let p = ProjectBinding::new("p1".into(), "web".into(), PathBuf::from("/tmp/web"));
        assert_eq!(p.link_mode, LinkMode::Copy);
    }

    #[test]
    fn missing_link_mode_deserializes_to_copy() {
        // 老配置里没有 linkMode 字段时，必须回落到 Copy 而不是 Auto，
        // 否则项目 skill 会变成不可提交的 symlink
        let json = r#"{"id":"p1","name":"web","root":"/tmp/web"}"#;
        let p: ProjectBinding = serde_json::from_str(json).unwrap();
        assert_eq!(p.link_mode, LinkMode::Copy);
    }
}
