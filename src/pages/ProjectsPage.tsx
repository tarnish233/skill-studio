import { useEffect, useMemo, useState } from "react";
import { useTarget } from "@/components/targets/TargetProvider";
import { getTarget } from "@/lib/api/transport";
import { usePageReset } from "@/components/common/PageReset";
import { DetailConflictNotice } from "@/components/common/DetailConflictNotice";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  FolderOpen,
  PackagePlus,
  Play,
  RefreshCw,
  Square,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { ConfirmDialog } from "@/components/common/ConfirmDialog";
import {
  DetailTransition,
  useDetailAppear,
} from "@/components/common/DetailTransition";
import { ListItemRow, RowActions } from "@/components/common/ListItemRow";
import {
  NavigationGuard,
  useNavigationGuard,
  useUnsavedProject,
} from "@/components/common/NavigationGuard";
import { PageTools } from "@/components/common/PageTools";
import { SkillBackups } from "@/components/common/SkillBackups";
import { useSkillPreview } from "@/components/common/SkillPreview";
import { SourceMark } from "@/components/common/SourceMark";
import {
  SummaryBar,
  SummaryEnd,
  SummaryStat,
} from "@/components/common/SummaryBar";
import { GroupBoard } from "@/components/groups/GroupBoard";
import { GroupCard } from "@/components/groups/GroupCard";
import type { GroupCardState } from "@/components/groups/groupCardState";
import { untouchedSkillNote } from "@/components/groups/untouched";
import {
  useGroupReorder,
  useGroupRunner,
} from "@/components/groups/useGroupActions";
import { MemberChecklist } from "@/components/projects/MemberChecklist";
import {
  PROJECT_BOARD_LABELS,
  PROJECT_HELPER_UPDATE,
  PROJECT_REMOVAL,
} from "@/components/projects/projectLabels";
import { ProjectCreateDialog } from "@/components/projects/ProjectCreateDialog";
import { ProjectDetailHeader } from "@/components/projects/ProjectDetailHeader";
import { renderProjectSkillInventory } from "@/components/projects/ProjectSkillInventory";
import { SkillMemberChecklist } from "@/components/projects/SkillMemberChecklist";
import {
  useAgents,
  useInvalidateAfterWrite,
  useGroups,
  useProjects,
  useSettings,
  useSkills,
  useWriteProjectGitignore,
} from "@/hooks/useData";
import { projectsApi, systemApi } from "@/lib/api";
import {
  managementApi,
  MCP_STATUS_POLL_INTERVAL,
  MCP_STATUS_STALE_TIME,
} from "@/lib/api/mcpManagement";
import type { ProjectLocalSkill } from "@/lib/api/projects";
import { distinctSkillIds, skillCatalogIndex } from "@/lib/hubCatalog";
import { queryKeys } from "@/lib/queryKeys";
import {
  formatTokens,
  projectSkillIds,
  sumTokens,
  tokenIndex,
  tokenTitle,
} from "@/lib/tokens";
import type { LinkMode, LinkReport, ProjectBinding } from "@/types";

/** 启停后的提示：skill 要在 Agent 里重新加载或新开会话才生效 */
const RELOAD = "请在 Agent 中重新加载 skill 或新开会话";
const SHARED_LAYOUT =
  "写入 .agents/skills（共享）与 .claude/skills（Claude Code 兼容）";
const LINK_MODES: Record<LinkMode, string> = {
  copy: "复制",
  symlink: "软链",
  auto: "自动",
};
export function ProjectsPage() {
  return (
    <NavigationGuard>
      <ProjectsContent />
    </NavigationGuard>
  );
}

