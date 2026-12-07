import { useCallback, useEffect, useState } from "react";
import { AlertCircle, ShieldAlert, ShieldCheck } from "lucide-react";
import { api } from "./api";
import { AuditView } from "./components/AuditView";
import { SecretsView } from "./components/SecretsView";
import { SettingsModal } from "./components/SettingsModal";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import type {
  AppPreferences,
  ProviderInfo,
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

export function App() {
  const [systemStatus, setSystemStatus] = useState<SystemStatus | null>(null);
  const [prefs, setPrefs] = useState<AppPreferences>(DEFAULT_PREFS);
  const [scope, setScope] = useState<ScopeTarget>({ kind: "global" });
  const [profile, setProfile] = useState("default");
  const [viewMode, setViewMode] = useState<ViewMode>("secrets");

  const [overview, setOverview] = useState<ScopeOverview | null>(null);
  const [secrets, setSecrets] = useState<SecretMetadata[]>([]);
  const [providers, setProviders] = useState<ProviderInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [settingUp, setSettingUp] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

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
      setLoading(true);
      setErrorBanner(null);
      try {
        const ov = await api.getScopeOverview(targetScope, targetProfile);
        setOverview(ov);
        if (ov.initialized) {
          const [secList, provList] = await Promise.all([
            api.listSecretsMetadata(targetScope, targetProfile),
            api.listProviders(targetScope, targetProfile),
          ]);
          setSecrets(secList);
          setProviders(provList);
        } else {
          setSecrets([]);
          setProviders([]);
        }
      } catch (error) {
        setErrorBanner(String(error));
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  useEffect(() => {
    void loadBootstrap();
  }, [loadBootstrap]);

  useEffect(() => {
    void loadScopeData(scope, profile);
  }, [scope, profile, loadScopeData]);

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
        onOpenSettings={() => setSettingsOpen(true)}
      />

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-white">
        <TopBar
          scope={scope}
          viewMode={viewMode}
          overview={overview}
          profile={profile}
          platform={systemStatus?.platform}
          onChangeProfile={setProfile}
          onRefresh={() => void refreshCurrent()}
          loading={loading}
        />

        <main className="flex min-h-0 flex-1 flex-col overflow-hidden px-5 py-4">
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
                        请先运行 <code className="font-mono">winget install jdx.fnox</code> 或{" "}
                        <code className="font-mono">scoop install fnox</code>，或在设置中指定路径。
                      </>
                    ) : (
                      <>
                        请先运行 <code className="font-mono">brew install fnox</code>，或在设置中指定路径。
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
            <AuditView scope={scope} onError={setErrorBanner} />
          ) : (
            <SecretsView
              scope={scope}
              profile={profile}
              secrets={secrets}
              providers={providers}
              onRefresh={refreshCurrent}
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
        providers={providers}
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
        onRefresh={refreshCurrent}
      />
    </div>
  );
}

export default App;
