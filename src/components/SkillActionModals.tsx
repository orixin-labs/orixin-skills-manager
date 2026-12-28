import { useEffect, useState } from "react";
import { Loader2, ShieldAlert, X } from "lucide-react";
import { getLockfileSha256, registerLocalSkill, uninstallSkill } from "../lib/tauri";
import type { RegisterLocalResult, SkillRecord } from "../lib/types";
import { useModalDialog } from "../lib/useModalDialog";
import { Notice } from "./ui";

export function RegisterSkillModal({
  skill,
  onClose,
  onCompleted,
}: {
  skill: SkillRecord;
  onClose: () => void;
  onCompleted: () => void;
}) {
  const dialog = useModalDialog(onClose);
  const [preview, setPreview] = useState<RegisterLocalResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    void registerLocalSkill(skill.id, null, true).then((res) => {
      if (stale) return;
      if (res.kind === "ok") setPreview(res.data);
      else if (res.kind === "error") setError(res.message);
      else setError("Lockfile registration requires the desktop app.");
    });
    return () => {
      stale = true;
    };
  }, [skill.id]);

  async function handleConfirm() {
    if (!preview) return;
    setBusy(true);
    setError(null);
    const res = await registerLocalSkill(skill.id, preview.lockfileSha256, false);
    setBusy(false);
    if (res.kind === "ok") {
      onCompleted();
      onClose();
    } else if (res.kind === "error") {
      setError(res.message);
    }
  }

  return (
    <dialog {...dialog} className="action-modal" aria-labelledby="register-skill-title">
      <div className="wizard-body">
        <header className="wizard-header">
          <div>
            <span className="wizard-overline">Lockfile v3</span>
            <h2 id="register-skill-title">Register in Lockfile</h2>
          </div>
          <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
            <X aria-hidden="true" size={18} />
          </button>
        </header>

        <div className="wizard-content">
          <p className="modal-copy">
            Adds <code>{skill.id}</code> to <code>.skill-lock.json</code> as a local skill with a
            deterministic folder hash. A lockfile backup is created automatically before writing.
          </p>
          {error && <Notice kind="error" title="Could not register skill">{error}</Notice>}
          {preview ? (
            <pre className="json-preview">
              {JSON.stringify({ [skill.id]: preview.proposedLockEntry }, null, 2)}
            </pre>
          ) : !error ? (
            <p className="muted-copy">Computing folder hash…</p>
          ) : null}
        </div>

        <footer className="wizard-footer">
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={!preview || busy}
            onClick={() => void handleConfirm()}
          >
            {busy && <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />}
            <span>Register Skill</span>
          </button>
        </footer>
      </div>
    </dialog>
  );
}

export function UninstallSkillModal({
  skill,
  onClose,
  onCompleted,
}: {
  skill: SkillRecord;
  onClose: () => void;
  onCompleted: () => void;
}) {
  const dialog = useModalDialog(onClose);
  const hasLockEntry = Object.keys(skill.rawMetadata).length > 0;
  const hasDiskFolder = skill.hasSkillMd || skill.origin === "untracked_local";
  const [removeFiles, setRemoveFiles] = useState(hasDiskFolder);
  const [removeLockEntry, setRemoveLockEntry] = useState(hasLockEntry);
  const [expectedSha, setExpectedSha] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    void getLockfileSha256().then((res) => {
      if (stale) return;
      if (res.kind === "ok") setExpectedSha(res.data);
      else if (res.kind === "error") setError(res.message);
      else setError("Uninstall requires the desktop app.");
    });
    return () => {
      stale = true;
    };
  }, []);

  async function handleConfirm() {
    if (!expectedSha) return;
    setBusy(true);
    setError(null);
    const res = await uninstallSkill(skill.id, removeFiles, removeLockEntry, expectedSha);
    setBusy(false);
    if (res.kind === "ok") {
      onCompleted();
      onClose();
    } else if (res.kind === "error") {
      setError(res.message);
    }
  }

  return (
    <dialog {...dialog} className="action-modal" aria-labelledby="uninstall-skill-title">
      <div className="wizard-body">
        <header className="wizard-header">
          <div>
            <span className="wizard-overline">Backup protected</span>
            <h2 id="uninstall-skill-title">Uninstall {skill.name}</h2>
          </div>
          <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
            <X aria-hidden="true" size={18} />
          </button>
        </header>

        <div className="wizard-content">
          <div className="notice notice-info">
            <ShieldAlert aria-hidden="true" size={18} />
            <div>
              <strong>Automatic backups enabled</strong>
              <p>
                A backup of the skill folder and <code>.skill-lock.json</code> will be saved before
                anything is removed.
              </p>
            </div>
          </div>

          {error && <Notice kind="error" title="Could not uninstall skill">{error}</Notice>}

          <div className="checkbox-stack">
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={removeFiles}
                onChange={(e) => setRemoveFiles(e.target.checked)}
              />
              <span>Remove skill folder from canonical directory</span>
            </label>
            {hasLockEntry && (
              <label className="checkbox-label">
                <input
                  type="checkbox"
                  checked={removeLockEntry}
                  onChange={(e) => setRemoveLockEntry(e.target.checked)}
                />
                <span>Remove entry from .skill-lock.json</span>
              </label>
            )}
          </div>
        </div>

        <footer className="wizard-footer">
          <button type="button" className="secondary-button" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="danger-button"
            disabled={busy || !expectedSha || (!removeFiles && !removeLockEntry)}
            onClick={() => void handleConfirm()}
          >
            {busy && <Loader2 aria-hidden="true" size={14} className="refresh-spinning" />}
            <span>Uninstall</span>
          </button>
        </footer>
      </div>
    </dialog>
  );
}
