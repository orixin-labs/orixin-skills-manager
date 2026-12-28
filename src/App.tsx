import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { version as packageVersion } from "../package.json";
import markUrl from "./assets/orixin-labs-mark.png";
import { AboutPage } from "./components/AboutPage";
import { AddSkillModal, type AddSkillMode } from "./components/AddSkillModal";
import { AgentLinksPage } from "./components/AgentLinksPage";
import { OverviewPage } from "./components/OverviewPage";
import { Sidebar, type AppSection } from "./components/Sidebar";
import { SkillsPage } from "./components/SkillsPage";
import { SourcesPage } from "./components/SourcesPage";
import { Notice, StatusPill } from "./components/ui";
import { scanInventory, type InventoryResult } from "./lib/tauri";
import type { InventorySnapshot, SourceKind, StagePreview, StageSourceRequest } from "./lib/types";

const SECTION_TITLES: Record<AppSection, string> = {
  overview: "Overview",
  skills: "Skills",
  sources: "Sources",
  "agent-links": "Agent Links",
  about: "About",
};

interface ModalState {
  initialKind: SourceKind;
  initialPreview: StagePreview | null;
  mode: AddSkillMode;
  retryRequest: StageSourceRequest | null;
  existingCommits: string[];
}

function App() {
  const [active, setActive] = useState<AppSection>("overview");
  const [result, setResult] = useState<InventoryResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [addModal, setAddModal] = useState<ModalState | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    const nextResult = await scanInventory();
    setResult(nextResult);
    setLoading(false);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const snapshot: InventorySnapshot | null =
    result?.kind === "connected" ? result.snapshot : null;

  const openAddSkill = useCallback((kind: SourceKind = "git_repo") => {
    setAddModal({
      initialKind: kind,
      initialPreview: null,
      mode: "add",
      retryRequest: null,
      existingCommits: [],
    });
  }, []);

  const openUpdatePreview = useCallback(
    (
      preview: StagePreview,
      retryRequest: StageSourceRequest | null,
      existingCommits: string[],
    ) => {
      setAddModal({
        initialKind: preview.sourceKind,
        initialPreview: preview,
        mode: "update",
        retryRequest,
        existingCommits,
      });
    },
    [],
  );

  function renderSection() {
    if (active === "about") {
      return (
        <AboutPage
          snapshot={snapshot}
          version={packageVersion}
          markUrl={markUrl}
          onRestored={() => void refresh()}
        />
      );
    }
    if (!snapshot) {
      return (
        <div className="empty-workspace">
          <div className="empty-orbit"><span /></div>
          <h2>{loading ? "Reading local inventory" : "Inventory unavailable"}</h2>
          <p>
            {loading
              ? "Checking the canonical skills folder and CLI lockfile."
              : "The inventory view will appear when the native scanner is available."}
          </p>
        </div>
      );
    }
    switch (active) {
      case "overview":
        return (
          <OverviewPage
            snapshot={snapshot}
            onBrowseSkills={() => setActive("skills")}
            onBrowseLinks={() => setActive("agent-links")}
            onAddSkill={() => openAddSkill("git_repo")}
          />
        );
      case "skills":
        return (
          <SkillsPage
            skills={snapshot.skills}
            onAddSkill={() => openAddSkill("git_repo")}
            onOpenUpdatePreview={openUpdatePreview}
            onChanged={() => void refresh()}
          />
        );
      case "sources":
        return (
          <SourcesPage
            snapshot={snapshot}
            onAddSkill={openAddSkill}
            onOpenUpdatePreview={openUpdatePreview}
          />
        );
      case "agent-links":
        return <AgentLinksPage snapshot={snapshot} />;
    }
  }

  return (
    <div className="app-shell">
      <Sidebar
        active={active}
        canonicalPath={snapshot?.canonicalSkillsDir ?? null}
        onNavigate={setActive}
        markUrl={markUrl}
      />
      <div className="main-column">
        <header className="topbar">
          <div className="breadcrumb">
            <span>Workspace</span>
            <span className="breadcrumb-divider">/</span>
            <strong>{SECTION_TITLES[active]}</strong>
          </div>
          <div className="topbar-actions">
            <StatusPill tone={snapshot ? "good" : "neutral"}>
              <span className="status-live-dot" />
              {snapshot ? "Local scan" : "Offline"}
            </StatusPill>
            <button
              type="button"
              className="refresh-button"
              onClick={() => void refresh()}
              disabled={loading}
              aria-busy={loading}
            >
              <RefreshCw
                aria-hidden="true"
                size={15}
                className={loading ? "refresh-spinning" : ""}
              />
              <span>Refresh</span>
            </button>
          </div>
        </header>

        <main className="page-scroll">
          <div className="page-wrap">
            {result?.kind === "preview" && (
              <Notice kind="info" title="Native scan is unavailable">
                Open the desktop app with <code>npm run tauri dev</code> to read local skill data.
              </Notice>
            )}
            {result?.kind === "error" && (
              <Notice kind="error" title="Inventory scan failed">{result.message}</Notice>
            )}
            {snapshot?.lockfileError && (
              <Notice kind="info" title="Lockfile metadata unavailable">
                {snapshot.lockfileError}. The disk inventory is shown, but source counts may be incomplete.
              </Notice>
            )}
            {renderSection()}
          </div>
        </main>
        <footer className="app-footer">
          <span>Orixin Skills Manager <span className="footer-separator">/</span> v{packageVersion}</span>
          <span>Local data stays on this device</span>
        </footer>
      </div>

      {addModal && (
        <AddSkillModal
          initialKind={addModal.initialKind}
          initialPreview={addModal.initialPreview}
          mode={addModal.mode}
          retryRequest={addModal.retryRequest}
          existingCommits={addModal.existingCommits}
          onClose={() => setAddModal(null)}
          onInstalled={() => void refresh()}
        />
      )}
    </div>
  );
}

export default App;
