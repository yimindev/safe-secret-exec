import { useEffect, useState } from "react";
import {
  CheckCircle2,
  Download,
  FileKey2,
  Fingerprint,
  KeyRound,
  RefreshCw,
  Stethoscope,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import { formatError } from "../validation";
import type { AppUpdaterState } from "../hooks/useAppUpdater";
import type {
  AppPreferences,
  CheckReport,
  ProviderInfo,
  ScopeTarget,
  SystemStatus,
} from "../types";
import { Modal } from "./Modal";

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
  scope: ScopeTarget;
  profile: string;
  preferences: AppPreferences;
  systemStatus: SystemStatus | null;
  providers: ProviderInfo[];
  updater: AppUpdaterState;
  onSavePreferences: (next: AppPreferences) => Promise<void>;
  onEnableBuiltinProvider: (
    mode: "age" | "keychain",
    touchId: boolean,
    setDefault: boolean,
  ) => Promise<void>;
  onSetDefaultProvider: (
    sourcePath: string | null,
    profile: string,
    name: string,
  ) => Promise<void>;
  onInstallBundledCli?: () => Promise<string>;
  onRefresh: () => Promise<void>;
}

export function SettingsModal({
  open,
  onClose,
  scope,
  profile,
  preferences,
  systemStatus,
  providers,
  updater,
  onSavePreferences,
  onEnableBuiltinProvider,
  onSetDefaultProvider,
  onInstallBundledCli,
  onRefresh,
}: SettingsModalProps) {
  const [customFnoxPath, setCustomFnoxPath] = useState("");
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [checkReport, setCheckReport] = useState<CheckReport | null>(null);
  const [cliMsg, setCliMsg] = useState<string | null>(null);
  const [testResult, setTestResult] = useState<{
    name: string;
    success: boolean;
    message: string;
  } | null>(null);

  const isWindows = systemStatus?.platform === "windows";
  const isMac = systemStatus
    ? systemStatus.platform === "macos"
    : navigator.userAgent.includes("Mac");

  useEffect(() => {
    if (open) {
      setCustomFnoxPath(preferences.customFnoxPath ?? "");
      setBusyAction(null);
      setErr(null);
      setCheckReport(null);
      setCliMsg(null);
      setTestResult(null);
    }
  }, [open, preferences]);

  const ageProvider = providers.find((p) => p.providerType === "age");
  const keychainProvider = providers.find((p) => p.providerType === "keychain");
  const externalProviders = providers.filter(
    (p) =>
      p.providerType !== "age" &&
      p.providerType !== "keychain" &&
      p.providerType !== "plain",
  );

  const runAction = async (actionKey: string, task: () => Promise<void>) => {
    setBusyAction(actionKey);
    setErr(null);
    try {
      await task();
    } catch (error) {
      setErr(formatError(error));
    } finally {
      setBusyAction(null);
    }
  };

  const handleTestProvider = async (name: string) => {
    await runAction(`test:${name}`, async () => {
      const res = await api.testProvider(scope, profile, name);
      setTestResult(res);
    });
  };

  const handleCheckScope = async () => {
    setChecking(true);
    setErr(null);
    try {
      const report = await api.runCheck(scope, profile);
      setCheckReport(report);
    } catch (error) {
      setErr(formatError(error));
    } finally {
      setChecking(false);
    }
  };

  const pathChanged =
    customFnoxPath.trim() !== (preferences.customFnoxPath ?? "");

  const handleSaveCustomPath = async () => {
    await runAction("save-path", async () => {
      const nextCustomPath = customFnoxPath.trim() ? customFnoxPath.trim() : null;
      await onSavePreferences({
        ...preferences,
        customFnoxPath: nextCustomPath,
      });
    });
  };

  return (
    <Modal open={open} title="设置" onClose={onClose} maxWidthClass="max-w-lg">
      <div className="space-y-5">
        <section className="space-y-2.5">
          <h3 className="text-xs font-medium text-slate-700">加密通道</h3>

          <div className="space-y-2">
            {/* Built-in age card */}
            <div className="rounded-xl border border-slate-200 bg-white p-3 text-xs">
              <div className="flex items-center justify-between gap-3">
                <div className="flex min-w-0 items-center gap-2.5">
                  <FileKey2 className="h-4 w-4 shrink-0 text-emerald-600" aria-hidden="true" />
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="font-medium text-slate-900">本地加密文件</span>
                      {ageProvider?.isDefault && (
                        <span className="rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 ring-1 ring-emerald-200/80">
                          默认
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 text-[11px] text-slate-500">
                      密文存配置文件，无系统弹窗
                    </div>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  {ageProvider ? (
                    <>
                      {!ageProvider.isDefault && (
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={() =>
                            void runAction("default:age", () =>
                              onSetDefaultProvider(
                                ageProvider.sourcePath,
                                profile,
                                ageProvider.name,
                              ),
                            )
                          }
                          className="rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50"
                        >
                          设为默认
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => void handleTestProvider(ageProvider.name)}
                        className="rounded-md px-2 py-1 text-[11px] text-slate-600 hover:bg-slate-100 disabled:opacity-50"
                      >
                        测试
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() =>
                        void runAction("enable:age", () =>
                          onEnableBuiltinProvider("age", false, false),
                        )
                      }
                      className="rounded-md border border-emerald-200 bg-emerald-50 px-2.5 py-1 text-[11px] font-medium text-emerald-700 hover:bg-emerald-100 disabled:opacity-50"
                    >
                      {busyAction === "enable:age" ? "启用中..." : "启用"}
                    </button>
                  )}
                </div>
              </div>
            </div>

            {/* Built-in keychain card */}
            <div className="rounded-xl border border-slate-200 bg-white p-3 text-xs">
              <div className="flex items-center justify-between gap-3">
                <div className="flex min-w-0 items-center gap-2.5">
                  <KeyRound className="h-4 w-4 shrink-0 text-sky-600" aria-hidden="true" />
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="font-medium text-slate-900">
                        {isWindows ? "Windows 凭据管理器" : "系统钥匙串"}
                      </span>
                      {keychainProvider?.isDefault && (
                        <span className="rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 ring-1 ring-emerald-200/80">
                          默认
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 text-[11px] text-slate-500">
                      {isWindows ? "Windows 凭据管理器托管" : "系统钥匙串托管"}
                    </div>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  {keychainProvider ? (
                    <>
                      {!keychainProvider.isDefault && (
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={() =>
                            void runAction("default:keychain", () =>
                              onSetDefaultProvider(
                                keychainProvider.sourcePath,
                                profile,
                                keychainProvider.name,
                              ),
                            )
                          }
                          className="rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50"
                        >
                          设为默认
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => void handleTestProvider(keychainProvider.name)}
                        className="rounded-md px-2 py-1 text-[11px] text-slate-600 hover:bg-slate-100 disabled:opacity-50"
                      >
                        测试
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() =>
                        void runAction("enable:keychain", () =>
                          onEnableBuiltinProvider("keychain", isMac, false),
                        )
                      }
                      className="rounded-md border border-sky-200 bg-sky-50 px-2.5 py-1 text-[11px] font-medium text-sky-700 hover:bg-sky-100 disabled:opacity-50"
                    >
                      {busyAction === "enable:keychain" ? "启用中..." : "启用"}
                    </button>
                  )}
                </div>
              </div>

              {keychainProvider && isMac && (
                <label className="mt-2.5 inline-flex cursor-pointer items-center gap-1.5 border-t border-slate-100 pt-2 text-[11px] text-slate-700">
                  <input
                    type="checkbox"
                    disabled={busyAction !== null}
                    checked={keychainProvider.touchId}
                    onChange={(e) => {
                      const checked = e.target.checked;
                      void runAction("toggle:touchid", () =>
                        onEnableBuiltinProvider("keychain", checked, false),
                      );
                    }}
                  />
                  <Fingerprint className="h-3.5 w-3.5 text-sky-600" aria-hidden="true" />
                  Touch ID 验证
                </label>
              )}
            </div>
          </div>

          {externalProviders.length > 0 && (
            <div className="space-y-1.5 pt-1">
              <div className="text-[11px] font-medium text-slate-600">外部通道</div>
              <div className="space-y-1">
                {externalProviders.map((p) => (
                  <div
                    key={`${p.sourcePath}-${p.name}`}
                    className="flex items-center justify-between gap-2 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs"
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <span className="truncate font-mono text-slate-900">{p.name}</span>
                      <span className="shrink-0 text-[11px] text-slate-500">
                        ({p.providerType})
                      </span>
                      {p.isDefault && (
                        <span className="shrink-0 rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 ring-1 ring-emerald-200/80">
                          默认
                        </span>
                      )}
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      {!p.isDefault && (
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={() =>
                            void runAction(`default:${p.name}`, () =>
                              onSetDefaultProvider(p.sourcePath, profile, p.name),
                            )
                          }
                          className="rounded-md border border-slate-200 px-2 py-0.5 text-[11px] font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50"
                        >
                          设为默认
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => void handleTestProvider(p.name)}
                        className="rounded-md px-2 py-0.5 text-[11px] text-slate-600 hover:bg-slate-100 disabled:opacity-50"
                      >
                        测试
                      </button>
                      {!p.isDefault && (
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          aria-label={`移除通道 ${p.name}`}
                          onClick={() =>
                            void runAction(`delete:${p.name}`, async () => {
                              await api.deleteProvider(p.sourcePath, profile, p.name);
                              await onRefresh();
                            })
                          }
                          className="rounded p-1 text-slate-400 hover:text-rose-600 disabled:opacity-50"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {testResult && (
            <div
              role="status"
              className={`rounded-lg border px-3 py-2 font-mono text-[11px] ${
                testResult.success
                  ? "border-emerald-200 bg-emerald-50 text-emerald-800"
                  : "border-rose-200 bg-rose-50 text-rose-700"
              }`}
            >
              {testResult.name}: {testResult.success ? "正常" : testResult.message}
            </div>
          )}
        </section>

        <section className="space-y-2.5">
          <h3 className="text-xs font-medium text-slate-700">应用更新</h3>
          <div className="rounded-xl border border-slate-200 bg-white p-3 text-xs">
            <div className="flex items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2.5">
                {updater.status === "checking" ||
                updater.status === "downloading" ||
                updater.status === "installing" ? (
                  <RefreshCw className="h-4 w-4 shrink-0 animate-spin text-emerald-600" aria-hidden="true" />
                ) : (
                  <Download className="h-4 w-4 shrink-0 text-emerald-600" aria-hidden="true" />
                )}
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="font-mono font-medium text-slate-900">
                      fnox UI v{systemStatus?.appVersion ?? "0.4.2"}
                    </span>
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                      {systemStatus?.bundledFnoxPath ? "完整版" : "轻量版"}
                    </span>
                  </div>
                  <div
                    className={`mt-0.5 text-[11px] ${
                      updater.status === "error"
                        ? "text-rose-600"
                        : updater.status === "available"
                          ? "text-emerald-700"
                          : "text-slate-500"
                    }`}
                  >
                    {updater.status === "checking"
                      ? "正在检查更新..."
                      : updater.status === "up-to-date"
                        ? "已是最新版本"
                        : updater.status === "available"
                          ? `发现新版本 v${updater.availableVersion}`
                          : updater.status === "downloading"
                            ? `正在下载 v${updater.availableVersion}${updater.progress !== null ? ` (${updater.progress}%)` : "..."}`
                            : updater.status === "installing"
                              ? `正在安装 v${updater.availableVersion} 并重启...`
                              : updater.status === "error"
                                ? `检查或更新失败: ${updater.error ?? "未知错误"}`
                                : "自动更新会在启动时静默检查"}
                  </div>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-1.5">
                {updater.availableVersion &&
                (updater.status === "available" ||
                  updater.status === "downloading" ||
                  updater.status === "installing" ||
                  updater.status === "error") ? (
                  <button
                    type="button"
                    disabled={
                      updater.status === "downloading" || updater.status === "installing"
                    }
                    onClick={() => void updater.installUpdate()}
                    className="rounded-md bg-emerald-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
                  >
                    {updater.status === "downloading"
                      ? "下载中..."
                      : updater.status === "installing"
                        ? "安装中..."
                        : updater.status === "error"
                          ? "重试更新"
                          : "立即更新"}
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={updater.status === "checking"}
                    onClick={() => void updater.checkForUpdate({ silent: false })}
                    className="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50"
                  >
                    {updater.status === "checking" ? "检查中..." : "检查更新"}
                  </button>
                )}
              </div>
            </div>

            {updater.status === "downloading" && updater.progress !== null && (
              <div className="mt-2.5 h-1.5 w-full overflow-hidden rounded-full bg-slate-100">
                <div
                  className="h-full bg-emerald-600 transition-all"
                  style={{ width: `${updater.progress}%` }}
                />
              </div>
            )}
          </div>
        </section>

        <details className="rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs">
          <summary className="cursor-pointer select-none font-medium text-slate-700 hover:text-slate-900">
            高级设置
          </summary>

          <div className="mt-3 space-y-3 border-t border-slate-200 pt-3">
            <div className="space-y-1 text-[11px] text-slate-600">
              <div className="flex justify-between gap-2">
                <span>应用版本:</span>
                <span className="font-mono text-slate-900">
                  v{systemStatus?.appVersion ?? "0.4.2"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span>fnox 引擎:</span>
                <span className="font-mono text-slate-900">
                  {systemStatus?.fnoxVersion ?? "未检测到"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span>路径:</span>
                <span className="truncate font-mono text-slate-800">
                  {systemStatus?.fnoxPath ?? "—"}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span>全局配置目录:</span>
                <span className="truncate font-mono text-slate-800">
                  {systemStatus?.globalConfigDir ?? "—"}
                </span>
              </div>
            </div>

            <div>
              <label htmlFor="custom-fnox-path" className="block text-[11px] font-medium text-slate-700">
                自定义 fnox 路径（留空自动探测）
              </label>
              <div className="mt-1 flex items-center gap-2">
                <input
                  id="custom-fnox-path"
                  type="text"
                  value={customFnoxPath}
                  onChange={(e) => setCustomFnoxPath(e.target.value)}
                  placeholder={
                    isWindows
                      ? "C:\\Users\\<用户名>\\.cargo\\bin\\fnox.exe"
                      : "/opt/homebrew/bin/fnox"
                  }
                  autoCorrect="off"
                  autoCapitalize="none"
                  spellCheck={false}
                  className="min-w-0 flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-xs text-slate-900 placeholder:text-slate-400"
                />
                <button
                  type="button"
                  disabled={!pathChanged || busyAction !== null}
                  onClick={() => void handleSaveCustomPath()}
                  className="shrink-0 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                >
                  保存
                </button>
              </div>
            </div>

            {systemStatus?.bundledFnoxPath && onInstallBundledCli && (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] text-slate-600">命令行 CLI</span>
                  <div className="flex items-center gap-2">
                    {systemStatus.cliInPath && (
                      <span className="rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 ring-1 ring-emerald-200/80">
                        已就绪
                      </span>
                    )}
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() =>
                        void runAction("install-cli", async () => {
                          const msg = await onInstallBundledCli();
                          setCliMsg(msg);
                        })
                      }
                      className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] text-slate-700 hover:bg-slate-50 disabled:opacity-50"
                    >
                      {busyAction === "install-cli"
                        ? "安装中..."
                        : systemStatus.cliInPath
                          ? "重新安装"
                          : "安装到命令行"}
                    </button>
                  </div>
                </div>
                {cliMsg && (
                  <div className="text-[11px] text-emerald-700">{cliMsg}</div>
                )}
              </div>
            )}

            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-slate-600">配置检查</span>
              <button
                type="button"
                disabled={checking}
                onClick={() => void handleCheckScope()}
                className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] text-slate-700 hover:bg-slate-50"
              >
                <Stethoscope className="h-3 w-3 text-emerald-600" aria-hidden="true" />
                {checking ? "检查中..." : "检查配置"}
              </button>
            </div>

            {checkReport && (
              <div
                role="status"
                className={`rounded-lg border p-2 text-[11px] ${
                  checkReport.healthy
                    ? "border-emerald-200 bg-emerald-50 text-emerald-800"
                    : "border-amber-200 bg-amber-50 text-amber-800"
                }`}
              >
                <div className="flex items-center gap-1.5 font-medium">
                  <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  {checkReport.summary}
                </div>
                {checkReport.details && (
                  <pre className="mt-1 whitespace-pre-wrap font-mono text-[10px] opacity-85">
                    {checkReport.details}
                  </pre>
                )}
              </div>
            )}
          </div>
        </details>

        {err && (
          <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-2.5 text-xs text-rose-700">
            {err}
          </div>
        )}

        <div className="flex items-center justify-between pt-1">
          <span className="font-mono text-[11px] text-slate-400">
            fnox UI v{systemStatus?.appVersion ?? "0.4.2"}
          </span>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg bg-slate-900 px-4 py-1.5 text-xs font-medium text-white hover:bg-slate-800"
          >
            完成
          </button>
        </div>
      </div>
    </Modal>
  );
}
