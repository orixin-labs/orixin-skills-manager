import { useEffect, useState, type ReactNode } from "react";
import { ArrowUpRight, Check, CircleAlert, CircleCheck, Copy, Info } from "lucide-react";
import { STATUS_BADGE, originPillDisplay, type PillTone } from "../lib/labels";
import type { SkillOrigin, SkillStatus, SourceKind } from "../lib/types";

export function PageIntro({
  title,
  description,
  aside,
}: {
  title: string;
  description: string;
  aside?: ReactNode;
}) {
  return (
    <div className="page-intro">
      <div>
        <h1>{title}</h1>
        <p>{description}</p>
      </div>
      {aside}
    </div>
  );
}

export function Panel({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return <section className={`panel ${className}`}>{children}</section>;
}

export function PanelHeading({
  title,
  detail,
  aside,
}: {
  title: string;
  detail?: string;
  aside?: ReactNode;
}) {
  return (
    <div className="panel-heading">
      <div>
        <h2>{title}</h2>
        {detail && <p>{detail}</p>}
      </div>
      {aside}
    </div>
  );
}

export function StatusPill({
  children,
  tone = "neutral",
}: {
  children: ReactNode;
  tone?: PillTone;
}) {
  return <span className={`status-pill tone-${tone}`}>{children}</span>;
}

export function StatusBadge({ status }: { status: SkillStatus }) {
  const { label, tone } = STATUS_BADGE[status];
  return <StatusPill tone={tone}>{label}</StatusPill>;
}

export function OriginPill({
  origin,
  sourceKind,
  sourceType,
}: {
  origin: SkillOrigin;
  sourceKind?: SourceKind | null;
  sourceType?: string | null;
}) {
  const { label, className } = originPillDisplay(origin, sourceKind, sourceType);
  return <span className={`origin-pill ${className}`}>{label}</span>;
}

function useCopyFeedback(value: string) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");

  useEffect(() => {
    if (state === "idle") return;
    const timer = window.setTimeout(() => setState("idle"), 1600);
    return () => window.clearTimeout(timer);
  }, [state]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      setState("copied");
    } catch {
      setState("failed");
    }
  }

  return { state, copy };
}

export function CopyButton({
  value,
  label,
  title,
  iconOnly = false,
  disabled = false,
}: {
  value: string;
  label: string;
  title?: string;
  iconOnly?: boolean;
  disabled?: boolean;
}) {
  const { state, copy } = useCopyFeedback(value);
  const Icon = state === "copied" ? Check : Copy;
  const feedback = state === "copied" ? "Copied" : state === "failed" ? "Copy failed" : null;

  return (
    <button
      type="button"
      className={`copy-button ${iconOnly ? "is-icon-only" : ""} ${state === "copied" ? "is-copied" : ""}`}
      onClick={() => void copy()}
      disabled={disabled}
      title={feedback ?? title ?? label}
      aria-label={iconOnly ? label : undefined}
    >
      <Icon aria-hidden="true" size={13} />
      {!iconOnly && <span>{feedback ?? label}</span>}
      <span className="sr-only" role="status">{feedback}</span>
    </button>
  );
}

/** A shortened hash that copies the full value when clicked. */
export function HashValue({ value }: { value: string }) {
  const { state, copy } = useCopyFeedback(value);
  const Icon = state === "copied" ? Check : Copy;

  return (
    <button
      type="button"
      className={`hash-value ${state === "copied" ? "is-copied" : ""}`}
      onClick={() => void copy()}
      title={`${value}\nClick to copy`}
      aria-label={`Copy ${value}`}
    >
      <code>{value.slice(0, 8)}</code>
      <Icon aria-hidden="true" size={11} />
      <span className="hash-feedback" role="status">
        {state === "copied" ? "Copied" : state === "failed" ? "Copy failed" : ""}
      </span>
    </button>
  );
}

export function Notice({
  kind,
  title,
  children,
}: {
  kind: "error" | "info";
  title: string;
  children: ReactNode;
}) {
  const Icon = kind === "error" ? CircleAlert : Info;
  return (
    <div className={`notice notice-${kind}`} role={kind === "error" ? "alert" : "status"}>
      <Icon aria-hidden="true" size={19} />
      <div>
        <strong>{title}</strong>
        <p>{children}</p>
      </div>
    </div>
  );
}

export function MetricCard({
  label,
  value,
  detail,
  tone = "mist",
}: {
  label: string;
  value: number;
  detail: string;
  tone?: "mist" | "cyan" | "purple" | "amber" | "coral";
}) {
  return (
    <div className={`metric-card metric-${tone}`}>
      <div className="metric-topline">
        <span>{label}</span>
        <span className="metric-mark" aria-hidden="true" />
      </div>
      <strong className="metric-value tabular-nums">{value.toLocaleString()}</strong>
      <span className="metric-detail">{detail}</span>
    </div>
  );
}

export function ExternalMark() {
  return <ArrowUpRight aria-hidden="true" size={14} />;
}

export function LinkHealthIcon({ healthy }: { healthy: boolean }) {
  const Icon = healthy ? CircleCheck : CircleAlert;
  return <Icon aria-hidden="true" size={16} />;
}
