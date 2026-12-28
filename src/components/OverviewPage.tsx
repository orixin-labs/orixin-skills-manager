import { ArrowUpRight, Boxes, CircleAlert, Link2, PackageOpen, Plus, ShieldCheck } from "lucide-react";
import { agentLinkState } from "../lib/labels";
import type { InventorySnapshot, SkillSource } from "../lib/types";
import { MetricCard, Panel, PanelHeading, StatusPill } from "./ui";

const SOURCE_TONES = ["cyan", "purple", "mist", "amber", "teal", "blue"] as const;

function sourceShare(source: SkillSource, snapshot: InventorySnapshot) {
  const total = snapshot.sources.reduce((count, item) => count + item.skillCount, 0);
  return total === 0 ? 0 : Math.round((source.skillCount / total) * 100);
}

export function OverviewPage({
  snapshot,
  onBrowseSkills,
  onBrowseLinks,
  onAddSkill,
}: {
  snapshot: InventorySnapshot;
  onBrowseSkills: () => void;
  onBrowseLinks: () => void;
  onAddSkill: () => void;
}) {
  const { counts } = snapshot;
  const topSources = [...snapshot.sources]
    .sort((left, right) => right.skillCount - left.skillCount)
    .slice(0, 5);
  const brokenTotal = counts.missingSkillMd + counts.lockfileOrphans;

  return (
    <div className="page-stack">
      <div className="metric-grid">
        <MetricCard label="Installed on disk" value={counts.totalOnDisk} detail="Skill directories" />
        <MetricCard
          label="Tracked in lockfile"
          value={counts.trackedInLockfile}
          detail="Matched to CLI metadata"
          tone="cyan"
        />
        <MetricCard
          label="Local / untracked"
          value={counts.untrackedLocal}
          detail="Not present in the lockfile"
          tone="purple"
        />
        <MetricCard label="System" value={counts.systemCount} detail="Dot-prefixed directories" />
        <MetricCard
          label="Broken / orphans"
          value={brokenTotal}
          detail={`${counts.missingSkillMd} missing · ${counts.lockfileOrphans} orphans`}
          tone="coral"
        />
        <MetricCard label="Sources" value={counts.sourceCount} detail="Derived from lockfile entries" tone="amber" />
      </div>

      <div className="overview-grid">
        <Panel className="agent-health-panel">
          <PanelHeading
            title="Agent link health"
            detail="Common skill directories compared with the canonical folder."
            aside={
              <button type="button" className="text-action" onClick={onBrowseLinks}>
                View links <ArrowUpRight aria-hidden="true" size={14} />
              </button>
            }
          />
          <div className="agent-health-list">
            {snapshot.linkedAgents.map((agent) => {
              const synced = agent.pointsToCanonical;
              const state = agentLinkState(agent);
              return (
                <div className="agent-health-row" key={agent.agentName}>
                  <span className={`health-symbol ${synced ? "healthy" : ""}`}>
                    {synced ? <Link2 size={15} /> : agent.exists ? <Boxes size={15} /> : <CircleAlert size={15} />}
                  </span>
                  <span className="agent-name">{agent.agentName}</span>
                  <code>{agent.path.split(/[\\/]/).slice(-2).join("\\")}</code>
                  <StatusPill tone={state.tone}>{state.label}</StatusPill>
                </div>
              );
            })}
          </div>
          <div className="panel-footnote">
            <span className="signal-dot" />
            Expected hub: <code>{snapshot.canonicalSkillsDir}</code>
          </div>
        </Panel>

        <Panel className="source-breakdown">
          <PanelHeading title="Top sources" detail="Share of skills tracked in the lockfile." />
          {topSources.length ? (
            <div className="source-bars">
              {topSources.map((source, index) => {
                const tone = SOURCE_TONES[index % SOURCE_TONES.length];
                return (
                  <div className="source-bar-row" key={source.id}>
                    <div className="source-bar-label">
                      <span className={`source-swatch swatch-${tone}`} />
                      <span title={source.displayName}>{source.displayName}</span>
                      <strong className="tabular-nums">{source.skillCount}</strong>
                    </div>
                    <div className="source-track">
                      <span
                        className={`source-fill fill-${tone}`}
                        style={{ width: `${sourceShare(source, snapshot)}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="empty-inline">
              <PackageOpen aria-hidden="true" size={20} />
              <span>No source entries are recorded yet.</span>
            </div>
          )}
          <button type="button" className="text-action sources-action" onClick={onBrowseSkills}>
            Browse inventory <ArrowUpRight aria-hidden="true" size={14} />
          </button>
        </Panel>
      </div>

      <div className="inventory-banner">
        <div className="banner-icon"><ShieldCheck aria-hidden="true" size={18} /></div>
        <div>
          <strong>Backup-protected workspace</strong>
          <p>Every install, update, registration, and uninstall backs up your lockfile and skill folders before writing.</p>
        </div>
        <button type="button" className="primary-button compact" onClick={onAddSkill}>
          <Plus aria-hidden="true" size={15} />
          <span>Add Skill</span>
        </button>
      </div>
    </div>
  );
}
