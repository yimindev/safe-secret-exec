import { useEffect, useState, type FormEvent } from "react";
import { CheckCircle2, FileKey2, Fingerprint, KeyRound, Stethoscope, Trash2 } from "lucide-react";
import { api } from "../api";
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
  onSavePreferences: (next: AppPreferences) => Promise<void>;
  onSwitchStorage: (mode: "age" | "keychain", touchId: boolean) => Promise<void>;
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
  onSavePreferences,
  onSwitchStorage,
  onRefresh,
}: SettingsModalProps) {
  const [storageMode, setStorageMode] = useState<"age" | "keychain">("age");
  const [touchId, setTouchId] = useState(true);
  const [customFnoxPath, setCustomFnoxPath] = useState("");
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const isWindows = systemStatus?.platform === "windows";
  const [checking, setChecking] = useState(false);
  const [checkReport, setCheckReport] = useState<CheckReport | null>(null);
  const [testMsg, setTestMsg] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setStorageMode(systemStatus?.defaultStorageMode === "keychain" ? "keychain" : "age");
      setTouchId(systemStatus?.keychainTouchId ?? true);
      setCustomFnoxPath(preferences.customFnoxPath ?? "");
      setErr(null);
      setCheckReport(null);
      setTestMsg(null);
    }
  }, [open, preferences, systemStatus]);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setErr(null);
    try {
      const nextCustomPath = customFnoxPath.trim() ? customFnoxPath.trim() : null;
      if (nextCustomPath !== preferences.customFnoxPath) {
        await onSavePreferences({
          ...preferences,
          customFnoxPath: nextCustomPath,
        });
      }

      const currentMode = systemStatus?.defaultStorageMode;
      const currentTid = systemStatus?.keychainTouchId ?? false;
      if (
        storageMode !== currentMode ||
        (storageMode === "keychain" && touchId !== currentTid)
      ) {
        await onSwitchStorage(storageMode, storageMode === "keychain" ? touchId : false);
      }
      onClose();
    } catch (error) {
      setErr(String(error));
    } finally {
      setSaving(false);
    }
  };

  const handleCheckScope = async () => {
    setChecking(true);
    setErr(null);
    try {
      const report = await api.runCheck(scope, profile);
      setCheckReport(report);
    } catch (error) {
      setErr(String(error));
    } finally {
      setChecking(false);
    }
  };

  return (
    <Modal open={open} title="设置" onClose={onClose} maxWidthClass="max-w-lg">
      <form onSubmit={handleSubmit} className="space-y-5">
        <fieldset className="space-y-2.5">
          <legend className="text-xs font-medium text-slate-700">默认存储方式</legend>
          <div className="grid gap-2.5">
            <label
              className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 text-xs transition-colors ${
                storageMode === "age"
                  ? "border-emerald-500 bg-emerald-50/70 text-slate-900"
                  : "border-slate-200 bg-white text-slate-600 hover:border-slate-300"
              }`}
            >
              <input
                type="radio"
                name="storage-mode"
                checked={storageMode === "age"}
                onChange={() => setStorageMode("age")}
                className="mt-0.5"
              />
              <FileKey2 className="mt-0.5 h-4 w-4 shrink-0 text-emerald-600" aria-hidden="true" />
              <div>
                <div className="font-medium text-slate-900">本地加密文件（推荐）</div>
                <div className="mt-0.5 text-[11px] text-slate-500">
                  零外部依赖、无系统授权弹窗；密文写入配置文件，私钥本地妥善保存。
                </div>
              </div>
            </label>

            <label
              className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 text-xs transition-colors ${
                storageMode === "keychain"
                  ? "border-emerald-500 bg-emerald-50/70 text-slate-900"
                  : "border-slate-200 bg-white text-slate-600 hover:border-slate-300"
              }`}
            >
              <input
                type="radio"
                name="storage-mode"
                checked={storageMode === "keychain"}
                onChange={() => setStorageMode("keychain")}
                className="mt-0.5"
              />
              <KeyRound className="mt-0.5 h-4 w-4 shrink-0 text-sky-600" aria-hidden="true" />
              <div className="flex-1">
                <div className="font-medium text-slate-900">
                  {isWindows ? "Windows 凭据管理器" : "系统钥匙串"}
                </div>
                <div className="mt-0.5 text-[11px] text-slate-500">
                  {isWindows
                    ? "由 Windows 凭据管理器加密托管，仅在查看或复制单条密钥时按需读取。"
                    : "由系统钥匙串加密托管，仅在查看或复制单条密钥时按需读取。"}
                </div>
                {storageMode === "keychain" && systemStatus?.platform === "macos" && (
                  <label className="mt-2 inline-flex items-center gap-1.5 text-[11px] text-slate-700">
                    <input
                      type="checkbox"
                      checked={touchId}
                      onChange={(e) => setTouchId(e.target.checked)}
                    />
                    <Fingerprint className="h-3.5 w-3.5 text-sky-600" aria-hidden="true" />
                    查看时使用 Touch ID 验证
                  </label>
                )}
              </div>
            </label>
          </div>
        </fieldset>

        <details className="rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs">
          <summary className="cursor-pointer select-none font-medium text-slate-700 hover:text-slate-900">
            高级设置
          </summary>

          <div className="mt-3 space-y-3 border-t border-slate-200 pt-3">
            <div className="space-y-1 text-[11px] text-slate-600">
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
                自定义 fnox 可执行文件路径（留空则自动探测）
              </label>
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
                className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-xs text-slate-900 placeholder:text-slate-400"
              />
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-slate-600">当前空间配置体检</span>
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

            {providers.length > 0 && (
              <div className="space-y-1.5">
                <div className="text-[11px] font-medium text-slate-600">已检测到的存储通道</div>
                <div className="space-y-1">
                  {providers.map((p) => (
                    <div
                      key={`${p.sourcePath}-${p.name}`}
                      className="flex items-center justify-between rounded border border-slate-200 bg-white px-2.5 py-1.5 text-[11px]"
                    >
                      <div className="min-w-0">
                        <span className="font-mono text-slate-900">{p.name}</span>
                        <span className="ml-1.5 text-slate-500">({p.providerType})</span>
                        {p.isDefault && (
                          <span className="ml-1.5 text-emerald-700">默认</span>
                        )}
                      </div>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={async () => {
                            const res = await api.testProvider(scope, profile, p.name);
                            setTestMsg(`${res.name}: ${res.success ? "正常" : res.message}`);
                          }}
                          className="rounded px-1.5 py-0.5 text-[10px] text-slate-600 hover:bg-slate-100"
                        >
                          测试
                        </button>
                        {!p.isDefault && (
                          <button
                            type="button"
                            aria-label={`移除存储通道 ${p.name}`}
                            onClick={async () => {
                              await api.deleteProvider(p.sourcePath, profile, p.name);
                              await onRefresh();
                            }}
                            className="rounded p-1 text-slate-400 hover:text-rose-600"
                          >
                            <Trash2 className="h-3 w-3" aria-hidden="true" />
                          </button>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
                {testMsg && <div className="font-mono text-[10px] text-slate-500">{testMsg}</div>}
              </div>
            )}
          </div>
        </details>

        {err && (
          <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-2.5 text-xs text-rose-700">
            {err}
          </div>
        )}

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50"
          >
            取消
          </button>
          <button
            type="submit"
            disabled={saving}
            className="rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
          >
            {saving ? "保存中..." : "保存设置"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
