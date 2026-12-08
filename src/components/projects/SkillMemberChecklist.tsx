import { useMemo } from "react";
import { SOURCE_LABELS, SourceMark } from "@/components/common/SourceMark";
import { Badge } from "@/components/ui/badge";
import {
  hubCatalog,
  hubSourceIds,
  skillCatalogIndex,
  skillSourceKey,
} from "@/lib/hubCatalog";
import type { AgentInfo, SkillView } from "@/types";
import { MemberChecklist, type MemberSelection } from "./MemberChecklist";

/** Shares the Hub's display identity while keeping the actual source IDs in the draft. */
export function SkillMemberChecklist({
  skills,
  agents,
  selection: { selected, pinned, saved, disabled, update },
  preferred = [],
  originalSources = [],
  scanningOrigins = false,
  project = false,
}: {
  skills: SkillView[];
  agents: AgentInfo[];
  selection: MemberSelection;
  /** Existing group references for newly selected skills. */
  preferred?: string[];
  /** Verified original backlinks that the project must keep in place. */
  originalSources?: string[];
  /** A new multi-source choice waits until the project's original entries are known. */
  scanningOrigins?: boolean;
  project?: boolean;
}) {
  const { cards, byId, byKey, duplicateNames } = useMemo(() => {
    const cards = hubCatalog(skills);
    const seenNames = new Set<string>();
    const duplicateNames = new Set<string>();
    for (const { skill } of cards) {
      if (seenNames.has(skill.name)) duplicateNames.add(skill.name);
      seenNames.add(skill.name);
    }
    return {
      cards,
      byId: skillCatalogIndex(skills),
      byKey: new Map(cards.map((card) => [card.key, card])),
      duplicateNames,
    };
  }, [skills]);
  const keyFor = (id: string) => byId.get(id) ?? skillSourceKey(id);
  const rowKeys = (ids: string[]) => [...new Set(ids.map(keyFor))];
  const selectedIds = new Set(selected);
  const without = (ids: string[], key: string) =>
    ids.filter((id) => keyFor(id) !== key);
  const label = (id: string) =>
    SOURCE_LABELS[id] ??
    agents.find((agent) => agent.id === id)?.displayName ??
    id;

  function toggle(key: string) {
    update((previous) => {
      const remaining = without(previous, key);
      if (remaining.length !== previous.length) return remaining;
      const card = byKey.get(key);
      if (!card) return previous;
      const source = [...originalSources, ...saved, ...preferred].find(
        (id) => byId.get(id) === key,
      );
      return [...previous, source ?? card.skill.id];
    });
  }

  return (
    <MemberChecklist
      title={project ? "单独绑定 skill" : "选择 skill"}
      items={[
        ...cards.map((card) => {
          const { key, skill, sources } = card;
          const chosen = sources.filter((source) => selectedIds.has(source.id));
          const current = chosen.length === 1 ? chosen[0] : undefined;
          const original = sources.find((source) =>
            originalSources.includes(source.id),
          );
          const variants = skill.installation?.variants;
          return {
            id: key,
            name: skill.name,
            detail: skill.description ?? undefined,
            title: sources.map((source) => source.sourcePath).join("\n"),
            marks: (
              <>
                {hubSourceIds(card).map((id) => (
                  <SourceMark key={id} id={id} label={label(id)} />
                ))}
                {duplicateNames.has(skill.name) && (
                  <Badge variant="warning">同名 · 不同来源组</Badge>
                )}
                {chosen.length > 1 && (
                  <Badge variant="warning">已绑定 {chosen.length} 个来源</Badge>
                )}
                {original && sources.length > 1 && (
                  <Badge
                    variant="outline"
                    title={`部署必须复用项目原入口：${original.sourcePath}`}
                  >
                    项目原入口固定来源
                  </Badge>
                )}
              </>
            ),
            disabledReason:
              scanningOrigins && chosen.length === 0 && sources.length > 1
                ? "正在确认项目原入口…"
                : project &&
                    variants?.length &&
                    !variants.some((v) => v.key === "generic")
                  ? "没有可用于项目共享的通用版"
                  : undefined,
            action:
              chosen.length > 0 && sources.length > 1 ? (
                <select
                  aria-label={`选择 ${skill.name} 的来源`}
                  className="max-w-40 truncate rounded-md border border-input bg-background px-2 py-1 text-xs"
                  title={current?.sourcePath}
                  value={current?.id ?? ""}
                  disabled={disabled || scanningOrigins}
                  onChange={(e) => {
                    const id = e.currentTarget.value;
                    update((previous) => [...without(previous, key), id]);
                  }}
                >
                  {chosen.length > 1 && (
                    <option value="" disabled>
                      选择保留的来源
                    </option>
                  )}
                  {sources.map((source) => (
                    <option
                      value={source.id}
                      key={source.id}
                      disabled={!!original && source.id !== original.id}
                    >
                      {source.sourcePath}
                    </option>
                  ))}
                </select>
              ) : undefined,
          };
        }),
        ...selected
          .filter((id) => !byId.has(id))
          .map((id) => ({
            id: keyFor(id),
            name: `已缺失：${id}`,
            disabledReason: "已不在 Skill Hub 里，取消勾选即可移除",
          })),
      ]}
      selected={rowKeys(selected)}
      pinned={rowKeys(pinned)}
      onToggle={toggle}
      disabled={disabled}
      searchPlaceholder={project ? "搜索 skill…" : "搜索 Skill Hub…"}
      searchLabel={project ? undefined : "搜索 Hub skill"}
      emptyText="Skill Hub 暂无 skill，请先安装或导入。"
    />
  );
}
