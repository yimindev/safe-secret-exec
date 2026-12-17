import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { Eye, EyeOff, FileText, Lock, Plus, Trash2 } from "lucide-react";
import type {
  ProviderInfo,
  RenameSecretRequest,
  ScopeTarget,
  SecretAttribute,
  SecretMetadata,
  SetSecretRequest,
  TargetConfigFile,
} from "../types";
import { ATTRIBUTE_KEY_RE, formatError, validateSecretName } from "../validation";
import { Modal } from "./Modal";

const ATTRIBUTE_PRESETS = ["user", "email", "url", "ip"] as const;

interface SecretModalProps {
  open: boolean;
  onClose: () => void;
  scope: ScopeTarget;
  profile: string;
  providers: ProviderInfo[];
  editingSecret: SecretMetadata | null;
  overrideSecret?: SecretMetadata | null;
  existingKeys?: string[];
  sameFileKeys?: string[];
  onRename: (req: RenameSecretRequest) => Promise<void>;
  onSaveValue: (req: SetSecretRequest) => Promise<void>;
  onUpdateMeta: (
    sourcePath: string,
    profile: string,
    key: string,
    description: string | null,
    attributes: SecretAttribute[],
    ifMissing: string | null,
    url: string | null,
  ) => Promise<void>;
  onAfterSave: () => Promise<void>;
}

function attributesEqual(a: SecretAttribute[], b: SecretAttribute[]): boolean {
  return (
    a.length === b.length &&
    a.every((item, idx) => item.key === b[idx]?.key && item.value === b[idx]?.value)
  );
}

