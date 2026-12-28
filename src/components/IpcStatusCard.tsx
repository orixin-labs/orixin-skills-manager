import { CircleAlert, CircleCheck, Globe, LoaderCircle } from "lucide-react";
import type { EnvironmentResult } from "../lib/tauri";

function describe(result: EnvironmentResult | null) {
  if (!result) {
    return {
      Icon: LoaderCircle,
      tone: "bg-slate-100 text-slate-500",
      label: "Connecting",
      detail: "Reading environment status from the native backend.",
    };
  }

  switch (result.kind) {
    case "connected":
      return {
        Icon: CircleCheck,
        tone: "bg-emerald-50 text-emerald-700",
        label: "Connected",
        detail: "The native backend is responding.",
      };
    case "preview":
      return {
        Icon: Globe,
        tone: "bg-sky-50 text-sky-700",
        label: "Browser Preview",
        detail: "Running outside Tauri. Start with npm run tauri dev to read local data.",
      };
    case "error":
      return {
        Icon: CircleAlert,
        tone: "bg-rose-50 text-rose-700",
        label: "Error",
        detail: result.message,
      };
  }
}

export function IpcStatusCard({ result }: { result: EnvironmentResult | null }) {
  const { Icon, tone, label, detail } = describe(result);

  return (
    <section
      role="status"
      className="flex items-center gap-4 rounded-xl border border-slate-200 bg-white p-5 shadow-xs"
    >
      <div className={`flex size-11 shrink-0 items-center justify-center rounded-lg ${tone}`}>
        <Icon
          aria-hidden="true"
          className={`size-5 ${result ? "" : "animate-spin motion-reduce:animate-none"}`}
        />
      </div>
      <div className="min-w-0">
        <h2 className="text-sm font-medium text-slate-500">Native IPC Status</h2>
        <p className="text-lg font-semibold">{label}</p>
        <p className="text-sm wrap-break-word text-slate-600">{detail}</p>
      </div>
    </section>
  );
}
