import { useState } from "react";
import { ShieldCheck, Type, X } from "lucide-react";
import licenseText from "../../LICENSE?raw";
import type { InventorySnapshot } from "../lib/types";
import { useModalDialog } from "../lib/useModalDialog";
import { PageIntro, Panel, PanelHeading } from "./ui";

interface AboutPageProps {
  snapshot: InventorySnapshot | null;
  version: string;
  markUrl: string;
}

export function AboutPage({ snapshot, version, markUrl }: AboutPageProps) {
  const [showLicense, setShowLicense] = useState(false);

  return (
    <div className="page-stack">
      <PageIntro title="About" description="Application, licensing, and local environment details." />

      <Panel className="about-brand-panel">
        <img className="about-mark" src={markUrl} alt="Orixin Labs mark" />
        <div>
          <span className="about-overline">ORIXIN LABS</span>
          <h2>Orixin Skills Manager</h2>
          <p>Local desktop inventory for agent skills.</p>
        </div>
        <span className="version-chip">v{version}</span>
      </Panel>

      <div className="about-grid">
        <Panel>
          <PanelHeading title="License & brand" />
          <div className="about-note">
            <ShieldCheck aria-hidden="true" size={18} />
            <p>
              The source code is licensed under the MIT License. The “Orixin Labs” name, logo,
              and branding are not licensed under MIT.
            </p>
          </div>
          <button type="button" className="text-link" onClick={() => setShowLicense(true)}>
            View MIT License
          </button>
        </Panel>
        <Panel>
          <PanelHeading title="Typography" />
          <div className="about-note">
            <Type aria-hidden="true" size={18} />
            <p>
              IBM Plex Sans SemiCondensed, IBM Plex Sans, and IBM Plex Mono are bundled locally under
              the SIL Open Font License. Attribution and license terms are in{" "}
              <code>src/assets/fonts/OFL.txt</code>.
            </p>
          </div>
        </Panel>
      </div>

      <Panel>
        <PanelHeading title="Local environment" detail="These values are read-only and resolved at runtime." />
        <dl className="environment-details">
          <div><dt>Canonical skills directory</dt><dd>{snapshot?.canonicalSkillsDir ?? "Not available"}</dd></div>
          <div><dt>CLI lockfile</dt><dd>{snapshot?.lockfilePath ?? "Not available"}</dd></div>
          <div><dt>Lockfile version</dt><dd className="tabular-nums">{snapshot?.lockfileVersion == null ? "Not available" : String(snapshot.lockfileVersion)}</dd></div>
          <div><dt>Lockfile status</dt><dd>{snapshot?.lockfileExists ? "Found" : "Not found"}</dd></div>
        </dl>
      </Panel>

      {showLicense && <LicenseModal onClose={() => setShowLicense(false)} />}
    </div>
  );
}

function LicenseModal({ onClose }: { onClose: () => void }) {
  const dialog = useModalDialog(onClose);

  return (
    <dialog {...dialog} className="license-modal" aria-labelledby="license-title">
      <div className="license-body">
        <div className="license-heading">
          <h2 id="license-title">MIT License</h2>
          <button type="button" className="icon-button" aria-label="Close license" onClick={onClose}>
            <X aria-hidden="true" size={17} />
          </button>
        </div>
        <pre tabIndex={0}>{licenseText}</pre>
      </div>
    </dialog>
  );
}
