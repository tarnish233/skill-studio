import type { ReactNode } from "react";
import type { ProjectLocalSkill } from "@/lib/api/projects";

/** Group only Studio's own deployment entries; originals always remain independently actionable. */
export function renderProjectSkillInventory(
  skills: ProjectLocalSkill[] | undefined,
  renderEntry: (skill: ProjectLocalSkill) => ReactNode,
) {
  if (!skills) return null;
  const deployed = new Map<string, ProjectLocalSkill[]>();
  for (const skill of skills) {
    if (!skill.managed || !skill.sourceSkillId) continue;
    const group = deployed.get(skill.sourceSkillId);
    if (group) group.push(skill);
    else deployed.set(skill.sourceSkillId, [skill]);
  }
  return skills.map((skill) => {
    const group =
      skill.managed && skill.sourceSkillId
        ? deployed.get(skill.sourceSkillId)
        : undefined;
    if (!group || group.length < 2) return renderEntry(skill);
    if (group[0] !== skill) return null;
    return (
      <details
        key={skill.sourceSkillId}
        className="rounded-xl border border-border-default bg-card"
      >
        <summary className="cursor-pointer px-5 py-4 text-sm">
          <span className="font-medium">{skill.name}</span>{" "}
          <span className="text-muted-foreground">
            · {group.length} 个部署入口
          </span>
        </summary>
        <div className="space-y-2 px-3 pb-3">{group.map(renderEntry)}</div>
      </details>
    );
  });
}
