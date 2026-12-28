import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Cpu, FolderGit2, FolderOpen, FolderSync, PanelBottom, Power, RefreshCw } from "lucide-react";
import { version as packageVersion } from "../package.json";
import { EnvironmentCard, MonoBadge, PresenceBadge } from "./components/EnvironmentCard";
import { IpcStatusCard } from "./components/IpcStatusCard";
import { getEnvironmentStatus, type EnvironmentResult, type EnvironmentStatus } from "./lib/tauri";

const MILESTONES = [
  { icon: PanelBottom, label: "System Tray" },
  { icon: Power, label: "Non-Admin Autostart" },
  { icon: FolderSync, label: "Atomic Skill Sync" },
];

function App() {
  const [result, setResult] = useState<EnvironmentResult | null>(null);
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    setLoading(true);
    setResult(await getEnvironmentStatus());
    setLoading(false);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const status = result?.kind === "connected" ? result.status : null;

  function detail(render: (status: EnvironmentStatus) => ReactNode) {
    if (status) {
      return render(status);
    }
    if (!result) {
      return (
        <>
          <span className="sr-only">Loading</span>
          <span className="h-5 w-3/4 animate-pulse rounded-md bg-slate-100 motion-reduce:animate-none" />
          <span className="h-5 w-1/2 animate-pulse rounded-md bg-slate-100 motion-reduce:animate-none" />
        </>
      );
    }
    return (
      <p className="text-slate-500">
        {result.kind === "preview" ? "Not available in browser preview." : "Could not be read."}
      </p>
    );
  }

  return (
    <div className="flex min-h-screen flex-col">
      <header className="border-b border-slate-200 bg-white">
        <div className="mx-auto flex max-w-5xl items-center justify-between gap-4 px-6 py-4">
          <div className="flex items-center gap-3">
            <h1 className="text-xl font-semibold tracking-tight">Orixin Skills Manager</h1>
            <MonoBadge>v{status?.app_version ?? packageVersion}</MonoBadge>
          </div>
          <button
            type="button"
            onClick={() => void refresh()}
            disabled={loading}
            className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm font-medium text-slate-700 shadow-xs hover:bg-slate-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-slate-900 disabled:cursor-default disabled:opacity-60"
          >
            <RefreshCw
              aria-hidden="true"
              className={`size-4 ${loading ? "animate-spin motion-reduce:animate-none" : ""}`}
            />
            Refresh
          </button>
        </div>
      </header>

      <main className="mx-auto flex w-full max-w-5xl flex-1 flex-col gap-4 px-6 py-6">
        <IpcStatusCard result={result} />

        <div className="grid gap-4 md:grid-cols-3">
          <EnvironmentCard icon={Cpu} title="OS & Architecture">
            {detail(({ os, arch }) => (
              <div className="flex flex-wrap gap-2">
                <MonoBadge>{os}</MonoBadge>
                <MonoBadge>{arch}</MonoBadge>
              </div>
            ))}
          </EnvironmentCard>

          <EnvironmentCard icon={FolderOpen} title="Global Skills Directory">
            <MonoBadge>~/.agents/skills</MonoBadge>
            {detail(({ agents_skills_path, agents_skills_exists }) => (
              <>
                <PresenceBadge found={agents_skills_exists} />
                {agents_skills_path ? (
                  <MonoBadge>{agents_skills_path}</MonoBadge>
                ) : (
                  <p>The home directory could not be determined.</p>
                )}
              </>
            ))}
          </EnvironmentCard>

          <EnvironmentCard icon={FolderGit2} title="Local OrixinSkills Repo">
            {detail(({ sibling_repo_path, sibling_repo_exists }) => (
              <>
                <PresenceBadge found={sibling_repo_exists} />
                {sibling_repo_path ? (
                  <MonoBadge>{sibling_repo_path}</MonoBadge>
                ) : (
                  <p>No OrixinSkills folder near the app or working directory.</p>
                )}
              </>
            ))}
          </EnvironmentCard>
        </div>
      </main>

      <footer className="mx-auto flex w-full max-w-5xl flex-wrap items-center gap-x-5 gap-y-2 px-6 py-4 text-xs text-slate-500">
        <span className="font-medium">Planned next</span>
        <ul className="flex flex-wrap gap-x-5 gap-y-2">
          {MILESTONES.map(({ icon: Icon, label }) => (
            <li key={label} className="flex items-center gap-1.5">
              <Icon aria-hidden="true" className="size-3.5" />
              {label}
            </li>
          ))}
        </ul>
      </footer>
    </div>
  );
}

export default App;
