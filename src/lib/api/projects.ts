import { invoke } from "@/lib/api/transport";
import type {
  LinkMode,
  LinkReport,
  ProjectBinding,
  TokenEstimate,
  Skill,
} from "@/types";

/** 项目成员：单独选的 skill、绑定的分组与写入方式 */
export interface ProjectMembers {
  skillIds: string[];
  groupIds: string[];
  linkMode: LinkMode;
}

export interface ProjectWriteResult extends LinkReport {
  effect: "none" | "saved" | "deployed";
  enabled: boolean;
}

export interface ProjectLocalSkill {
  tokens?: TokenEstimate;
  disabled: boolean;
  storagePath: string;
  collected: boolean;
  managed: boolean;
  sourceSkillId?: string;
  name: string;
  path: string;
  agentId: string;
  frontmatter?: {
    description?: string;
    malformed: boolean;
    error?: string;
  };
}

export const projectsApi = {
  async collectLocal(projectId: string, path: string): Promise<Skill> {
    return await invoke("collect_project_skill", { projectId, path });
  },
  async setLocalEnabled(
    projectId: string,
    path: string,
    enabled: boolean,
  ): Promise<void> {
    return await invoke("set_project_skill_enabled", {
      projectId,
      path,
      enabled,
    });
  },
  async deleteLocalSkill(projectId: string, path: string): Promise<void> {
    return await invoke("delete_project_local_skill", { projectId, path });
  },
  async localSkills(projectId: string): Promise<ProjectLocalSkill[]> {
    return await invoke("list_project_skills", { projectId });
  },
  /** 用已保存的成员启用或停用项目共享 Skill。 */
  async setEnabled(
    projectId: string,
    enabled: boolean,
  ): Promise<ProjectWriteResult> {
    return await invoke("set_project_enabled", { projectId, enabled });
  },
  /** 按已保存的成员更新项目共享入口。 */
  async reapply(projectId: string): Promise<ProjectWriteResult> {
    return await invoke("reapply_project", { projectId });
  },
  /**
   * 已启用共享时保存并写入；未启用时只保存。
   * `expected` 是打开详情时的成员：别处改过就拒绝保存，不覆盖
   */
  async save(
    projectId: string,
    members: ProjectMembers,
    expected: ProjectMembers | null,
  ): Promise<ProjectWriteResult> {
    return await invoke("save_project", { projectId, members, expected });
  },
  async reorder(projectIds: string[]): Promise<ProjectBinding[]> {
    return await invoke("reorder_projects", { projectIds });
  },
  async list(): Promise<ProjectBinding[]> {
    return await invoke("list_projects");
  },

  async create(name: string, root: string): Promise<ProjectBinding> {
    return await invoke("create_project", { name, root });
  },

  /** 只删绑定，不动已写进项目目录的文件（可能已提交进 git） */
  async remove(projectId: string): Promise<void> {
    await invoke("delete_project", { projectId });
  },

  async writeGitignore(projectId: string): Promise<boolean> {
    return await invoke("write_project_gitignore", { projectId });
  },

  async pickDirectory(defaultPath?: string): Promise<string | null> {
    return await invoke("pick_directory", {
      defaultPath: defaultPath ?? null,
    });
  },
};
