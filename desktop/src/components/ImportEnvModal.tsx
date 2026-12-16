import { useEffect, useId, useMemo, useState, type FormEvent } from "react";
import { FileUp } from "lucide-react";
import type {
  DotenvPreviewItem,
  ImportDotenvRequest,
  ProviderInfo,
  ScopeTarget,
  TargetConfigFile,
} from "../types";
import { SECRET_NAME_RE, formatError, stripBom } from "../validation";
import { Modal } from "./Modal";

interface ImportEnvModalProps {
  open: boolean;
  onClose: () => void;
  scope: ScopeTarget;
  profile: string;
  providers: ProviderInfo[];
  existingKeys: string[];
  onImport: (req: ImportDotenvRequest) => Promise<void>;
}

function parseDotenvPreview(
  content: string,
  existingKeySet: ReadonlySet<string>,
): { items: DotenvPreviewItem[]; invalidKeys: string[] } {
  const items: DotenvPreviewItem[] = [];
  const invalidKeys: string[] = [];
  const seen = new Set<string>();
  const seenInvalid = new Set<string>();
  for (const rawLine of stripBom(content).split(/\r?\n/)) {
    let line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    line = line.replace(/^export[ \t]+/, "");
    const eqIdx = line.indexOf("=");
    if (eqIdx === -1) continue;
    const key = line.slice(0, eqIdx).trim();
    if (!key) continue;
    if (!SECRET_NAME_RE.test(key)) {
      if (!seenInvalid.has(key)) {
        seenInvalid.add(key);
        invalidKeys.push(key);
      }
      continue;
    }
    if (!seen.has(key)) {
      seen.add(key);
      items.push({
        key,
        alreadyExists: existingKeySet.has(key),
      });
    }
  }
  return { items, invalidKeys };
}