/** 项目一键启停同一组 Skill，不跟随全局分组的 Agent 策略。 */
function ProjectsContent() {
  const requestNavigation = useNavigationGuard();
  const projectsQuery = useProjects();
  const projects = useMemo(
    () => projectsQuery.data ?? [],
    [projectsQuery.data],
  );
  const { data: skills = [] } = useSkills();
  const { data: groups = [] } = useGroups();
  const { data: settings } = useSettings();
  const remoteTarget = useTarget().id !== "local";
  // 同一份项目列表也在 MCP 项目页：移除项目前两边都要停用
  const mcpStatus = useQuery({
    queryKey: queryKeys.mcpStatus,
    queryFn: managementApi.list,
    enabled: settings?.manageMcp ?? false,
    staleTime: MCP_STATUS_STALE_TIME,
    refetchInterval: MCP_STATUS_POLL_INTERVAL,
  });
  const client = useQueryClient();
  const [query, setQuery] = useState("");
  const [detail, setDetail] = useState<{
    id: string;
    opened: ProjectBinding;
  } | null>(null);
  usePageReset(() => setDetail(null));
  const appear = useDetailAppear();
  const [creating, setCreating] = useState(false);
  const [deleting, setDeleting] = useState<ProjectBinding | null>(null);
  const invalidateAfterWrite = useInvalidateAfterWrite();
  const { busy, run } = useGroupRunner(() =>
    Promise.all([
      invalidateAfterWrite(),
      client.invalidateQueries({ queryKey: queryKeys.mcpStatus }),
    ]),
  );
  const reorder = useGroupReorder<ProjectBinding[]>({
    queryKey: queryKeys.projects,
    reorder: (data, ids) =>
      ids.flatMap((id) => data.filter((p) => p.id === id)),
    save: projectsApi.reorder,
  });
  const tokens = useMemo(() => tokenIndex(skills), [skills]);
  const skillKeys = useMemo(() => skillCatalogIndex(skills), [skills]);
  const skillName = (id: string) => skills.find((s) => s.id === id)?.name;
  const deployed = (p: ProjectBinding) => !!p.deployment;
  const mcpActive = (p: ProjectBinding) =>
    Object.keys(mcpStatus.data?.projects?.[p.id]?.active ?? {}).length > 0;

  function cardState(p: ProjectBinding): ProjectCardState {
    const members = projectSkillIds(p, groups);
    const existing = members.filter((id) => skillName(id));
    const missing =
      existing.length < members.length ||
      p.groupIds.some((id) => !groups.some((g) => g.id === id));
    const active = deployed(p);
    const unsupported = remoteTarget && p.deployment === undefined;
    const deployment = p.deployment;
    const changed =
      !!deployment &&
      (deployment.stale ||
        deployment.skillIds.some((id) => !existing.includes(id)) ||
        distinctSkillIds(deployment.skillIds, skillKeys).length !==
          distinctSkillIds(existing, skillKeys).length);
    const badges: GroupCardState["badges"] = [];
    if (active) {
      badges.push(
        deployment?.issue
          ? { label: "需要检查", tone: "warning", title: deployment.issue }
          : { label: "使用中", tone: "success", title: "项目共享 Skill" },
      );
    }
    if (changed)
      badges.push({
        label: "有待应用修改",
        tone: "warning",
        title: "成员或 Hub 来源有变化，还没写入",
      });
    if (missing) badges.push({ label: "成员已缺失", tone: "warning" });
    return {
      used: active,
      highlighted: active,
      active,
      badges,
      unsupported,
      toggles: [],
      blocked: missing
        ? "成员已缺失，请先编辑项目"
        : members.length
          ? undefined
          : "项目还没有选择 skill",
      applyLabel: changed
        ? "应用修改"
        : deployment?.issue
          ? "重新应用"
          : undefined,
    };
  }
  // 成员和启停状态由后端在锁内读取，不依赖界面上的快照。
  const toggle = (p: ProjectBinding, on: boolean) =>
    void run(() => projectsApi.setEnabled(p.id, on).then(checked), {
      success: (result) =>
        `项目共享 Skill 已${result.enabled ? "启用" : "停用"}${result.effect === "deployed" ? `，${RELOAD}` : ""}`,
      notice: (report) => untouchedSkillNote(report.untouched),
    });
  const reapply = (p: ProjectBinding) =>
    void run(() => projectsApi.reapply(p.id).then(checked), {
      success: (result) =>
        result.effect === "deployed"
          ? `项目共享 Skill 已更新，${RELOAD}`
          : "项目尚未启用，没有写入 Skill",
      notice: (report) => untouchedSkillNote(report.untouched),
    });

  const tools = (
    <PageTools
      query={query}
      onQueryChange={(v) =>
        requestNavigation(() => {
          setQuery(v);
          setDetail(null);
        })
      }
      placeholder="搜索项目…"
      createLabel="添加项目"
      onCreate={() =>
        requestNavigation(() => {
          setDetail(null);
          setCreating(true);
        })
      }
    />
  );
  const dialogs = (
    <>
      <ProjectCreateDialog
        open={creating}
        onOpenChange={setCreating}
        description="选一个项目根目录，选择成员后统一启用，让在这个项目工作的 Agent 共享 Skill。"
      />
      <ConfirmDialog
        open={!!deleting}
        onOpenChange={(open) => !open && !busy && setDeleting(null)}
        title={`移除项目「${deleting?.name ?? ""}」`}
        confirmText="移除"
        pending={busy}
        description={
          <>
            只解除绑定，
            <span className="font-medium">
              已写进项目目录的 skill 文件不会被删除
            </span>
            —— 它们可能已经提交进 git 了。
          </>
        }
        onConfirm={() =>
          deleting &&
          void run(
            async () => {
              // 项目的 MCP 记录由后端一并清掉（service::projects::delete_project）
              await projectsApi.remove(deleting.id);
            },
            {
              success: "项目已移除（项目目录里的文件未变动）",
              onDone: () => setDeleting(null),
            },
          )
        }
      />
    </>
  );

  const liveActive = projects.find((p) => p.id === detail?.id);
  const active = liveActive ?? detail?.opened ?? null;
  if (active)
    return (
      <>
        {tools}
        <DetailTransition key={active.id} appear={appear}>
          <ProjectDetail
            project={active}
            missing={projectsQuery.isSuccess && !liveActive}
            state={cardState(active)}
            busy={busy}
            onToggle={(on) => toggle(active, on)}
            onReapply={() => reapply(active)}
            onBack={() => requestNavigation(() => setDetail(null))}
          />
        </DetailTransition>
        {dialogs}
      </>
    );

  const keyword = query.trim().toLowerCase();
  const visible = projects.filter((p) =>
    `${p.name} ${p.root}`.toLowerCase().includes(keyword),
  );
  const uncollected = projects.reduce(
    (sum, p) => sum + (p.uncollectedSkillCount ?? 0),
    0,
  );
  const enabledProjects = projects.filter(deployed).length;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {tools}
      <DetailTransition appear={appear}>
        <GroupBoard
          showTools={false}
          query={query}
          onQueryChange={setQuery}
          onCreate={() => setCreating(true)}
          loading={projectsQuery.isPending}
          error={projectsQuery.error}
          ids={projects.map((p) => p.id)}
          visible={visible.length}
          reorderDisabled={busy || reorder.isPending || !!keyword}
          onReorder={(ids) => reorder.mutate(ids)}
          noun="skill"
          hub="Skill Hub"
          labels={{
            ...PROJECT_BOARD_LABELS("skill"),
            emptyDescription:
              "绑定项目目录后，统一启用在这个项目里共享的 Skill。默认复制，便于随项目提交到 Git。",
          }}
          summary={
            <SummaryBar>
              <SummaryStat>项目 {projects.length}</SummaryStat>
              <SummaryEnd className="ml-auto">
                <SkillBackups scope="projects" />
                <SummaryStat
                  title={`未托管：各项目目录中未托管、未部署的 skill，共 ${uncollected} 个`}
                >
                  未托管 {uncollected}
                </SummaryStat>
                <SummaryStat
                  title={`已启用：有 Studio Skill 部署的项目，共 ${enabledProjects} 个`}
                >
                  已启用 {enabledProjects}
                </SummaryStat>
              </SummaryEnd>
            </SummaryBar>
          }
        >
          {visible.map((p) => {
            const members = distinctSkillIds(
              projectSkillIds(p, groups),
              skillKeys,
            );
            const rowTokens = sumTokens(tokens, members);
            const state = cardState(p);
            const locked = state.unsupported || state.used || mcpActive(p);
            return (
              <GroupCard
                key={p.id}
                id={p.id}
                name={p.name}
                noun="skill"
                memberCount={members.length}
                subtitle={
                  <p className="mt-1 truncate font-mono text-[11px] text-muted-foreground">
                    {p.root}
                  </p>
                }
                extraBadges={
                  <>
                    {rowTokens.total > 0 && (
                      <Badge
                        variant="outline"
                        title={tokenTitle(
                          rowTokens,
                          "项目成员（直接绑定 + 绑定分组，去重后）",
                        )}
                      >
                        ≈ {formatTokens(rowTokens.total)} tokens
                      </Badge>
                    )}
                    <Badge variant="outline" title="链接方式">
                      {LINK_MODES[p.linkMode]}
                    </Badge>
                    {!!p.uncollectedSkillCount && (
                      <Badge
                        variant="outline"
                        title={`未托管：项目目录里未托管、未部署的 skill，共 ${p.uncollectedSkillCount} 个`}
                      >
                        未托管 {p.uncollectedSkillCount}
                      </Badge>
                    )}
                  </>
                }
                actions={
                  <Button
                    variant="ghost"
                    size="icon"
                    title="打开项目目录"
                    aria-label={`打开 ${p.name} 目录`}
                    onClick={() => void systemApi.revealPath(p.root)}
                  >
                    <FolderOpen className="h-4 w-4" />
                  </Button>
                }
                removal={{
                  ...PROJECT_REMOVAL,
                  blocked: state.unsupported
                    ? PROJECT_HELPER_UPDATE
                    : state.used
                      ? "请先停用项目 Skill"
                      : "请先在 MCP 项目里停用所有 Agent",
                }}
                state={{ ...state, used: locked }}
                dragDisabled={busy || reorder.isPending || !!keyword}
                dragHint={keyword ? "清除搜索后拖动排序" : undefined}
                busy={busy}
                deleting={busy && deleting?.id === p.id}
                onOpen={() => setDetail({ id: p.id, opened: p })}
                onDelete={() => setDeleting(p)}
                controls={
                  <ProjectSharedControls
                    name={p.name}
                    state={state}
                    busy={busy}
                    onToggle={(on) => toggle(p, on)}
                    onReapply={() => reapply(p)}
                  />
                }
              />
            );
          })}
        </GroupBoard>
      </DetailTransition>
      {dialogs}
    </div>
  );
}

