import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertCircle, Download, RefreshCw, ShieldAlert, ShieldCheck, Terminal } from "lucide-react";
import { api } from "./api";
import { AuditView } from "./components/AuditView";
import { SecretsView } from "./components/SecretsView";
import { SettingsModal } from "./components/SettingsModal";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { useAppUpdater } from "./hooks/useAppUpdater";
import type {
  AppPreferences,
  AuditConfig,
  ProviderInfo,
  ScopeBundle,
  ScopeOverview,
  ScopeTarget,
  SecretMetadata,
  SystemStatus,
  ViewMode,
} from "./types";

const DEFAULT_PREFS: AppPreferences = {
  projects: [],
  customFnoxPath: null,
};

function scopeCacheKey(targetScope: ScopeTarget, targetProfile: string): string {
  return targetScope.kind === "global"
    ? `global::${targetProfile}`
    : `project:${targetScope.path}::${targetProfile}`;
}

export function App() {
  const [systemStatus, setSystemStatus] = useState<SystemStatus | null>(null);
  const [prefs, setPrefs] = useState<AppPreferences>(DEFAULT_PREFS);
  const [scope, setScope] = useState<ScopeTarget>({ kind: "global" });
  const [profile, setProfile] = useState("default");
  const [viewMode, setViewMode] = useState<ViewMode>("secrets");

  const [overview, setOverview] = useState<ScopeOverview | null>(null);
  const [secrets, setSecrets] = useState<SecretMetadata[]>([]);
  const [providers, setProviders] = useState<ProviderInfo[]>([]);
  const [loadedScopeKey, setLoadedScopeKey] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [settingUp, setSettingUp] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [cliBannerDismissed, setCliBannerDismissed] = useState(false);
  const [installingCli, setInstallingCli] = useState(false);
  const [cliNotice, setCliNotice] = useState<string | null>(null);

  const [auditConfig, setAuditConfig] = useState<AuditConfig | null>(null);
  const [auditToggling, setAuditToggling] = useState(false);
  const [auditLoading, setAuditLoading] = useState(false);
  const [auditRefreshSeq, setAuditRefreshSeq] = useState(0);

  const updater = useAppUpdater();
  const hasPendingUpdate =
    updater.status === "available" ||
    updater.status === "downloading" ||
    updater.status === "installing" ||
    (updater.status === "error" && updater.availableVersion !== null);

  // Ephemeral RAM-only metadata cache & request sequence guard to prevent
  // stale/empty-state flashes when switching between projects.
  const scopeCacheRef = useRef<Map<string, ScopeBundle>>(new Map());
  const requestSeqRef = useRef(0);

  const loadBootstrap = useCallback(async () => {
    try {
      const [status, loadedPrefs] = await Promise.all([
        api.getSystemStatus(),
        api.getPreferences(),
      ]);
      setSystemStatus(status);
      setPrefs(loadedPrefs);
    } catch (error) {
      setErrorBanner(String(error));
    }
  }, []);

  const loadScopeData = useCallback(
    async (targetScope: ScopeTarget, targetProfile: string) => {
      const key = scopeCacheKey(targetScope, targetProfile);
      const seq = ++requestSeqRef.current;
      const cached = scopeCacheRef.current.get(key);
      if (cached) {
        setOverview(cached.overview);
        setSecrets(cached.secrets);
        setProviders(cached.providers);
        setLoadedScopeKey(key);
      }

      setLoading(true);
      setErrorBanner(null);
      try {
        const bundle = await api.loadScopeBundle(targetScope, targetProfile);
        if (seq !== requestSeqRef.current) return;
        scopeCacheRef.current.set(key, bundle);
        setOverview(bundle.overview);
        setSecrets(bundle.secrets);
        setProviders(bundle.providers);
        setLoadedScopeKey(key);
      } catch (error) {
        if (seq !== requestSeqRef.current) return;
        setErrorBanner(String(error));
        if (!cached) {
          setSecrets([]);
          setProviders([]);
        }
        setLoadedScopeKey(key);
      } finally {
        if (seq === requestSeqRef.current) {
          setLoading(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    let shown = false;
    let raf1 = 0;
    let raf2 = 0;

    const revealWindow = () => {
      if (shown) return;
      shown = true;
      void getCurrentWindow()
        .show()
        .catch(() => {});
    };

    const fallbackTimer = window.setTimeout(revealWindow, 150);
    raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(revealWindow);
    });

    return () => {
      window.clearTimeout(fallbackTimer);
      if (raf1) window.cancelAnimationFrame(raf1);
      if (raf2) window.cancelAnimationFrame(raf2);
    };
  }, []);

  useEffect(() => {
    void loadBootstrap();
  }, [loadBootstrap]);

  useEffect(() => {
    void loadScopeData(scope, profile);
  }, [scope, profile, loadScopeData]);

  const loadAuditConfig = useCallback(async () => {
    try {
      const cfg = await api.getAuditConfig();
      setAuditConfig(cfg);
    } catch (error) {
      setErrorBanner(String(error));
    }
  }, []);

  useEffect(() => {
    if (viewMode === "audit") {
      void loadAuditConfig();
    }
  }, [viewMode, auditRefreshSeq, loadAuditConfig]);

  const handleToggleAudit = async (enabled: boolean) => {
    setAuditToggling(true);
    try {
      const updated = await api.saveAuditConfig(enabled, auditConfig?.customPath ?? null);
      setAuditConfig(updated);
      setAuditRefreshSeq((n) => n + 1);
    } catch (error) {
      setErrorBanner(String(error));
    } finally {
      setAuditToggling(false);
    }
  };

  const handleSelectScope = (nextScope: ScopeTarget) => {
    setScope(nextScope);
    setProfile("default");
  };

  const handleAddProject = async () => {
    try {
      const dir = await api.pickDirectory();
      if (!dir) return;
      const updated = await api.addProject(dir);
      setPrefs(updated);
      const matched =
        updated.projects.find((p) => p.path === dir) ??
        updated.projects[updated.projects.length - 1];
      setScope({ kind: "project", path: matched?.path ?? dir });
      setProfile("default");
      setViewMode("secrets");
    } catch (error) {
      setErrorBanner(String(error));
    }
  };

  const handleRemoveProject = async (path: string) => {
    try {
      const updated = await api.removeProject(path);
      setPrefs(updated);
      const prefix = `project:${path}::`;
      for (const k of scopeCacheRef.current.keys()) {
        if (k.startsWith(prefix)) {
          scopeCacheRef.current.delete(k);
        }
      }
      if (scope.kind === "project" && scope.path === path) {
        setScope({ kind: "global" });
        setProfile("default");
      }
    } catch (error) {
      setErrorBanner(String(error));
    }
  };

  const handleQuickSetup = async (mode: "age" | "keychain", touchId: boolean) => {
    setSettingUp(true);
    setErrorBanner(null);
    try {
      await api.quickSetupGlobal(mode, touchId);
      await loadBootstrap();
      await loadScopeData(scope, profile);
    } catch (error) {
      setErrorBanner(String(error));
    } finally {
      setSettingUp(false);
    }
  };

  const refreshCurrent = async () => {
    await Promise.all([loadBootstrap(), loadScopeData(scope, profile)]);
  };

  const refreshScope = () => loadScopeData(scope, profile);

  const handleInstallBundledCli = async (): Promise<string> => {
    setInstallingCli(true);
    setErrorBanner(null);
    try {
      const res = await api.installBundledCli();
      setSystemStatus(res.status);
      setCliNotice(res.message);
      return res.message;
    } catch (error) {
      setErrorBanner(String(error));
      throw error;
    } finally {
      setInstallingCli(false);
    }
  };

  const currentScopeKey = scopeCacheKey(scope, profile);
  const cachedBundle =
    loadedScopeKey !== currentScopeKey
      ? scopeCacheRef.current.get(currentScopeKey) ?? null
      : null;
  const displayOverview = cachedBundle ? cachedBundle.overview : overview;
  const displaySecrets = cachedBundle ? cachedBundle.secrets : secrets;
  const displayProviders = cachedBundle ? cachedBundle.providers : providers;
  const isScopeLoading = loadedScopeKey !== currentScopeKey && !cachedBundle;

  const isWindows = systemStatus?.platform === "windows";
  const needsOnboarding =
    systemStatus !== null &&
    (!systemStatus.globalConfigExists || !systemStatus.defaultStorageMode);

  return (
    <div className="flex h-full w-full overflow-hidden bg-white text-slate-900">
      <Sidebar
        scope={scope}
        onSelectScope={handleSelectScope}
        projects={prefs.projects}
        onAddProject={() => void handleAddProject()}
        onRemoveProject={(p) => void handleRemoveProject(p)}
        viewMode={viewMode}
        onSelectViewMode={setViewMode}
        systemStatus={systemStatus}
        hasUpdate={hasPendingUpdate}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-white">
        <TopBar
          scope={scope}
          viewMode={viewMode}
          overview={displayOverview}
          profile={profile}
          platform={systemStatus?.platform}
          onChangeProfile={setProfile}
          onRefresh={() => {
            if (viewMode === "audit") {
              setAuditRefreshSeq((n) => n + 1);
            } else {
              void refreshCurrent();
            }
          }}
          loading={viewMode === "audit" ? auditLoading : loading}
          auditEnabled={auditConfig?.enabled ?? false}
          auditConfigReady={auditConfig !== null}
          auditToggling={auditToggling}
          onToggleAudit={(next) => void handleToggleAudit(next)}
        />

        <main className="flex min-h-0 flex-1 flex-col overflow-hidden px-5 py-4">
          {!updater.bannerDismissed && hasPendingUpdate && updater.availableVersion && (
            <div
              role="status"
              className={`mb-3 flex shrink-0 items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-xs ${
                updater.status === "error"
                  ? "border-rose-200 bg-rose-50 text-rose-800"
                  : "border-emerald-200 bg-emerald-50 text-emerald-900"
              }`}
            >
              <div className="flex min-w-0 flex-1 items-center gap-2">
                {updater.status === "downloading" || updater.status === "installing" ? (
                  <RefreshCw className="h-4 w-4 shrink-0 animate-spin text-emerald-600" aria-hidden="true" />
                ) : (
                  <Download
                    className={`h-4 w-4 shrink-0 ${
                      updater.status === "error" ? "text-rose-600" : "text-emerald-600"
                    }`}
                    aria-hidden="true"
                  />
                )}
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium">
                    {updater.status === "downloading"
                      ? `正在下载新版本 v${updater.availableVersion}${updater.progress !== null ? ` (${updater.progress}%)` : "..."}`
                      : updater.status === "installing"
                        ? `正在安装 v${updater.availableVersion} 并重启...`
                        : updater.status === "error"
                          ? `更新 v${updater.availableVersion} 失败: ${updater.error ?? "未知错误"}`
                          : `发现新版本 v${updater.availableVersion}，可直接在应用内升级`}
                  </div>
                  {updater.status === "downloading" && updater.progress !== null && (
                    <div className="mt-1.5 h-1 w-full max-w-xs overflow-hidden rounded-full bg-emerald-200/80">
                      <div
                        className="h-full bg-emerald-600 transition-all"
                        style={{ width: `${updater.progress}%` }}
                      />
                    </div>
                  )}
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  disabled={updater.status === "downloading" || updater.status === "installing"}
                  onClick={() => void updater.installUpdate()}
                  className={`rounded-md px-2.5 py-1 text-[11px] font-medium text-white disabled:opacity-50 ${
                    updater.status === "error"
                      ? "bg-rose-600 hover:bg-rose-700"
                      : "bg-emerald-600 hover:bg-emerald-700"
                  }`}
                >
                  {updater.status === "downloading"
                    ? "下载中..."
                    : updater.status === "installing"
                      ? "安装中..."
                      : updater.status === "error"
                        ? "重试更新"
                        : "立即更新"}
                </button>
                {updater.status !== "downloading" && updater.status !== "installing" && (
                  <button
                    type="button"
                    onClick={updater.dismissBanner}
                    className={`rounded px-2 py-1 text-[11px] ${
                      updater.status === "error"
                        ? "text-rose-700 hover:bg-rose-100"
                        : "text-emerald-700 hover:bg-emerald-100"
                    }`}
                  >
                    稍后
                  </button>
                )}
              </div>
            </div>
          )}

          {systemStatus && !systemStatus.fnoxFound && (
            <div
              role="alert"
              className="mb-4 flex shrink-0 items-start justify-between gap-3 rounded-xl border border-rose-200 bg-rose-50 p-4 text-xs text-rose-800"
            >
              <div className="flex items-start gap-2.5">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-rose-600" aria-hidden="true" />
                <div>
                  <div className="font-semibold">未检测到 fnox</div>
                  <p className="mt-0.5 opacity-90">
                    {isWindows ? (
                      <>
                        请运行 <code className="font-mono">mise use -g fnox</code>、从 jdx/fnox Releases 下载，或改用完整版安装包。
                      </>
                    ) : (
                      <>
                        请先运行 <code className="font-mono">brew install fnox</code>，或在设置中指定路径，或改用完整版安装包。
                      </>
                    )}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setSettingsOpen(true)}
                className="shrink-0 rounded-md bg-rose-100 px-2.5 py-1 font-medium text-rose-800 hover:bg-rose-200"
              >
                打开设置
              </button>
            </div>
          )}

          {systemStatus?.bundledFnoxPath &&
            !systemStatus.cliInPath &&
            !cliBannerDismissed && (
              <div className="mb-3 flex shrink-0 items-center justify-between gap-3 rounded-xl border border-sky-200 bg-sky-50 px-3.5 py-2.5 text-xs text-sky-900">
                <div className="flex min-w-0 items-center gap-2">
                  <Terminal className="h-4 w-4 shrink-0 text-sky-600" aria-hidden="true" />
                  <span className="truncate">
                    内置 fnox 已就绪，安装到命令行后终端与 AI 可直接调用
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    disabled={installingCli}
                    onClick={() => void handleInstallBundledCli().catch(() => {})}
                    className="rounded-md bg-sky-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-sky-700 disabled:opacity-50"
                  >
                    {installingCli ? "安装中..." : "安装命令行"}
                  </button>
                  <button
                    type="button"
                    onClick={() => setCliBannerDismissed(true)}
                    className="rounded px-2 py-1 text-[11px] text-sky-700 hover:bg-sky-100"
                  >
                    稍后
                  </button>
                </div>
              </div>
            )}

          {cliNotice && (
            <div
              role="status"
              className="mb-3 flex shrink-0 items-center justify-between gap-3 rounded-xl border border-emerald-200 bg-emerald-50 px-3.5 py-2 text-xs text-emerald-800"
            >
              <span>{cliNotice}</span>
              <button
                type="button"
                onClick={() => setCliNotice(null)}
                className="shrink-0 rounded px-2 py-0.5 text-[11px] hover:bg-emerald-100"
              >
                关闭
              </button>
            </div>
          )}

          {errorBanner && (
            <div
              role="alert"
              className="mb-4 flex shrink-0 items-start justify-between gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-xs text-rose-800"
            >
              <div className="flex items-start gap-2">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-rose-600" aria-hidden="true" />
                <span className="whitespace-pre-wrap font-mono">{errorBanner}</span>
              </div>
              <button
                type="button"
                onClick={() => setErrorBanner(null)}
                className="shrink-0 rounded px-2 py-0.5 text-[11px] hover:bg-rose-100"
              >
                关闭
              </button>
            </div>
          )}

          {needsOnboarding ? (
            <div className="min-h-0 flex-1 overflow-y-auto overscroll-none">
              <div className="mx-auto mt-12 max-w-md rounded-2xl border border-slate-200 bg-slate-50/70 p-8 text-center">
                <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-xl bg-emerald-50 text-emerald-600 ring-1 ring-emerald-200">
                  <ShieldCheck className="h-6 w-6" aria-hidden="true" />
                </div>
                <h2 className="mt-4 text-base font-semibold text-slate-900">
                  开始安全管理你的密钥与环境变量
                </h2>
                <p className="mt-2 text-xs leading-relaxed text-slate-500">
                  基于 <code className="font-mono text-slate-700">fnox</code> 原生格式，默认本地加密保存。
                </p>
                <div className="mt-6 flex flex-col gap-2.5">
                  <button
                    type="button"
                    disabled={settingUp}
                    onClick={() => void handleQuickSetup("age", false)}
                    className="rounded-lg bg-emerald-600 px-4 py-2.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
                  >
                    {settingUp ? "正在初始化..." : "一键启用（本地加密文件）"}
                  </button>
                  <button
                    type="button"
                    disabled={settingUp}
                    onClick={() => void handleQuickSetup("keychain", systemStatus?.platform === "macos")}
                    className="rounded-lg border border-slate-200 bg-white px-4 py-2 text-xs text-slate-600 hover:bg-slate-50 hover:text-slate-900 disabled:opacity-50"
                  >
                    {isWindows ? "或改用 Windows 凭据管理器保存" : "或改用系统钥匙串保存"}
                  </button>
                </div>
              </div>
            </div>
          ) : viewMode === "audit" ? (
            <AuditView
              scope={scope}
              refreshSeq={auditRefreshSeq}
              auditEnabled={auditConfig?.enabled ?? true}
              onLoadingChange={setAuditLoading}
              onError={setErrorBanner}
            />
          ) : (
            <SecretsView
              scope={scope}
              profile={profile}
              secrets={displaySecrets}
              providers={displayProviders}
              loading={isScopeLoading}
              onRefresh={refreshScope}
              onNavigateGlobal={() => handleSelectScope({ kind: "global" })}
              onError={setErrorBanner}
            />
          )}
        </main>
      </div>

      <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        scope={scope}
        profile={profile}
        preferences={prefs}
        systemStatus={systemStatus}
        providers={displayProviders}
        updater={updater}
        onSavePreferences={async (next) => {
          const updated = await api.updatePreferences(next);
          setPrefs(updated);
          await loadBootstrap();
        }}
        onEnableBuiltinProvider={async (mode, touchId, setDefault) => {
          const updatedStatus = await api.enableBuiltinProvider(mode, touchId, setDefault);
          setSystemStatus(updatedStatus);
          await loadScopeData(scope, profile);
        }}
        onSetDefaultProvider={async (sourcePath, prof, name) => {
          const updatedStatus = await api.setDefaultProvider(sourcePath, prof, name);
          setSystemStatus(updatedStatus);
          await loadScopeData(scope, profile);
        }}
        onInstallBundledCli={handleInstallBundledCli}
        onRefresh={refreshCurrent}
      />
    </div>
  );
}

export default App;
