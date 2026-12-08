import { screen, fireEvent, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { ProjectsPage } from "@/pages/ProjectsPage";
import type { ProjectLocalSkill } from "@/lib/api/projects";
import type { Group, SkillView } from "@/types";
import {
  calls,
  claudeAgent,
  codexAgent,
  emptyReport,
  handlers,
  makeGroup,
  makeProject,
  makeSkill,
} from "./mocks/tauri";
import { renderWithProviders } from "./utils/render";

function setupSkills() {
  handlers.set("list_agents", () => [claudeAgent, codexAgent]);
  handlers.set("scan_skills", () => [
    makeSkill({
      id: "a",
      name: "Alpha",
      tokens: { skillMd: 400, extras: 100 },
    }),
    makeSkill({ id: "b", name: "Beta", tokens: { skillMd: 1200, extras: 0 } }),
    // 没被任何项目用到，不该出现在合计里
    makeSkill({ id: "c", name: "Gamma", tokens: { skillMd: 900, extras: 0 } }),
  ]);
}

it("项目卡片上的 token 体量按「直接绑定 + 绑定分组」去重后合计", async () => {
  setupSkills();
  handlers.set("list_groups", () => [
    makeGroup({ id: "g1", name: "Dev", skillIds: ["a", "b"] }),
  ]);
  handlers.set("list_projects", () => [
    // a 既单独绑定又在 g1 里 —— 只占一份文件，只该算一次
    makeProject({
      id: "p1",
      name: "webapp",
      skillIds: ["a"],
      groupIds: ["g1"],
    }),
    makeProject({ id: "p2", name: "docs", skillIds: [], groupIds: [] }),
  ]);
  renderWithProviders(<ProjectsPage />);
  // 400 + 100（附带文件）+ 1200，Alpha 不因为"既直接绑定又在组里"被数两遍
  expect(await screen.findByText("≈ 1.7k tokens")).toBeInTheDocument();
  // 什么都没绑的项目不显示这个徽标
  expect(screen.getAllByText(/tokens$/)).toHaveLength(1);
});

it("绑定的所有分组都计入 —— 分组不区分当年用哪个 Agent 创建", async () => {
  setupSkills();
  handlers.set("list_groups", () => [
    makeGroup({ id: "g1", name: "Codex 组", skillIds: ["b"] }),
    makeGroup({ id: "g2", name: "共享组", skillIds: ["c"] }),
  ]);
  handlers.set("list_projects", () => [
    makeProject({
      id: "p1",
      name: "webapp",
      skillIds: ["a"],
      groupIds: ["g1", "g2"],
    }),
  ]);
  renderWithProviders(<ProjectsPage />);
  // a(500) + b(1200) + c(900)，两个分组都计入
  expect(await screen.findByText("≈ 2.6k tokens")).toBeInTheDocument();
});

it("还没启用共享的项目也按成员显示 token 体量，与分组卡片一致", async () => {
  setupSkills();
  handlers.set("list_groups", () => [
    makeGroup({ id: "g1", name: "Dev", skillIds: ["a", "b"] }),
  ]);
  handlers.set("list_projects", () => [
    makeProject({
      id: "p1",
      name: "webapp",
      skillIds: ["a"],
      groupIds: ["g1"],
    }),
    makeProject({ id: "p2", name: "docs" }),
  ]);
  renderWithProviders(<ProjectsPage />);
  expect(await screen.findByText("≈ 1.7k tokens")).toBeInTheDocument();
  // 没有成员的项目不显示这个徽标
  expect(screen.getAllByText(/tokens$/)).toHaveLength(1);
});

it("项目卡片统一启停共享 Skill，不传 Agent", async () => {
  setupSkills();
  handlers.set("list_projects", () => [
    makeProject({
      id: "active",
      name: "Active",
      skillIds: ["a"],
      deployment: { skillIds: ["a"], stale: false },
    }),
    makeProject({ id: "draft", name: "Draft", skillIds: ["a"] }),
  ]);
  handlers.set("set_project_enabled", () => ({ success: [], failed: [] }));
  renderWithProviders(<ProjectsPage />);
  expect(
    await screen.findByRole("button", { name: "停用「Active」" }),
  ).toBeVisible();
  expect(screen.queryByRole("group", { name: "按 Agent 查看" })).toBeNull();
  expect(screen.getByText("已启用 1")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "启用「Draft」" }));
  await waitFor(() =>
    expect(
      calls.find((c) => c.command === "set_project_enabled")?.args,
    ).toEqual({ projectId: "draft", enabled: true }),
  );
});

