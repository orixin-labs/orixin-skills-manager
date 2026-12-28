import { Check, CircleAlert, Link2, Unplug } from "lucide-react";
import { agentLinkState } from "../lib/labels";
import type { AgentLinkInfo, InventorySnapshot } from "../lib/types";
import { PageIntro, Panel, PanelHeading, StatusPill } from "./ui";

function itemsLabel(agent: AgentLinkInfo, snapshot: InventorySnapshot) {
  if (agent.itemCount !== null) return agent.itemCount;
  return agent.pointsToCanonical ? `${snapshot.counts.totalOnDisk} (via hub)` : "—";
}

export function AgentLinksPage({ snapshot }: { snapshot: InventorySnapshot }) {
  return (
    <div className="page-stack">
      <PageIntro
        title="Agent Links"
        description="A read-only check of common CLI skill folders and their relationship to the canonical hub."
        aside={<StatusPill tone="synced">{snapshot.counts.linkedAgentsCount} Synced</StatusPill>}
      />

      <Panel className="links-table-panel">
        <PanelHeading
          title="Skill directories"
          detail="Links are inspected without recursively traversing their targets."
        />
        <div className="links-table-wrap">
          <table className="links-table">
            <thead>
              <tr>
                <th scope="col">Agent</th>
                <th scope="col">Link type</th>
                <th scope="col">Resolved target</th>
                <th scope="col">Sync state</th>
                <th scope="col">Items</th>
              </tr>
            </thead>
            <tbody>
              {snapshot.linkedAgents.map((agent) => (
                <tr key={agent.agentName}>
                  <td>
                    <div className="agent-table-name">
                      <span className={`agent-table-icon ${agent.pointsToCanonical ? "is-linked" : ""}`}>
                        {agent.pointsToCanonical ? <Link2 size={15} /> : agent.exists ? <Unplug size={15} /> : <CircleAlert size={15} />}
                      </span>
                      <div>
                        <strong>{agent.agentName}</strong>
                        <code>{agent.path}</code>
                      </div>
                    </div>
                  </td>
                  <td><span className="link-type-label">{agent.linkType[0].toUpperCase()}{agent.linkType.slice(1)}</span></td>
                  <td>
                    {agent.targetPath ? (
                      <code className="target-path" title={agent.targetPath}>{agent.targetPath}</code>
                    ) : (
                      <span className="row-secondary">{agent.exists ? "—" : "Not present"}</span>
                    )}
                  </td>
                  <td>
                    <StatusPill tone={agentLinkState(agent).tone}>{agentLinkState(agent).label}</StatusPill>
                  </td>
                  <td className="items-cell tabular-nums">{itemsLabel(agent, snapshot)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Panel>

      <div className="link-info-grid">
        <Panel>
          <PanelHeading title="Canonical hub" detail="All sync checks compare against this directory." />
          <code className="canonical-path-block">{snapshot.canonicalSkillsDir}</code>
        </Panel>
        <Panel>
          <PanelHeading title="Last selected agents" detail="Saved in the CLI lockfile." />
          {snapshot.lastSelectedAgents.length ? (
            <div className="agent-chip-list">
              {snapshot.lastSelectedAgents.map((agent) => (
                <span className="agent-chip" key={agent}><Check size={13} />{agent}</span>
              ))}
            </div>
          ) : (
            <p className="muted-copy">No selected agents are recorded.</p>
          )}
        </Panel>
      </div>
    </div>
  );
}