export function ImportEnvModal({
  open,
  onClose,
  scope,
  profile,
  providers,
  existingKeys,
  onImport,
}: ImportEnvModalProps) {
  const [dotenvContent, setDotenvContent] = useState("");
  const [provider, setProvider] = useState("");
  const [targetFile, setTargetFile] = useState<TargetConfigFile>(
    scope.kind === "global" ? "global" : "project_main",
  );
  const [plainKeySet, setPlainKeySet] = useState<Set<string>>(() => new Set());
  const [dragging, setDragging] = useState(false);
  const [importing, setImporting] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const encryptProviders = providers.filter((p) => p.providerType !== "plain");
  const formId = useId();
  const existingKeySet = useMemo(() => new Set(existingKeys), [existingKeys]);
  const { items: preview, invalidKeys } = useMemo(
    () =>
      dotenvContent.trim()
        ? parseDotenvPreview(dotenvContent, existingKeySet)
        : { items: [], invalidKeys: [] },
    [dotenvContent, existingKeySet],
  );

  useEffect(() => {
    if (open) {
      setDotenvContent("");
      setPlainKeySet(new Set());
      setErr(null);
      setTargetFile(scope.kind === "global" ? "global" : "project_main");
      const encList = providers.filter((p) => p.providerType !== "plain");
      const defProv = encList.find((p) => p.isDefault)?.name ?? encList[0]?.name ?? "";
      setProvider(defProv);
    } else {
      // Clear sensitive dotenv buffer when closed
      setDotenvContent("");
      setPlainKeySet(new Set());
    }
  }, [open, scope, providers]);

  const handleContentChange = (content: string) => {
    setDotenvContent(content);
    setErr(null);
    if (!content.trim()) {
      setPlainKeySet(new Set());
    }
  };

  const plainKeys = preview.filter((i) => plainKeySet.has(i.key)).map((i) => i.key);
  const plainCount = plainKeys.length;
  const secretCount = preview.length - plainCount;

  const handleSetAllEncrypted = () => {
    setPlainKeySet(new Set());
  };

  const handleSetAllPlain = () => {
    setPlainKeySet(new Set(preview.map((i) => i.key)));
  };

  const setItemPlain = (key: string, plain: boolean) => {
    setPlainKeySet((prev) => {
      const next = new Set(prev);
      if (plain) {
        next.add(key);
      } else {
        next.delete(key);
      }
      return next;
    });
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setImporting(true);
    setErr(null);
    try {
      await onImport({
        scope,
        targetFile,
        profile,
        provider: provider || null,
        dotenvContent,
        plainKeys,
      });
      setDotenvContent("");
      setPlainKeySet(new Set());
      onClose();
    } catch (error) {
      setErr(formatError(error));
    } finally {
      setImporting(false);
    }
  };

  const submitLabel = importing ? "导入中..." : `导入 ${preview.length} 项`;
  const modalFooter = (
    <div className="flex justify-end gap-2">
      <button
        type="button"
        onClick={onClose}
        className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50"
      >
        取消
      </button>
      <button
        type="submit"
        form={formId}
        disabled={importing || preview.length === 0 || invalidKeys.length > 0}
        className="rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
      >
        {submitLabel}
      </button>
    </div>
  );

  return (
    <Modal
      open={open}
      title="导入 .env"
      onClose={onClose}
      footer={modalFooter}
      maxWidthClass="max-w-xl"
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4">
        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <label htmlFor="dotenv-textarea" className="text-xs font-medium text-slate-700">
              粘贴或拖入 .env 内容
            </label>
            <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50">
              <FileUp className="h-3.5 w-3.5" aria-hidden="true" />
              选择文件
              <input
                type="file"
                className="sr-only"
                onChange={async (e) => {
                  const inputEl = e.currentTarget;
                  const file = inputEl.files?.[0];
                  inputEl.value = "";
                  if (!file) return;
                  const text = await file.text();
                  handleContentChange(text);
                }}
              />
            </label>
          </div>
          <textarea
            id="dotenv-textarea"
            rows={5}
            value={dotenvContent}
            onChange={(e) => handleContentChange(e.target.value)}
            onDragOver={(e) => {
              e.preventDefault();
              setDragging(true);
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={async (e) => {
              e.preventDefault();
              setDragging(false);
              const file = e.dataTransfer.files?.[0];
              if (!file) return;
              const text = await file.text();
              handleContentChange(text);
            }}
            placeholder={"OPENAI_BASE_URL=https://api.openai.com/v1\nOPENAI_API_KEY=sk-..."}
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            className={`w-full rounded-lg border p-3 font-mono text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600 ${
              dragging
                ? "border-emerald-500 bg-emerald-50/40"
                : "border-slate-300 bg-white"
            }`}
          />
          {navigator.userAgent.includes("Mac") && (
            <p className="mt-1 text-[11px] text-slate-400">
              macOS 选择框按 ⌘⇧. 显示隐藏文件
            </p>
          )}
        </div>

        {invalidKeys.length > 0 && (
          <div
            role="alert"
            className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700"
          >
            <div className="font-medium">以下变量名不符合 fnox 规范，请修改后再导入：</div>
            <div className="mt-1 break-all font-mono text-[11px]">{invalidKeys.join("、")}</div>
            <div className="mt-1 text-[11px] opacity-90">
              仅支持英文字母、数字和下划线，且必须以字母或下划线开头
            </div>
          </div>
        )}

        {preview.length > 0 && (
          <div className="space-y-2 rounded-lg border border-slate-200 bg-slate-50 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-medium text-slate-700">
                <span>识别到 {preview.length} 项</span>
                <span className="rounded bg-emerald-100/80 px-1.5 py-0.5 text-[10px] text-emerald-800">
                  {secretCount} 加密
                </span>
                <span className="rounded bg-sky-100/80 px-1.5 py-0.5 text-[10px] text-sky-800">
                  {plainCount} 明文
                </span>
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={handleSetAllEncrypted}
                  className="rounded border border-slate-200 bg-white px-2 py-0.5 text-[11px] text-slate-600 hover:bg-slate-100"
                >
                  全部加密
                </button>
                <button
                  type="button"
                  onClick={handleSetAllPlain}
                  className="rounded border border-slate-200 bg-white px-2 py-0.5 text-[11px] text-slate-600 hover:bg-slate-100"
                >
                  全部明文
                </button>
              </div>
            </div>

            <div className="max-h-52 divide-y divide-slate-100 overflow-y-auto rounded-lg border border-slate-200 bg-white">
              {preview.map((item) => {
                const isPlain = plainKeySet.has(item.key);
                return (
                  <div
                    key={item.key}
                    className="flex items-center justify-between gap-2 px-3 py-1.5"
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <span
                        title={item.key}
                        className="truncate font-mono text-xs text-slate-800"
                      >
                        {item.key}
                      </span>
                      {item.alreadyExists && (
                        <span className="shrink-0 rounded bg-amber-50 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 ring-1 ring-amber-200">
                          覆盖
                        </span>
                      )}
                    </div>

                    <div
                      role="group"
                      aria-label={`${item.key} 存储类型`}
                      className="inline-flex shrink-0 overflow-hidden rounded-md border border-slate-200 bg-slate-50 p-0.5 text-[11px]"
                    >
                      <button
                        type="button"
                        aria-pressed={!isPlain}
                        onClick={() => setItemPlain(item.key, false)}
                        className={`rounded px-2 py-0.5 font-medium transition-colors ${
                          !isPlain
                            ? "bg-emerald-600 text-white shadow-2xs"
                            : "text-slate-600 hover:text-slate-900"
                        }`}
                      >
                        加密
                      </button>
                      <button
                        type="button"
                        aria-pressed={isPlain}
                        onClick={() => setItemPlain(item.key, true)}
                        className={`rounded px-2 py-0.5 font-medium transition-colors ${
                          isPlain
                            ? "bg-sky-600 text-white shadow-2xs"
                            : "text-slate-600 hover:text-slate-900"
                        }`}
                      >
                        明文
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        <details className="rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs">
          <summary className="cursor-pointer select-none font-medium text-slate-600 hover:text-slate-900">
            高级选项
          </summary>
          <div className="mt-3 grid grid-cols-2 gap-3 border-t border-slate-200 pt-3">
            <div>
              <label htmlFor="import-target" className="block text-[11px] text-slate-600">
                写入位置
              </label>
              <select
                id="import-target"
                disabled={scope.kind === "global"}
                value={targetFile}
                onChange={(e) => setTargetFile(e.target.value as TargetConfigFile)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-[11px] text-slate-800 disabled:bg-slate-100 disabled:opacity-70"
              >
                {scope.kind === "global" ? (
                  <option value="global">全局通用</option>
                ) : (
                  <>
                    <option value="project_main">项目 (fnox.toml)</option>
                    <option value="project_local">仅本机 (fnox.local.toml)</option>
                  </>
                )}
              </select>
            </div>

            <div>
              <label htmlFor="import-provider" className="block text-[11px] text-slate-600">
                加密存储通道
              </label>
              <select
                id="import-provider"
                value={provider}
                onChange={(e) => setProvider(e.target.value)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-800"
              >
                {encryptProviders.length === 0 ? (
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