it("整张项目卡片可点：点卡片进项目详情，原来的铅笔按钮已去掉", async () => {
  setupSkills();
  handlers.set("list_projects", () => [
    makeProject({ id: "p1", name: "webapp", skillIds: [], groupIds: [] }),
  ]);
  renderWithProviders(<ProjectsPage />);
  const transition = (el: HTMLElement) =>
    el.closest<HTMLElement>('[data-transition="detail"]');
  const card = await screen.findByRole("button", { name: "编辑 webapp" });
  // 刚进入页面：页面级过渡已经在淡入，列表不再叠一层（否则起点成了 0.4 × 0.4）
  expect(transition(card)).not.toHaveAttribute("data-appear");
  // 卡片本身就是入口（与 MCP 项目页、Hub 卡片一致）
  fireEvent.click(card);
  // 详情（含标题栏）在过渡容器里，并且这次挂载会播放线性淡入（见 tests/motion.test.ts）
  const back = await screen.findByRole("button", { name: "返回" });
  expect(transition(back)).toHaveAttribute("data-appear");
  expect(transition(screen.getByText("项目已有 skill"))).toBe(transition(back));
  // 返回列表同样淡入
  fireEvent.click(back);
  const again = await screen.findByRole("button", { name: "编辑 webapp" });
  expect(transition(again)).toHaveAttribute("data-appear");
});

const claudeRex = makeSkill({
  id: "rex-claude",
  name: "rex",
  displayName: "rex",
  description: "管理 Rex 会话",
  sourcePath: "/home/u/.claude/skills/rex",
  sourceIds: ["claude-code"],
});
const sharedRex = makeSkill({
  ...claudeRex,
  id: "rex-shared",
  sourcePath: "/home/u/.agents/skills/rex",
  root: "/home/u/.agents/skills",
  origin: { kind: "local" },
  sourceIds: ["agent"],
});

async function openSkillPicker(
  project = makeProject(),
  {
    groups = [],
    skills = [claudeRex, sharedRex],
    locals = [],
  }: {
    groups?: Group[];
    skills?: SkillView[];
    locals?: ProjectLocalSkill[];
  } = {},
) {
  handlers.set("list_project_skills", () => locals);
  handlers.set("list_agents", () => [claudeAgent]);
  handlers.set("scan_skills", () => skills);
  handlers.set("list_groups", () => groups);
  handlers.set("list_projects", () => [project]);
  handlers.set("save_project", () => ({
    ...emptyReport(),
    effect: "saved",
    enabled: false,
  }));
  renderWithProviders(<ProjectsPage />);
  fireEvent.click(
    await screen.findByRole("button", { name: `编辑 ${project.name}` }),
  );
  await waitFor(() => expect(screen.queryByText("扫描中…")).toBeNull());
}

const saveButton = () => screen.getByRole("button", { name: "保存" });
const savedArgs = () =>
  calls.find((call) => call.command === "save_project")?.args;

it.each([
  { label: "未绑定分组", groupIds: [], id: sharedRex.id },
  { label: "已绑定分组", groupIds: ["rex-group"], id: claudeRex.id },
])(
  "$label：同内容 Skill 只显示一行、保存一个来源 ID",
  async ({ groupIds, id }) => {
    await openSkillPicker(makeProject({ groupIds }), {
      groups: [
        makeGroup({
          id: "rex-group",
          name: "Rex 组",
          skillIds: [claudeRex.id],
        }),
      ],
    });
    await screen.findByRole("checkbox", { name: "Rex 组" });
    const rex = await screen.findByRole("checkbox", { name: "rex" });
    expect(rex).not.toBeChecked();
    expect(screen.getByRole("img", { name: "来源：Agent" })).toBeVisible();
    expect(
      screen.getByRole("img", { name: "来源：Claude Code" }),
    ).toBeVisible();

    fireEvent.click(rex);
    fireEvent.click(saveButton());
    await waitFor(() =>
      expect(savedArgs()).toMatchObject({
        members: { skillIds: [id], groupIds },
      }),
    );
  },
);

it("合并行保留原来勾选的非代表来源，取消后重新选中也不换源", async () => {
  await openSkillPicker(
    makeProject({ skillIds: [claudeRex.id], groupIds: ["g"] }),
    {
      skills: [claudeRex, sharedRex, makeSkill({ id: "alpha", name: "alpha" })],
      groups: [makeGroup({ id: "g", skillIds: [sharedRex.id] })],
    },
  );
  const rex = await screen.findByRole("checkbox", { name: "rex" });
  expect(rex).toBeChecked();
  const checklist = screen
    .getByRole("heading", { name: /单独绑定 skill/ })
    .closest("section")!;
  expect(within(checklist).getAllByRole("checkbox")[0]).toBe(rex); // 打开详情时已选的仍置顶
  expect(saveButton()).toBeDisabled();
  fireEvent.click(rex);
  expect(rex).not.toBeChecked();
  fireEvent.click(rex);
  expect(rex).toBeChecked();
  expect(saveButton()).toBeDisabled();

  fireEvent.click(screen.getByRole("checkbox", { name: "alpha" }));
  fireEvent.click(saveButton());
  await waitFor(() =>
    expect(savedArgs()).toMatchObject({
      members: { skillIds: [claudeRex.id, "alpha"] },
      expected: { skillIds: [claudeRex.id] },
    }),
  );
});

