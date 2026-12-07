import { useEffect, useState, type FormEvent } from "react";
import { Eye, EyeOff } from "lucide-react";
import type {
  ProviderInfo,
  ScopeTarget,
  SecretMetadata,
  SetSecretRequest,
  TargetConfigFile,
} from "../types";
import { Modal } from "./Modal";

interface SecretModalProps {
  open: boolean;
  onClose: () => void;
  scope: ScopeTarget;
  profile: string;
  providers: ProviderInfo[];
  editingSecret: SecretMetadata | null;
  overrideSecret?: SecretMetadata | null;
  onSaveValue: (req: SetSecretRequest) => Promise<void>;
  onUpdateMeta: (
    sourcePath: string,
    profile: string,
    key: string,
    description: string | null,
    ifMissing: string | null,
    url: string | null,
  ) => Promise<void>;
}

export function SecretModal({
  open,
  onClose,
  scope,
  profile,
  providers,
  editingSecret,
  overrideSecret = null,
  onSaveValue,
  onUpdateMeta,
}: SecretModalProps) {
  const isOverride = Boolean(overrideSecret);
  const isEdit = Boolean(editingSecret) && !isOverride;
  const activeSecret = overrideSecret ?? editingSecret;
  const defaultTarget: TargetConfigFile =
    scope.kind === "global"
      ? "global"
      : isOverride
        ? "project_main"
        : editingSecret?.sourceKind === "local"
          ? "project_local"
          : "project_main";

  const [key, setKey] = useState("");
  const [value, setValue] = useState("");
  const [showVal, setShowVal] = useState(false);
  const [description, setDescription] = useState("");

  // Advanced options (collapsed by default)
  const [targetFile, setTargetFile] = useState<TargetConfigFile>(defaultTarget);
  const [provider, setProvider] = useState("");
  const [ifMissing, setIfMissing] = useState("error");

  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      const defProv = providers.find((p) => p.isDefault)?.name ?? providers[0]?.name ?? "";
      setKey(activeSecret?.key ?? "");
      setValue("");
      setShowVal(false);
      setDescription(activeSecret?.description ?? "");
      setTargetFile(
        scope.kind === "global"
          ? "global"
          : isOverride
            ? "project_main"
            : editingSecret?.sourceKind === "local"
              ? "project_local"
              : "project_main",
      );
      setProvider(activeSecret?.provider ?? defProv);
      setIfMissing(activeSecret?.ifMissing ?? "error");
      setErr(null);
    } else {
      // Wipe ephemeral in-memory secret input immediately when closed
      setValue("");
      setShowVal(false);
    }
  }, [open, editingSecret, overrideSecret, activeSecret, isOverride, scope, providers]);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setErr(null);
    try {
      const cleanedKey = key.trim();
      if (!cleanedKey) {
        throw new Error("请输入密钥名称。");
      }

      if (isEdit && !value && editingSecret) {
        await onUpdateMeta(
          editingSecret.sourcePath,
          profile,
          cleanedKey,
          description.trim() || null,
          ifMissing || null,
          editingSecret.url,
        );
      } else {
        if (!value) {
          throw new Error("请输入密钥值。");
        }
        await onSaveValue({
          scope,
          targetFile,
          profile,
          key: cleanedKey,
          value,
          provider: provider || null,
          description: description.trim() || null,
          ifMissing: ifMissing || null,
          url: activeSecret?.url ?? null,
          defaultValue: null,
        });
      }

      setValue("");
      onClose();
    } catch (error) {
      setErr(String(error));
    } finally {
      setSaving(false);
    }
  };

  const modalTitle = isOverride
    ? `在项目中覆盖：${overrideSecret?.key}`
    : isEdit
      ? `编辑密钥：${editingSecret?.key}`
      : "添加密钥";

  return (
    <Modal open={open} title={modalTitle} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        {isOverride && (
          <div className="rounded-lg border border-sky-200 bg-sky-50/80 px-3 py-2 text-[11px] leading-relaxed text-sky-800">
            此密钥当前继承自通用配置。保存后将在本项目的{" "}
            <code className="font-mono">fnox.toml</code>（或{" "}
            <code className="font-mono">fnox.local.toml</code>
            ）中创建独立值，不影响通用配置及其他项目。
          </div>
        )}

        <div>
          <label htmlFor="secret-key" className="block text-xs font-medium text-slate-700">
            名称 <span className="text-rose-500">*</span>
          </label>
          <input
            id="secret-key"
            type="text"
            required
            disabled={isEdit || isOverride}
            autoFocus={!isEdit && !isOverride}
            value={key}
            onChange={(e) => setKey(e.target.value)}
            placeholder="例如 OPENAI_API_KEY 或 GITHUB_TOKEN"
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            className="mt-1.5 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 font-mono text-xs text-slate-900 placeholder:text-slate-400 disabled:bg-slate-100 disabled:text-slate-500 focus-visible:outline-2 focus-visible:outline-emerald-600"
          />
        </div>

        <div>
          <label htmlFor="secret-value" className="block text-xs font-medium text-slate-700">
            值 {!isEdit && <span className="text-rose-500">*</span>}
          </label>
          <div className="relative mt-1.5">
            <input
              id="secret-value"
              type={showVal ? "text" : "password"}
              autoFocus={isEdit || isOverride}
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={
                isOverride
                  ? "输入此项目专用的新密钥值"
                  : isEdit
                    ? "留空则保持原值不变，仅更新备注"
                    : "输入或粘贴密钥值"
              }
              className="w-full rounded-lg border border-slate-300 bg-white py-2 pl-3 pr-9 font-mono text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
            />
            <button
              type="button"
              aria-pressed={showVal}
              aria-label={showVal ? "隐藏输入" : "显示输入"}
              onClick={() => setShowVal((v) => !v)}
              className="absolute right-2 top-1/2 -translate-y-1/2 rounded p-1 text-slate-400 hover:text-slate-700"
            >
              {showVal ? (
                <EyeOff className="h-3.5 w-3.5" aria-hidden="true" />
              ) : (
                <Eye className="h-3.5 w-3.5" aria-hidden="true" />
              )}
            </button>
          </div>
        </div>

        <div>
          <label htmlFor="secret-desc" className="block text-xs font-medium text-slate-700">
            备注（可选）
          </label>
          <input
            id="secret-desc"
            type="text"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="简短说明用途，方便自己与 AI 识别"
            className="mt-1.5 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
          />
        </div>

        <details className="rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs">
          <summary className="cursor-pointer select-none font-medium text-slate-600 hover:text-slate-900">
            高级选项
          </summary>

          <div className="mt-3 grid grid-cols-1 gap-3 border-t border-slate-200 pt-3 sm:grid-cols-3">
            <div>
              <label htmlFor="secret-target" className="block text-[11px] text-slate-600">
                写入位置
              </label>
              <select
                id="secret-target"
                disabled={scope.kind === "global" || (isEdit && !value)}
                value={targetFile}
                onChange={(e) => setTargetFile(e.target.value as TargetConfigFile)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-[11px] text-slate-800 disabled:bg-slate-100 disabled:opacity-70"
              >
                {scope.kind === "global" ? (
                  <option value="global">通用配置</option>
                ) : isOverride ? (
                  <>
                    <option value="project_main">项目 (fnox.toml)</option>
                    <option value="project_local">仅本机 (fnox.local.toml)</option>
                  </>
                ) : (
                  <>
                    <option value="project_main">项目 (fnox.toml)</option>
                    <option value="project_local">仅本机 (fnox.local.toml)</option>
                    <option value="global">通用配置</option>
                  </>
                )}
              </select>
            </div>

            <div>
              <label htmlFor="secret-provider" className="block text-[11px] text-slate-600">
                存储通道
              </label>
              <select
                id="secret-provider"
                disabled={isEdit && !value}
                value={provider}
                onChange={(e) => setProvider(e.target.value)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 font-mono text-[11px] text-slate-800 disabled:bg-slate-100 disabled:opacity-70"
              >
                {providers.length === 0 ? (
                  <option value="">跟随默认</option>
                ) : (
                  providers.map((p) => (
                    <option key={p.name} value={p.name}>
                      {p.name} ({p.providerType})
                    </option>
                  ))
                )}
              </select>
            </div>

            <div>
              <label htmlFor="secret-if-missing" className="block text-[11px] text-slate-600">
                缺失策略
              </label>
              <select
                id="secret-if-missing"
                value={ifMissing}
                onChange={(e) => setIfMissing(e.target.value)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-[11px] text-slate-800"
              >
                <option value="error">报错 (error)</option>
                <option value="warn">警告 (warn)</option>
                <option value="ignore">忽略 (ignore)</option>
              </select>
            </div>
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
            {saving
              ? "保存中..."
              : isOverride
                ? "保存项目覆盖"
                : isEdit
                  ? "保存修改"
                  : "保存密钥"}
          </button>
        </div>
      </form>
    </Modal>
  );
}