export function SecretModal({
  open,
  onClose,
  scope,
  profile,
  providers,
  editingSecret,
  overrideSecret = null,
  existingKeys = [],
  sameFileKeys = [],
  onRename,
  onSaveValue,
  onUpdateMeta,
  onAfterSave,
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

  const [entryKind, setEntryKind] = useState<"secret" | "plain">("secret");
  const [key, setKey] = useState("");
  const [currentKey, setCurrentKey] = useState("");
  const [renamedDuringSession, setRenamedDuringSession] = useState(false);
  const [value, setValue] = useState("");
  const [showVal, setShowVal] = useState(false);
  const [description, setDescription] = useState("");
  const [attributes, setAttributes] = useState<SecretAttribute[]>([]);

  // Advanced options (collapsed by default)
  const [targetFile, setTargetFile] = useState<TargetConfigFile>(defaultTarget);
  const [provider, setProvider] = useState("");
  const [ifMissing, setIfMissing] = useState("error");

  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [pendingFocusIndex, setPendingFocusIndex] = useState<{
    index: number;
    field: "key" | "value";
  } | null>(null);
  const attrKeyRefs = useRef<Array<HTMLInputElement | null>>([]);
  const attrValueRefs = useRef<Array<HTMLInputElement | null>>([]);
  const formId = useId();
  const keyStatusId = useId();

  const encryptProviders = providers.filter((p) => p.providerType !== "plain");
  const existingKeySet = useMemo(() => new Set(existingKeys), [existingKeys]);
  const sameFileKeySet = useMemo(() => new Set(sameFileKeys), [sameFileKeys]);

  const activeProviderType = useMemo(() => {
    if (!editingSecret || editingSecret.isPlain) return null;
    const matched = editingSecret.provider
      ? providers.find((p) => p.name === editingSecret.provider)
      : providers.find((p) => p.isDefault && p.providerType !== "plain") ??
        providers.find((p) => p.providerType !== "plain");
    return matched?.providerType ?? null;
  }, [editingSecret, providers]);

  useEffect(() => {
    if (open) {
      const initialKind: "secret" | "plain" = activeSecret?.isPlain ? "plain" : "secret";
      const encList = providers.filter((p) => p.providerType !== "plain");
      const defEncProv = encList.find((p) => p.isDefault)?.name ?? encList[0]?.name ?? "";
      setEntryKind(initialKind);
      setKey(activeSecret?.key ?? "");
      setCurrentKey(activeSecret?.key ?? "");
      setRenamedDuringSession(false);
      setValue(activeSecret?.isPlain && activeSecret.plainValue !== null ? activeSecret.plainValue : "");
      setShowVal(false);
      setDescription(activeSecret?.description ?? "");
      setAttributes(
        (activeSecret?.attributes ?? []).map((attr) => ({
          key: attr.key,
          value: attr.value,
        })),
      );
      setPendingFocusIndex(null);
      setTargetFile(
        scope.kind === "global"
          ? "global"
          : isOverride
            ? "project_main"
            : editingSecret?.sourceKind === "local"
              ? "project_local"
              : "project_main",
      );
      setProvider(
        activeSecret && !activeSecret.isPlain
          ? (activeSecret.provider ?? defEncProv)
          : defEncProv,
      );
      setIfMissing(activeSecret?.ifMissing ?? "error");
      setErr(null);
    } else {
      // Wipe ephemeral in-memory secret input immediately when closed
      setValue("");
      setCurrentKey("");
      setRenamedDuringSession(false);
      setShowVal(false);
      setAttributes([]);
      setPendingFocusIndex(null);
    }
  }, [open, editingSecret, overrideSecret, activeSecret, isOverride, scope, providers]);

  useEffect(() => {
    if (!pendingFocusIndex) return;
    const target =
      pendingFocusIndex.field === "key"
        ? attrKeyRefs.current[pendingFocusIndex.index]
        : attrValueRefs.current[pendingFocusIndex.index];
    target?.focus();
    setPendingFocusIndex(null);
  }, [attributes, pendingFocusIndex]);

  const handleAddAttributeRow = () => {
    const nextIndex = attributes.length;
    setAttributes((prev) => [...prev, { key: "", value: "" }]);
    setPendingFocusIndex({ index: nextIndex, field: "key" });
  };

  const handlePresetAttribute = (presetKey: string) => {
    const emptyKeyIdx = attributes.findIndex(
      (attr) => !attr.key.trim() && !attr.value.trim(),
    );
    if (emptyKeyIdx >= 0) {
      setAttributes((prev) =>
        prev.map((attr, idx) => (idx === emptyKeyIdx ? { ...attr, key: presetKey } : attr)),
      );
      setPendingFocusIndex({ index: emptyKeyIdx, field: "value" });
      return;
    }
    const nextIndex = attributes.length;
    setAttributes((prev) => [...prev, { key: presetKey, value: "" }]);
    setPendingFocusIndex({ index: nextIndex, field: "value" });
  };

  const handleUpdateAttribute = (index: number, field: "key" | "value", nextVal: string) => {
    setAttributes((prev) =>
      prev.map((attr, idx) => (idx === index ? { ...attr, [field]: nextVal } : attr)),
    );
  };

  const handleRemoveAttribute = (index: number) => {
    setAttributes((prev) => prev.filter((_, idx) => idx !== index));
  };

  const sanitizeAttributes = (): SecretAttribute[] => {
    const cleaned: SecretAttribute[] = [];
    for (const attr of attributes) {
      const k = attr.key.trim();
      const v = attr.value.trim();
      if (!k && !v) {
        continue;
      }
      if (!k || !v) {
        throw new Error("关联属性的键和值都需要填写。");
      }
      if (!ATTRIBUTE_KEY_RE.test(k)) {
        throw new Error(`属性名 '${k}' 格式无效，仅支持字母、数字、中文及 _ - .`);
      }
      cleaned.push({ key: k, value: v });
    }
    return cleaned;
  };

  const kindChanged =
    isEdit && Boolean(editingSecret) && (entryKind === "plain") !== Boolean(editingSecret?.isPlain);
  const isMetadataOnly =
    isEdit &&
    Boolean(editingSecret) &&
    !kindChanged &&
    ((entryKind === "secret" && !value) ||
      (entryKind === "plain" && value === (editingSecret?.plainValue ?? "")));
  const valueRequired = !isEdit || kindChanged || entryKind === "plain";
  const cleanedKey = key.trim();
  const keyChanged = isEdit && cleanedKey !== currentKey;
  const keyError =
    !isOverride && cleanedKey.length > 0 ? validateSecretName(cleanedKey) : null;
  const sameFileConflict =
    isEdit && keyChanged && !keyError && sameFileKeySet.has(cleanedKey);
  const otherFileCollisionNotice =
    isEdit &&
    keyChanged &&
    !keyError &&
    !sameFileConflict &&
    existingKeySet.has(cleanedKey);
  const keyExistsNotice =
    !isEdit &&
    !isOverride &&
    !keyError &&
    cleanedKey.length > 0 &&
    existingKeySet.has(cleanedKey);
  const showExternalProviderRenameHint =
    isEdit &&
    keyChanged &&
    !keyError &&
    !sameFileConflict &&
    activeProviderType !== null &&
    activeProviderType !== "age" &&
    activeProviderType !== "plain";

  const handleClose = () => {
    if (renamedDuringSession) {
      setRenamedDuringSession(false);
      void onAfterSave();
    }
    onClose();
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setErr(null);
    try {
      const nameError = validateSecretName(cleanedKey);
      if (nameError) {
        throw new Error(nameError);
      }
      if (sameFileConflict) {
        throw new Error("当前配置文件已存在同名条目，请更换名称");
      }
      const cleanedAttributes = sanitizeAttributes();
      if (!isMetadataOnly && !value.trim()) {
        throw new Error(
          entryKind === "plain"
            ? "请输入有效的变量值（不能仅为空白字符）。"
            : "请输入有效的密钥值（不能仅为空白字符）。",
        );
      }

      const metaChanged =
        isEdit && editingSecret
          ? description.trim() !== (editingSecret.description ?? "").trim() ||
            ifMissing !== (editingSecret.ifMissing ?? "error") ||
            !attributesEqual(cleanedAttributes, editingSecret.attributes)
          : false;

      if (keyChanged) {
        await onRename({
          scope,
          targetFile,
          profile,
          oldKey: currentKey,
          newKey: cleanedKey,
        });
        setCurrentKey(cleanedKey);
        setRenamedDuringSession(true);
      }

      if (isMetadataOnly && editingSecret) {
        if (!keyChanged || metaChanged) {
          await onUpdateMeta(
            editingSecret.sourcePath,
            profile,
            cleanedKey,
            description.trim() || null,
            cleanedAttributes,
            ifMissing || null,
            editingSecret.url,
          );
        }
      } else {
        await onSaveValue({
          scope,
          targetFile,
          profile,
          key: cleanedKey,
          value,
          provider: entryKind === "plain" ? null : provider || null,
          description: description.trim() || null,
          attributes: cleanedAttributes,
          ifMissing: ifMissing || null,
          url: activeSecret?.url ?? null,
          defaultValue: null,
          asPlain: entryKind === "plain",
        });
      }

      await onAfterSave();
      setValue("");
      setRenamedDuringSession(false);
      onClose();
    } catch (error) {
      setErr(formatError(error));
    } finally {
      setSaving(false);
    }
  };

  const modalTitle = isOverride
    ? `在项目中覆盖：${overrideSecret?.key}`
    : isEdit
      ? `${editingSecret?.isPlain ? "编辑明文" : "编辑密钥"}：${currentKey || editingSecret?.key}`
      : "新建条目";

  const availablePresets = ATTRIBUTE_PRESETS.filter(
    (preset) => !attributes.some((attr) => attr.key.trim().toLowerCase() === preset),
  );

  const hasKeyFeedback = Boolean(
    keyError ||
      sameFileConflict ||
      otherFileCollisionNotice ||
      keyExistsNotice ||
      showExternalProviderRenameHint,
  );
  const keyDescribedBy = !isOverride && hasKeyFeedback ? keyStatusId : undefined;

  const modalFooter = (
    <div className="flex justify-end gap-2">
      <button
        type="button"
        onClick={handleClose}
        className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50"
      >
        取消
      </button>
      <button
        type="submit"
        form={formId}
        disabled={saving || Boolean(keyError) || sameFileConflict}
        className="rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
      >
        {saving
          ? "保存中..."
          : isOverride
            ? "保存项目覆盖"
            : isEdit
              ? "保存修改"
              : entryKind === "plain"
                ? "保存明文"
                : "保存密钥"}
      </button>
    </div>
  );

  return (
    <Modal
      open={open}
      title={modalTitle}
      onClose={handleClose}
      footer={modalFooter}
      maxWidthClass="max-w-xl"
    >
      <form id={formId} onSubmit={handleSubmit} noValidate className="space-y-3">
        {isOverride && (
          <div className="rounded-lg border border-sky-200 bg-sky-50/80 px-3 py-2 text-[11px] leading-relaxed text-sky-800">
            仅覆盖当前项目，不影响全局。
          </div>
        )}

        <div className="grid grid-cols-2 gap-2" role="group" aria-label="存储类型">
          <button
            type="button"
            aria-pressed={entryKind === "secret"}
            onClick={() => setEntryKind("secret")}
            className={`flex items-start gap-2 rounded-lg border px-3 py-1.5 text-left transition-colors ${
              entryKind === "secret"
                ? "border-emerald-500 bg-emerald-50/70 text-emerald-900"
                : "border-slate-200 bg-white text-slate-600 hover:border-slate-300"
            }`}
          >
            <Lock
              className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                entryKind === "secret" ? "text-emerald-600" : "text-slate-400"
              }`}
              aria-hidden="true"
            />
            <div className="min-w-0">
              <div className="text-xs font-medium">加密密钥</div>
              <div className="mt-0.5 text-[10px] opacity-75">默认隐藏</div>
            </div>
          </button>

          <button
            type="button"
            aria-pressed={entryKind === "plain"}
            onClick={() => setEntryKind("plain")}
            className={`flex items-start gap-2 rounded-lg border px-3 py-1.5 text-left transition-colors ${
              entryKind === "plain"
                ? "border-sky-500 bg-sky-50/70 text-sky-900"
                : "border-slate-200 bg-white text-slate-600 hover:border-slate-300"
            }`}
          >
            <FileText
              className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                entryKind === "plain" ? "text-sky-600" : "text-slate-400"
              }`}
              aria-hidden="true"
            />
            <div className="min-w-0">
              <div className="text-xs font-medium">明文变量</div>
              <div className="mt-0.5 text-[10px] opacity-75">直接显示</div>
            </div>
          </button>
        </div>

        <div>
          <label htmlFor="secret-key" className="block text-xs font-medium text-slate-700">
            名称 <span className="text-rose-500">*</span>
          </label>
          <input
            id="secret-key"
            type="text"
            required
            disabled={isOverride}
            autoFocus={!isEdit && !isOverride}
            aria-invalid={Boolean(keyError || sameFileConflict)}
            aria-describedby={keyDescribedBy}
            value={key}
            onChange={(e) => {
              setKey(e.target.value);
              if (err) setErr(null);
            }}
            placeholder="输入名称（仅英文、数字、下划线，非数字开头）"
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            className={`mt-1 w-full rounded-lg border bg-white px-3 py-1.5 font-mono text-xs text-slate-900 placeholder:font-sans placeholder:text-slate-400 disabled:bg-slate-100 disabled:text-slate-500 ${
              keyError || sameFileConflict
                ? "border-rose-400 focus-visible:outline-2 focus-visible:outline-rose-600"
                : "border-slate-300 focus-visible:outline-2 focus-visible:outline-emerald-600"
            }`}
          />
          {!isOverride && hasKeyFeedback && (
            <div id={keyStatusId} className="mt-1 space-y-1">
              {keyError && (
                <p role="alert" className="text-[11px] text-rose-600">
                  {keyError}
                </p>
              )}
              {sameFileConflict && (
                <p role="alert" className="text-[11px] text-rose-600">
                  当前配置文件已存在同名条目，请更换名称
                </p>
              )}
              {otherFileCollisionNotice && (
                <p className="text-[11px] text-amber-600">
                  当前范围的其他配置文件中已存在同名条目，重命名后将按配置优先级生效
                </p>
              )}
              {keyExistsNotice && (
                <p className="text-[11px] text-amber-600">
                  当前范围已存在同名条目，保存将覆盖原有值
                </p>
              )}
              {showExternalProviderRenameHint && (
                <p className="text-[11px] text-slate-500">
                  重命名仅更新配置中的变量名，原存储后端中的条目引用保持不变。
                </p>
              )}
            </div>
          )}
        </div>

        <div>
          <label htmlFor="secret-value" className="block text-xs font-medium text-slate-700">
            值 {valueRequired && <span className="text-rose-500">*</span>}
          </label>
          <div className="relative mt-1">
            <input
              id="secret-value"
              type={entryKind === "plain" || showVal ? "text" : "password"}
              autoFocus={isEdit || isOverride}
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder={
                entryKind === "plain"
                  ? isEdit && !editingSecret?.isPlain
                    ? "请重新输入值"
                    : "输入值"
                  : isOverride
                    ? "输入覆盖值"
                    : isEdit
                      ? kindChanged
                        ? "确认或输入值"
                        : "留空保持原值"
                      : "输入值"
              }
              className={`w-full rounded-lg border border-slate-300 bg-white py-1.5 pl-3 font-mono text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600 ${
                entryKind === "plain" ? "pr-3" : "pr-9"
              }`}
            />
            {entryKind === "secret" && (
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
            )}
          </div>
        </div>

        <div>
          <label htmlFor="secret-desc" className="block text-xs font-medium text-slate-700">
            备注
          </label>
          <textarea
            id="secret-desc"
            rows={2}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="可选，简短说明用途"
            className="mt-1 w-full resize-y rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs leading-relaxed text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
          />
        </div>

        <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50/70 p-2.5">
          <div className="flex items-center justify-between gap-2">
            <div>
              <div className="text-xs font-medium text-slate-700">关联属性</div>
              <p className="text-[11px] text-slate-500">
                非敏感元信息（如账号、邮箱、网址、IP），随配置同步且 AI 可见
              </p>
            </div>
            <button
              type="button"
              onClick={handleAddAttributeRow}
              className="inline-flex shrink-0 items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50"
            >
              <Plus className="h-3 w-3" aria-hidden="true" />
              添加
            </button>
          </div>

          {availablePresets.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[10px] text-slate-400">快捷添加：</span>
              {availablePresets.map((preset) => (
                <button
                  key={preset}
                  type="button"
                  onClick={() => handlePresetAttribute(preset)}
                  className="rounded-md border border-slate-200 bg-white px-1.5 py-0.5 font-mono text-[10px] text-slate-600 hover:border-emerald-300 hover:bg-emerald-50 hover:text-emerald-700"
                >
                  + {preset}
                </button>
              ))}
            </div>
          )}

          {attributes.length > 0 && (
            <div className="space-y-1.5 pt-1">
              {attributes.map((attr, idx) => (
                <div key={idx} className="flex items-center gap-1.5">
                  <input
                    ref={(el) => {
                      attrKeyRefs.current[idx] = el;
                    }}
                    type="text"
                    aria-label={`属性 ${idx + 1} 键名`}
                    value={attr.key}
                    onChange={(e) => handleUpdateAttribute(idx, "key", e.target.value)}
                    placeholder="属性名，如 user"
                    autoComplete="off"
                    autoCorrect="off"
                    autoCapitalize="none"
                    spellCheck={false}
                    className="w-[34%] shrink-0 rounded-md border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
                  />
                  <input
                    ref={(el) => {
                      attrValueRefs.current[idx] = el;
                    }}
                    type="text"
                    aria-label={`属性 ${idx + 1} 值`}
                    value={attr.value}
                    onChange={(e) => handleUpdateAttribute(idx, "value", e.target.value)}
                    placeholder="属性值，如 admin / 10.0.0.1"
                    autoComplete="off"
                    autoCorrect="off"
                    autoCapitalize="none"
                    spellCheck={false}
                    className="min-w-0 flex-1 rounded-md border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
                  />
                  <button
                    type="button"
                    aria-label={`移除属性 ${idx + 1}`}
                    onClick={() => handleRemoveAttribute(idx)}
                    className="shrink-0 rounded-md p-1.5 text-slate-400 hover:bg-rose-50 hover:text-rose-600"
                  >
                    <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

        <details className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-xs">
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
                disabled={scope.kind === "global" || isEdit}
                value={targetFile}
                onChange={(e) => setTargetFile(e.target.value as TargetConfigFile)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 text-[11px] text-slate-800 disabled:bg-slate-100 disabled:opacity-70"
              >
                {scope.kind === "global" ? (
                  <option value="global">全局通用</option>
                ) : isOverride ? (
                  <>
                    <option value="project_main">项目 (fnox.toml)</option>
                    <option value="project_local">仅本机 (fnox.local.toml)</option>
                  </>
                ) : (
                  <>
                    <option value="project_main">项目 (fnox.toml)</option>
                    <option value="project_local">仅本机 (fnox.local.toml)</option>
                    <option value="global">全局通用</option>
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
                disabled={entryKind === "plain" || isMetadataOnly}
                value={entryKind === "plain" ? "" : provider}
                onChange={(e) => setProvider(e.target.value)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1.5 font-mono text-[11px] text-slate-800 disabled:bg-slate-100 disabled:opacity-70"
              >
                {entryKind === "plain" ? (
                  <option value="">plain (明文)</option>
                ) : encryptProviders.length === 0 ? (
                  <option value="">跟随默认</option>
                ) : (
                  encryptProviders.map((p) => (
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
      </form>
    </Modal>
  );
}