it("合并行可以取消多个已绑定来源，缺失来源仍单独显示并可取消", async () => {
  const skillIds = [sharedRex.id, "missing", claudeRex.id];
  await openSkillPicker(makeProject({ skillIds }));
  const rex = await screen.findByRole("checkbox", { name: "rex" });
  const missing = screen.getByRole("checkbox", { name: "已缺失：missing" });
  expect(rex).toBeChecked();
  expect(missing).toBeChecked();
  expect(
    screen.getByRole("heading", { name: "单独绑定 skill · 已选 2 个" }),
  ).toBeVisible();

  fireEvent.click(rex);
  expect(rex).not.toBeChecked();
  expect(missing).toBeChecked();
  fireEvent.click(missing);
  fireEvent.click(saveButton());
  await waitFor(() =>
    expect(savedArgs()).toMatchObject({
      members: { skillIds: [] },
      expected: { skillIds },
    }),
  );
});

const localEntry = (
  relative: string,
  over: Partial<ProjectLocalSkill> = {},
): ProjectLocalSkill => ({
  name: "rex",
  agentId: "agent",
  disabled: false,
  managed: false,
  collected: false,
  frontmatter: { malformed: false },
  path: `/work/webapp/${relative}/rex`,
  storagePath: `/work/webapp/${relative}/rex`,
  ...over,
});

it("项目优先复用验证过的收录原入口，即使分组引用另一来源", async () => {
  const original = localEntry(".agents/skills", {
    collected: true,
    sourceSkillId: claudeRex.id,
  });
  await openSkillPicker(makeProject({ groupIds: ["group"] }), {
    groups: [makeGroup({ id: "group", skillIds: [sharedRex.id] })],
    locals: [original],
  });
  const checkbox = await screen.findByRole("checkbox", { name: "rex" });
  await waitFor(() => expect(checkbox).toBeEnabled());
  expect(screen.getByText("项目原入口固定来源")).toBeVisible();
  fireEvent.click(checkbox);
  const source = screen.getByRole("combobox", { name: "选择 rex 的来源" });
  expect(source).toHaveValue(claudeRex.id);
  expect(
    within(source).getByRole("option", { name: sharedRex.sourcePath }),
  ).toBeDisabled();
  fireEvent.click(saveButton());
  await waitFor(() =>
    expect(savedArgs()).toMatchObject({
      members: { skillIds: [claudeRex.id] },
    }),
  );
});

it("只折叠同一部署的两个入口，手工 Skill 仍独立展示", async () => {
  const deployed = { managed: true, sourceSkillId: claudeRex.id };
  const shared = localEntry(".agents/skills", deployed);
  const compatibility = localEntry(".claude/skills", {
    ...deployed,
    agentId: "claude-code",
  });
  const original = localEntry(".codex/skills", {
    agentId: "codex",
    collected: true,
    sourceSkillId: claudeRex.id,
  });
  await openSkillPicker(makeProject(), {
    locals: [shared, compatibility, original],
  });
  const wrapper = (await screen.findByText("· 2 个部署入口")).closest(
    "details",
  )!;
  expect(wrapper).not.toHaveAttribute("open");
  expect(within(wrapper).getByText(shared.path)).toBeInTheDocument();
  expect(within(wrapper).getByText(compatibility.path)).toBeInTheDocument();
  expect(wrapper).not.toContainElement(screen.getByText(original.path));
});

it("项目同内容成员按一份计数，不误报部署待应用", async () => {
  handlers.set("scan_skills", () => [claudeRex, sharedRex]);
  handlers.set("list_groups", () => [
    makeGroup({ id: "g1", skillIds: [claudeRex.id] }),
    makeGroup({ id: "g2", skillIds: [sharedRex.id] }),
  ]);
  handlers.set("list_projects", () => [
    makeProject({
      groupIds: ["g1", "g2"],
      deployment: { skillIds: [claudeRex.id], stale: false },
    }),
  ]);
  renderWithProviders(<ProjectsPage />);
  expect(await screen.findByText("≈ 100 tokens")).toBeInTheDocument();
  expect(screen.queryByText("有待应用修改")).not.toBeInTheDocument();
});

it("同名但内容不同的 Skill 仍可单独选择", async () => {
  await openSkillPicker(makeProject(), {
    skills: [sharedRex, { ...claudeRex, contentHash: "different" }],
  });
  const rows = await screen.findAllByRole("checkbox", { name: "rex" });
  expect(rows).toHaveLength(2);
  fireEvent.click(rows[1]);
  expect(rows[0]).not.toBeChecked();
  expect(rows[1]).toBeChecked();
});

it("项目卡片按名字生成图标：不同项目首字不同，不再是统一的文件夹图标", async () => {
  setupSkills();
  handlers.set("list_projects", () => [
    makeProject({ id: "p1", name: "webapp", skillIds: [], groupIds: [] }),
    makeProject({ id: "p2", name: "open_mole", skillIds: [], groupIds: [] }),
  ]);
  renderWithProviders(<ProjectsPage />);
  await screen.findByText("webapp");
  expect(screen.getByText("W")).toBeInTheDocument();
  expect(screen.getByText("O")).toBeInTheDocument();
  expect(screen.getByText("W").parentElement?.className).toMatch(
    /bg-\S+ text-/,
  );
});
