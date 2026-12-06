import {
  FolderGit2,
  FolderPlus,
  Globe,
  ScrollText,
  Settings,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import type { RegisteredProject, ScopeTarget, SystemStatus, ViewMode } from "../types";

interface SidebarProps {
  scope: ScopeTarget;
  onSelectScope: (scope: ScopeTarget) => void;
  projects: RegisteredProject[];
  onAddProject: () => void;
  onRemoveProject: (path: string) => void;
  viewMode: ViewMode;
  onSelectViewMode: (mode: ViewMode) => void;
  systemStatus: SystemStatus | null;
  onOpenSettings: () => void;
}

export function Sidebar({
  scope,
  onSelectScope,
  projects,
  onAddProject,
  onRemoveProject,
  viewMode,
  onSelectViewMode,
  systemStatus,
  onOpenSettings,
}: SidebarProps) {
  const isGlobal = scope.kind === "global";

  return (
    <aside className="flex h-full w-52 shrink-0 flex-col border-r border-slate-200/80 bg-slate-50">
      <div className="flex items-center gap-2.5 border-b border-slate-200/80 px-4 py-3.5">
        <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-emerald-50 text-emerald-600 ring-1 ring-emerald-200">
          <ShieldCheck className="h-4.5 w-4.5" aria-hidden="true" />
        </div>
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold tracking-tight text-slate-900">
            fnox UI
          </div>
          <div className="text-[11px] text-slate-500">本地密钥维护</div>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto overflow-x-hidden overscroll-none px-3 py-4">
        <nav aria-label="密钥空间">
          <div className="mb-2 flex items-center justify-between px-2">
            <span className="text-[11px] font-medium text-slate-500">密钥空间</span>
            <button
              type="button"
              onClick={onAddProject}
              className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium text-emerald-700 hover:bg-emerald-50 focus-visible:outline-2 focus-visible:outline-emerald-600"
            >
              <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
              添加项目
            </button>
          </div>

          <ul className="space-y-1">
            <li>
              <button
                type="button"
                onClick={() => {
                  onSelectScope({ kind: "global" });
                  onSelectViewMode("secrets");
                }}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition-colors ${
                  isGlobal && viewMode === "secrets"
                    ? "bg-white font-medium text-slate-900 shadow-xs ring-1 ring-slate-200/80"
                    : "text-slate-600 hover:bg-slate-100 hover:text-slate-900"
                }`}
              >
                <Globe className="h-4 w-4 shrink-0 text-emerald-600" aria-hidden="true" />
                <div className="min-w-0 flex-1">
                  <div className="truncate">通用密钥</div>
                  <div className="truncate text-[11px] text-slate-400">所有项目共享</div>
                </div>
              </button>
            </li>

            {projects.map((proj) => {
              const active =
                scope.kind === "project" && scope.path === proj.path && viewMode === "secrets";
              return (
                <li key={proj.path} className="group flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      onSelectScope({ kind: "project", path: proj.path });
                      onSelectViewMode("secrets");
                    }}
                    className={`flex min-w-0 flex-1 items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition-colors ${
                      active
                        ? "bg-white font-medium text-slate-900 shadow-xs ring-1 ring-slate-200/80"
                        : "text-slate-600 hover:bg-slate-100 hover:text-slate-900"
                    }`}
                  >
                    <FolderGit2 className="h-4 w-4 shrink-0 text-sky-600" aria-hidden="true" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate">{proj.name}</div>
                      <div className="truncate text-[11px] text-slate-400">{proj.path}</div>
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={() => onRemoveProject(proj.path)}
                    aria-label={`移除项目 ${proj.name}`}
                    className="rounded p-1.5 text-slate-400 opacity-0 transition-opacity hover:bg-rose-50 hover:text-rose-600 group-hover:opacity-100 focus-visible:opacity-100"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </li>
              );
            })}
          </ul>
        </nav>
      </div>

      <div className="space-y-1 border-t border-slate-200/80 p-3">
        <button
          type="button"
          onClick={() => onSelectViewMode(viewMode === "audit" ? "secrets" : "audit")}
          aria-current={viewMode === "audit" ? "page" : undefined}
          className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium transition-colors ${
            viewMode === "audit"
              ? "bg-white text-emerald-700 shadow-xs ring-1 ring-emerald-200"
              : "text-slate-600 hover:bg-slate-100 hover:text-slate-900"
          }`}
        >
          <ScrollText className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>访问记录</span>
        </button>

        <button
          type="button"
          onClick={onOpenSettings}
          className="flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left text-xs font-medium text-slate-600 transition-colors hover:bg-slate-100 hover:text-slate-900"
        >
          <span className="flex items-center gap-2.5">
            <Settings className="h-4 w-4 shrink-0" aria-hidden="true" />
            <span>设置</span>
          </span>
          {systemStatus && !systemStatus.fnoxFound && (
            <span className="rounded bg-rose-50 px-1.5 py-0.5 text-[10px] text-rose-600 ring-1 ring-rose-200">
              未检测到 fnox
            </span>
          )}
        </button>
      </div>
    </aside>
  );
}
