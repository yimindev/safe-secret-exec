import { RefreshCw } from "lucide-react";
import type { ScopeOverview, ScopeTarget, ViewMode } from "../types";

interface TopBarProps {
  scope: ScopeTarget;
  viewMode: ViewMode;
  overview: ScopeOverview | null;
  profile: string;
  platform?: string;
  onChangeProfile: (profile: string) => void;
  onRefresh: () => void;
  loading: boolean;
}

export function TopBar({
  scope,
  viewMode,
  overview,
  profile,
  platform,
  onChangeProfile,
  onRefresh,
  loading,
}: TopBarProps) {
  const isMac = platform ? platform === "macos" : navigator.userAgent.includes("Mac");
  const dragProps = isMac ? { "data-tauri-drag-region": "" } : {};

  const scopeTitle =
    viewMode === "audit"
      ? "访问记录"
      : scope.kind === "global"
        ? "通用密钥"
        : scope.path.split(/[\\/]/).filter(Boolean).pop() ?? scope.path;

  const profiles = overview?.profiles ?? [];
  const showProfileSwitcher = viewMode === "secrets" && profiles.length > 1;

  return (
    <header
      {...dragProps}
      className="shrink-0 border-b border-slate-200/80 bg-white px-5 pb-3 pt-3.5"
    >
      <div {...dragProps} className="flex items-center justify-between gap-3">
        <div {...dragProps} className="min-w-0">
          <h1
            {...dragProps}
            className="truncate text-base font-semibold text-slate-900"
          >
            {scopeTitle}
          </h1>
          {viewMode === "secrets" && (
            <p
              {...dragProps}
              className="mt-0.5 truncate text-xs text-slate-500"
            >
              {scope.kind === "global" ? "在所有项目中默认可用" : scope.path}
            </p>
          )}
          {viewMode === "audit" && (
            <p
              {...dragProps}
              className="mt-0.5 truncate text-xs text-slate-500"
            >
              仅记录密钥被读取的时间与来源，绝不记录密钥值
            </p>
          )}
        </div>

        <div className="flex items-center gap-2.5">
          {showProfileSwitcher && (
            <div className="flex items-center gap-1.5">
              <label htmlFor="profile-select" className="text-xs text-slate-500">
                环境
              </label>
              <select
                id="profile-select"
                value={profile}
                onChange={(e) => onChangeProfile(e.target.value)}
                className="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-800 focus-visible:outline-2 focus-visible:outline-emerald-600"
              >
                {profiles.map((p) => (
                  <option key={p.name} value={p.name}>
                    {p.name} ({p.secretCount})
                  </option>
                ))}
              </select>
            </div>
          )}

          <button
            type="button"
            onClick={onRefresh}
            disabled={loading}
            aria-label="刷新"
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white p-1.5 text-slate-600 hover:bg-slate-50 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>
      </div>
    </header>
  );
}
