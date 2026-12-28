import { useCallback, useEffect, useState } from "react";
import { ArchiveRestore, Loader2, ShieldCheck, Type, X } from "lucide-react";
import licenseText from "../../LICENSE?raw";
import { listBackups, restoreLockfileBackup } from "../lib/tauri";
import type { BackupEntry, InventorySnapshot } from "../lib/types";
import { useModalDialog } from "../lib/useModalDialog";
import { Notice, PageIntro, Panel, PanelHeading } from "./ui";

interface AboutPageProps {
  snapshot: InventorySnapshot | null;
  version: string;
  markUrl: string;
  onRestored: () => void;
}

function formatSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export function AboutPage({ snapshot, version, markUrl, onRestored }: AboutPageProps) {
  const [showLicense, setShowLicense] = useState(false);
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [backupError, setBackupError] = useState<string | null>(null);
  const [pendingRestore, setPendingRestore] = useState<BackupEntry | null>(null);
  const [restoring, setRestoring] = useState(false);
  const [restoreMessage, setRestoreMessage] = useState<string | null>(null);

  const loadBackups = useCallback(async () => {
    const res = await listBackups();
    if (res.kind === "ok") {
      setBackups(res.data);
      setBackupError(null);
    } else if (res.kind === "error") {
      setBackupError(res.message);
    }
  }, []);

  useEffect(() => {
    void loadBackups();
  }, [loadBackups]);

  async function confirmRestore(entry: BackupEntry) {
    setRestoring(true);
    setBackupError(null);
    setRestoreMessage(null);
    const res = await restoreLockfileBackup(entry.id);
    setRestoring(false);
    setPendingRestore(null);
    if (res.kind === "ok") {
      setRestoreMessage(`Restored lockfile from ${entry.id}.`);
      await loadBackups();
      onRestored();
    } else if (res.kind === "error") {
      setBackupError(res.message);
    }
  }

  return (
    <div className="page-stack">
      <PageIntro title="About" description="Application, licensing, backups, and local environment details." />

      <Panel className="about-brand-panel">
        <img className="about-mark" src={markUrl} alt="Orixin Labs mark" />
        <div>
          <span className="about-overline">ORIXIN LABS</span>
          <h2>Orixin Skills Manager</h2>
          <p>Local desktop manager for agent skills.</p>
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
        <PanelHeading
          title="Lockfile backups"
          detail="Automatic snapshots saved before every lockfile write (latest 20 retained)."
        />
        {backupError && <Notice kind="error" title="Backup error">{backupError}</Notice>}
        {restoreMessage && <Notice kind="info" title="Lockfile restored">{restoreMessage}</Notice>}
        {backups.length === 0 ? (
          <p className="muted-copy">No lockfile backups have been created yet.</p>
        ) : (
          <ul className="backup-list">
            {backups.map((entry) => (
              <li key={entry.id} className="backup-row">
                <div>
                  <code title={entry.path}>{entry.id}</code>
                  <small className="tabular-nums">
                    {entry.createdAt} · {formatSize(entry.sizeBytes)}
                  </small>
                </div>
                <button
                  type="button"
                  className="secondary-button compact"
                  onClick={() => setPendingRestore(entry)}
                >
                  <ArchiveRestore aria-hidden="true" size={14} />
                  <span>Restore</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </Panel>

      <Panel>
        <PanelHeading title="Local environment" detail="Resolved dynamically from the current user profile." />
        <dl className="environment-details">
          <div><dt>Canonical skills directory</dt><dd>{snapshot?.canonicalSkillsDir ?? "Not available"}</dd></div>
          <div><dt>CLI lockfile</dt><dd>{snapshot?.lockfilePath ?? "Not available"}</dd></div>
          <div><dt>Lockfile version</dt><dd className="tabular-nums">{snapshot?.lockfileVersion == null ? "Not available" : String(snapshot.lockfileVersion)}</dd></div>
          <div><dt>Lockfile status</dt><dd>{snapshot?.lockfileExists ? "Found" : "Not found"}</dd></div>
        </dl>
      </Panel>

      {showLicense && <LicenseModal onClose={() => setShowLicense(false)} />}
      {pendingRestore && (
        <RestoreConfirmModal
          entry={pendingRestore}
          busy={restoring}
          onClose={() => setPendingRestore(null)}
          onConfirm={() => void confirmRestore(pendingRestore)}
        />
      )}
    </div>
  );
}

function RestoreConfirmModal({
  entry,
  busy,
  onClose,
  onConfirm,
}: {
  entry: BackupEntry;
  busy: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const dialog = useModalDialog(onClose);

  return (
    <dialog {...dialog} className="action-modal" aria-labelledby="restore-backup-title">
      <div className="wizard-body">
        <header className="wizard-header">
          <div>
            <span className="wizard-overline">Confirm restore</span>
            <h2 id="restore-backup-title">Restore lockfile backup</h2>
          </div>
          <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
            <X aria-hidden="true" size={18} />
          </button>
        </header>
        <div className="wizard-content">
          <p className="modal-copy">
            Restore <code>.skill-lock.json</code> from <code>{entry.id}</code>? A fresh backup of
            your current lockfile will be saved first.
          </p>
        </div>
        <footer className="wizard-footer">
          <button type="button" className="secondary-button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="button" className="primary-button" onClick={onConfirm} disabled={busy}>
            {busy && <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />}
            <span>Restore backup</span>
          </button>
        </footer>
      </div>
    </dialog>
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
