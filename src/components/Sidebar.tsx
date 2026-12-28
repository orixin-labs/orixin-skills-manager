import { Activity, BookOpen, Boxes, Info, Network } from "lucide-react";

export type AppSection = "overview" | "skills" | "sources" | "agent-links" | "about";

const NAV_ITEMS: { id: AppSection; label: string; Icon: typeof Activity }[] = [
  { id: "overview", label: "Overview", Icon: Activity },
  { id: "skills", label: "Skills", Icon: Boxes },
  { id: "sources", label: "Sources", Icon: BookOpen },
  { id: "agent-links", label: "Agent Links", Icon: Network },
  { id: "about", label: "About", Icon: Info },
];

interface SidebarProps {
  active: AppSection;
  canonicalPath: string | null;
  onNavigate: (section: AppSection) => void;
  markUrl: string;
}

export function Sidebar({ active, canonicalPath, onNavigate, markUrl }: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand-lockup">
        <img className="brand-mark" src={markUrl} alt="" />
        <div className="brand-copy">
          <strong>Orixin Skills</strong>
          <span>Manager</span>
          <small>ORIXIN LABS</small>
        </div>
      </div>

      <nav className="primary-nav" aria-label="Main navigation">
        {NAV_ITEMS.map(({ id, label, Icon }) => (
          <button
            type="button"
            key={id}
            className={`nav-item ${active === id ? "is-active" : ""}`}
            aria-current={active === id ? "page" : undefined}
            onClick={() => onNavigate(id)}
          >
            <Icon aria-hidden="true" size={17} strokeWidth={1.8} />
            <span>{label}</span>
          </button>
        ))}
      </nav>

      <div className="sidebar-bottom">
        <div className="canonical-mini">
          <div className="mini-label">
            <span className="signal-dot" />
            Canonical directory
          </div>
          <code title={canonicalPath ?? "Waiting for inventory scan"}>
            {canonicalPath ?? "~/.agents/skills"}
          </code>
        </div>
        <div className="mode-badge">
          <span className="mode-pip" />
          Local workspace
        </div>
      </div>
    </aside>
  );
}
