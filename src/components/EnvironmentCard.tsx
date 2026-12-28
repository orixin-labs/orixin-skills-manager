import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

interface EnvironmentCardProps {
  icon: LucideIcon;
  title: string;
  children: ReactNode;
}

export function EnvironmentCard({ icon: Icon, title, children }: EnvironmentCardProps) {
  return (
    <section className="flex min-w-0 flex-col gap-3 rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
      <h2 className="flex items-center gap-2 text-sm font-semibold text-slate-700">
        <Icon aria-hidden="true" className="size-4 shrink-0 text-slate-400" />
        {title}
      </h2>
      <div className="flex flex-col items-start gap-2 text-sm text-slate-600">{children}</div>
    </section>
  );
}

export function MonoBadge({ children }: { children: ReactNode }) {
  return (
    <code className="max-w-full rounded-md border border-slate-200 bg-slate-50 px-2 py-0.5 font-mono text-xs break-all text-slate-700">
      {children}
    </code>
  );
}

export function PresenceBadge({ found }: { found: boolean }) {
  return (
    <span
      className={`rounded-full px-2 py-0.5 text-xs font-medium ${
        found ? "bg-emerald-50 text-emerald-700" : "bg-amber-50 text-amber-800"
      }`}
    >
      {found ? "Found" : "Not found"}
    </span>
  );
}