interface ProjectCardState extends GroupCardState {
  active: boolean;
  unsupported: boolean;
  applyLabel?: string;
}

function ProjectSharedControls({
  name,
  state,
  busy,
  onToggle,
  onReapply,
}: {
  name: string;
  state: ProjectCardState;
  busy: boolean;
  onToggle: (on: boolean) => void;
  onReapply: () => void;
}) {
  if (state.unsupported)
    return (
      <span className="text-xs text-muted-foreground">
        {PROJECT_HELPER_UPDATE}
      </span>
    );
  const label = state.active ? "停用" : "启用";
  return (
    <div className="flex shrink-0 items-center gap-2">
      {state.applyLabel && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy || !!state.blocked}
          aria-label={`${state.applyLabel}「${name}」`}
          title={state.blocked ?? SHARED_LAYOUT}
          onClick={onReapply}
        >
          <RefreshCw className="h-4 w-4" />
          {state.applyLabel}
        </Button>
      )}
      <Button
        size="sm"
        variant={state.active ? "outline" : "default"}
        disabled={busy || (!state.active && !!state.blocked)}
        aria-label={`${label}「${name}」`}
        title={
          state.active
            ? "只撤下 Studio 部署的项目 Skill"
            : (state.blocked ?? SHARED_LAYOUT)
        }
        onClick={() => onToggle(!state.active)}
      >
        {state.active ? (
          <Square className="h-4 w-4" />
        ) : (
          <Play className="h-4 w-4" />
        )}
        {label}
      </Button>
    </div>
  );
}

/** 写入报告里有失败的 skill 时当作失败：修改已保留，用户检查后重试 */
function checked<T extends LinkReport>(report: T): T {
  if (report.failed.length)
    throw new Error(
      `部分 skill 写入失败：${report.failed.map((f) => f.skillName).join("、")}`,
    );
  return report;
}

function ProjectDetail({
  project,
  state,
  busy,
  missing = false,
  onToggle,
  onReapply,
  onBack,
}: {
  project: ProjectBinding;
  state: ProjectCardState;
  busy: boolean;
  missing?: boolean;
  onToggle: (on: boolean) => void;
  onReapply: () => void;
  onBack: () => void;
}) {
  const refreshLocal = useInvalidateAfterWrite();
  const { previewSkill, previewDialog } = useSkillPreview();
  const [deletingLocal, setDeletingLocal] = useState<ProjectLocalSkill | null>(
    null,
  );
  const target = useTarget();
  const [collectingLocal, setCollectingLocal] = useState<{
    skill: ProjectLocalSkill;
    targetId: string;
    targetName: string;
  } | null>(null);
  const [collectError, setCollectError] = useState<string | null>(null);
  useEffect(() => {
    setCollectingLocal(null);
    setDeletingLocal(null);
    setCollectError(null);
  }, [target.id]);
  const localSkills = useQuery({
    queryKey: [...queryKeys.projects, project.id, "localSkills"],
    queryFn: () => projectsApi.localSkills(project.id),
  });
  const { data: agents = [] } = useAgents();
  const { data: skills = [] } = useSkills();
  const { data: groups = [] } = useGroups();
  const skillKeys = useMemo(() => skillCatalogIndex(skills), [skills]);
  const gitignore = useWriteProjectGitignore();
  const [pending, setPending] = useState<string | null>(null);
  const [writing, setWriting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const remote = useMemo(
    () => ({
      skillIds: project.skillIds,
      groupIds: project.groupIds,
      linkMode: project.linkMode,
    }),
    [project.skillIds, project.groupIds, project.linkMode],
  );
  const [value, setValue] = useState(remote);
  const [saved, setSaved] = useState(remote);
  // 打开详情时已选的排在最前，勾选过程中不跳动
  const [pinned] = useState(remote);
  const fingerprint = (v: typeof value) =>
    JSON.stringify({
      ...v,
      skillIds: [...v.skillIds].sort(),
      groupIds: [...v.groupIds].sort(),
    });
  const dirty = fingerprint(value) !== fingerprint(saved);
  const locked = writing || busy || !!pending || missing || state.unsupported;
  useUnsavedProject(dirty, writing || busy || !!pending);
  const agentName = (id: string) =>
    agents.find((a) => a.id === id)?.displayName ?? id;

  /** 项目里已有 skill 的就地操作：同一时间只做一件 */
  async function local(
    key: string,
    action: () => Promise<unknown>,
    done?: string,
  ) {
    setPending(key);
    try {
      await action();
      await refreshLocal();
      if (done) toast.success(done);
    } catch (e) {
      toast.error(String(e));
    } finally {
      setPending(null);
    }
  }
  const toggleGroup = (id: string) =>
    setValue((prev) => ({
      ...prev,
      groupIds: prev.groupIds.includes(id)
        ? prev.groupIds.filter((x) => x !== id)
        : [...prev.groupIds, id],
    }));

  const collectedOrigins = (localSkills.data ?? []).flatMap((skill) =>
    !skill.managed && !skill.disabled && skill.sourceSkillId
      ? [skill.sourceSkillId]
      : [],
  );
  async function save() {
    setWriting(true);
    setError(null);
    try {
      const report = checked(await projectsApi.save(project.id, value, saved));
      setSaved(value);
      await refreshLocal();
      const done =
        report.effect === "deployed"
          ? `已保存项目共享 Skill，${RELOAD}`
          : "已保存，可启用项目共享 Skill";
      const note = untouchedSkillNote(report.untouched);
      if (note) toast.warning(`${done}。${note}。`, { duration: 8000 });
      else toast.success(done);
    } catch (e) {
      setError(String(e));
    } finally {
      setWriting(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ProjectDetailHeader
        name={project.name}
        root={project.root}
        onBack={onBack}
        agents={
          <ProjectSharedControls
            name={project.name}
            state={state}
            busy={locked || dirty}
            onToggle={onToggle}
            onReapply={onReapply}
          />
        }
        actions={
          <Button
            variant="outline"
            size="sm"
            disabled={locked}
            onClick={() => gitignore.mutate(project.id)}
          >
            写入 .gitignore
          </Button>
        }
        save={{
          onClick: () => void save(),
          pending: writing,
          disabled: locked || !dirty,
          title: state.active
            ? "保存并写入项目共享目录"
            : "只保存成员，不写入项目",
        }}
      />
      <DetailConflictNotice missing={missing} />
      {error && (
        <p role="alert" className="text-sm text-destructive">
          写入失败，修改已保留：{error}
        </p>
      )}
      {/* Leave room for focus rings inside the scroll viewport without shifting the fields. */}
      <div className="-mx-1 min-h-0 flex-1 space-y-6 overflow-y-auto px-1 pb-6 pt-1">
        <section className="space-y-2">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold">项目已有 skill</h3>
            <SkillBackups scope={`project:${project.id}`} />
          </div>
          <p className="text-xs text-muted-foreground">
            {SHARED_LAYOUT}。统一启停只影响下方选择的成员，不动项目手工 Skill。
            收录原件仍会迁入 Hub，并保留原入口的软链接。
          </p>
          {localSkills.isPending && (
            <p className="text-sm text-muted-foreground">扫描中…</p>
          )}
          {localSkills.isError && (
            <p role="alert" className="text-sm text-destructive">
              扫描失败：{String(localSkills.error)}
            </p>
          )}
          {localSkills.data?.length === 0 && (
            <p className="text-sm text-muted-foreground">
              项目目录中暂无 skill
            </p>
          )}
          {renderProjectSkillInventory(localSkills.data, (skill) => (
            <ListItemRow
              key={skill.path}
              onPreview={() =>
                previewSkill(skill.name, skill.storagePath ?? skill.path)
              }
              previewLabel={`预览 ${skill.name}`}
              card
              className={
                !skill.disabled &&
                skill.frontmatter &&
                !skill.frontmatter.malformed
                  ? "border-emerald-500/40 bg-card bg-gradient-to-r from-emerald-500/10 to-transparent shadow-sm shadow-emerald-500/5 hover:border-emerald-500/60 hover:bg-card dark:from-emerald-500/15"
                  : undefined
              }
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <p className="truncate text-sm font-medium">{skill.name}</p>
                  <SourceMark
                    id={skill.agentId}
                    label={
                      skill.agentId === "agent"
                        ? "项目共享"
                        : agentName(skill.agentId)
                    }
                  />
                  {skill.tokens && (
                    <Badge
                      variant="outline"
                      className="shrink-0"
                      title={`${tokenTitle(
                        {
                          ...skill.tokens,
                          total: skill.tokens.skillMd + skill.tokens.extras,
                        },
                        skill.name,
                      )} 整个目录文本合计 ≈ ${formatTokens(skill.tokens.skillMd + skill.tokens.extras)} tokens。`}
                    >
                      ≈ {formatTokens(skill.tokens.skillMd)} tokens
                    </Badge>
                  )}
                  {skill.disabled && <Badge variant="outline">已停用</Badge>}
                  {skill.collected && <Badge variant="outline">已托管</Badge>}
                  {skill.managed && <Badge variant="outline">已部署</Badge>}
                </div>
                {skill.frontmatter?.description && (
                  <p className="truncate text-xs text-muted-foreground">
                    {skill.frontmatter.description}
                  </p>
                )}
                <p
                  className="truncate font-mono text-[11px] text-muted-foreground"
                  title={skill.path}
                >
                  {skill.path}
                </p>
                {!skill.frontmatter && (
                  <p className="text-xs text-destructive">
                    链接目标不可用或缺少 SKILL.md
                  </p>
                )}
                {skill.frontmatter?.malformed && (
                  <p className="text-xs text-destructive">
                    {skill.frontmatter.error ?? "SKILL.md 格式无效"}
                  </p>
                )}
              </div>
              <RowActions busy={pending === skill.path}>
                <Button
                  variant="ghost"
                  size="icon"
                  title="打开目录"
                  aria-label={`打开 ${skill.name} 目录`}
                  onClick={() =>
                    void systemApi
                      .revealPath(skill.storagePath ?? skill.path)
                      .catch((e) => toast.error(String(e)))
                  }
                >
                  <FolderOpen className="h-4 w-4" />
                </Button>
                {!skill.managed && (
                  <>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={locked}
                      onClick={() =>
                        void local(skill.path, () =>
                          projectsApi.setLocalEnabled(
                            project.id,
                            skill.path,
                            !!skill.disabled,
                          ),
                        )
                      }
                    >
                      {skill.disabled ? (
                        <Play className="h-4 w-4" />
                      ) : (
                        <Square className="h-4 w-4" />
                      )}
                      {skill.disabled ? "启用" : "停用"}
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      title={
                        skill.collected
                          ? "已托管到 Hub"
                          : skill.disabled
                            ? "先恢复原入口再迁移收录"
                            : dirty
                              ? "先保存项目成员再迁移"
                              : "迁移收录到 Hub（原位置仅留软链接）"
                      }
                      aria-label={`托管 ${skill.name} 到 Hub`}
                      disabled={
                        skill.collected ||
                        skill.disabled ||
                        dirty ||
                        !skill.frontmatter ||
                        skill.frontmatter.malformed ||
                        locked
                      }
                      onClick={() => {
                        setCollectError(null);
                        setCollectingLocal({
                          skill,
                          targetId: target.id,
                          targetName: target.name,
                        });
                      }}
                    >
                      <PackagePlus className="h-4 w-4" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      title="删除项目 skill"
                      aria-label={`删除 ${skill.name}`}
                      className="hover:text-destructive"
                      disabled={locked}
                      onClick={() => setDeletingLocal(skill)}
                    >
                      <Trash2 className="h-4 w-4" />
                    </Button>
                  </>
                )}
              </RowActions>
            </ListItemRow>
          ))}
        </section>

        <section className="space-y-2">
          <h3 className="text-sm font-semibold">链接方式</h3>
          <div className="flex items-center gap-3">
            <Select
              value={value.linkMode}
              disabled={locked}
              onValueChange={(v) =>
                setValue((prev) => ({ ...prev, linkMode: v as LinkMode }))
              }
            >
              <SelectTrigger className="w-48" aria-label="链接方式">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="copy">复制（推荐）</SelectItem>
                <SelectItem value="symlink">符号链接</SelectItem>
                <SelectItem value="auto">自动</SelectItem>
              </SelectContent>
            </Select>
            <p className="text-xs leading-relaxed text-muted-foreground">
              项目 skill 通常要进 git 给团队共享。软链进 git 只是一个指向本机
              绝对路径的文本文件，别人拉下来就是断链，所以默认用复制。
            </p>
          </div>
        </section>

        {groups.length > 0 && (
          <MemberChecklist
            title="绑定分组"
            items={groups.map((g) => {
              const members = distinctSkillIds(g.skillIds, skillKeys);
              return {
                id: g.id,
                name: g.name,
                detail:
                  members
                    .map(
                      (id) =>
                        skills.find((s) => s.id === id)?.name ??
                        `已缺失：${id}`,
                    )
                    .join(" · ") || "尚未选择 skill",
                badge: `${members.length} 个`,
              };
            })}
            selected={value.groupIds}
            pinned={pinned.groupIds}
            onToggle={toggleGroup}
            disabled={locked}
            emptyText="还没有分组"
          />
        )}

        <SkillMemberChecklist
          project
          skills={skills}
          agents={agents}
          scanningOrigins={localSkills.isPending}
          originalSources={collectedOrigins}
          preferred={projectSkillIds(
            { skillIds: [], groupIds: value.groupIds },
            groups,
          )}
          selection={{
            selected: value.skillIds,
            pinned: pinned.skillIds,
            saved: saved.skillIds,
            disabled: locked,
            update: (change) =>
              setValue((prev) => ({
                ...prev,
                skillIds: change(prev.skillIds),
              })),
          }}
        />
      </div>
      {previewDialog}
      <ConfirmDialog
        open={collectingLocal !== null}
        onOpenChange={(open) => {
          if (!open && !pending) {
            setCollectingLocal(null);
            setCollectError(null);
          }
        }}
        title={`迁移收录 ${collectingLocal?.skill.name ?? "skill"}？`}
        variant="info"
        confirmText="迁移到 Hub"
        pending={!!pending}
        description={
          <>
            将原件迁入 {collectingLocal?.targetName} 的
            Hub，保存完整备份，项目原位置仅留软链接。
            无法创建软链接时回滚，不复制；不会额外启用或部署 Agent。
            <span className="mt-2 block break-all font-mono text-xs">
              {collectingLocal?.skill.path}
            </span>
            {collectError && (
              <span role="alert" className="mt-2 block text-destructive">
                {collectError}
              </span>
            )}
          </>
        }
        onConfirm={() => {
          const selected = collectingLocal;
          if (!selected) return;
          if (getTarget().id !== selected.targetId) {
            setCollectError("管理目标已切换，请重新选择来源");
            return;
          }
          void local(selected.skill.path, async () => {
            try {
              const result = await projectsApi.collectLocal(
                project.id,
                selected.skill.path,
              );
              setCollectingLocal(null);
              toast.success(
                `已在 ${selected.targetName} 迁移收录到 Hub：${result.sourcePath}；原位置仅保留软链接`,
              );
            } catch (error) {
              setCollectError(String(error));
              throw error;
            }
          });
        }}
      />
      <ConfirmDialog
        open={!!deletingLocal}
        onOpenChange={(open) => {
          if (!open && !pending) setDeletingLocal(null);
        }}
        title={`删除 ${deletingLocal?.name ?? "skill"}？`}
        description={
          <>
            从项目移除此
            skill，非软链接文件保留备份。软链接只移除链接，不保留备份；Hub
            真身不受影响。
            <span className="block break-all pt-2 font-mono text-xs">
              {deletingLocal?.path}
            </span>
          </>
        }
        confirmText="删除"
        pending={!!pending}
        onConfirm={() =>
          deletingLocal &&
          void local(
            deletingLocal.path,
            async () => {
              await projectsApi.deleteLocalSkill(
                project.id,
                deletingLocal.path,
              );
              setDeletingLocal(null);
            },
            "已删除；非软链接文件可从已备份列表恢复",
          )
        }
      />
    </div>
  );
}
