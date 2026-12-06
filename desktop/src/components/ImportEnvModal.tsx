import { useEffect, useState, type FormEvent } from "react";
import { FileUp } from "lucide-react";
import { api } from "../api";
import type {
  DotenvPreviewItem,
  ImportDotenvRequest,
  ProviderInfo,
  ScopeTarget,
  TargetConfigFile,
} from "../types";
import { Modal } from "./Modal";

interface ImportEnvModalProps {
  open: boolean;
  onClose: () => void;
  scope: ScopeTarget;
  profile: string;
  providers: ProviderInfo[];
  onImport: (req: ImportDotenvRequest) => Promise<void>;
}

export function ImportEnvModal({
  open,
  onClose,
  scope,
  profile,
  providers,
  onImport,
}: ImportEnvModalProps) {
  const [dotenvContent, setDotenvContent] = useState("");
  const [provider, setProvider] = useState("");
  const [targetFile, setTargetFile] = useState<TargetConfigFile>(
    scope.kind === "global" ? "global" : "project_main",
  );
  const [preview, setPreview] = useState<DotenvPreviewItem[]>([]);
  const [dragging, setDragging] = useState(false);
  const [importing, setImporting] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setDotenvContent("");
      setPreview([]);
      setErr(null);
      setTargetFile(scope.kind === "global" ? "global" : "project_main");
      const defProv = providers.find((p) => p.isDefault)?.name ?? providers[0]?.name ?? "";
      setProvider(defProv);
    } else {
      // Clear sensitive dotenv buffer when closed
      setDotenvContent("");
      setPreview([]);
    }
  }, [open, scope, providers]);

  const handlePreview = async (content: string) => {
    setDotenvContent(content);
    setErr(null);
    if (!content.trim()) {
      setPreview([]);
      return;
    }
    try {
      const items = await api.previewDotenv(scope, profile, content);
      setPreview(items);
    } catch (error) {
      setErr(String(error));
    }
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
      });
      setDotenvContent("");
      setPreview([]);
      onClose();
    } catch (error) {
      setErr(String(error));
    } finally {
      setImporting(false);
    }
  };

  return (
    <Modal open={open} title="导入 .env" onClose={onClose} maxWidthClass="max-w-xl">
      <form onSubmit={handleSubmit} className="space-y-4">
        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <label htmlFor="dotenv-textarea" className="text-xs font-medium text-slate-700">
              选择 .env 文件或粘贴内容（导入后自动加密并清空明文缓冲）
            </label>
            <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-50">
              <FileUp className="h-3.5 w-3.5" aria-hidden="true" />
              选择文件
              <input
                type="file"
                className="sr-only"
                onChange={async (e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  const text = await file.text();
                  await handlePreview(text);
                }}
              />
            </label>
          </div>
          <textarea
            id="dotenv-textarea"
            rows={5}
            value={dotenvContent}
            onChange={(e) => void handlePreview(e.target.value)}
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
              await handlePreview(text);
            }}
            placeholder={"OPENAI_API_KEY=sk-...\nGITHUB_TOKEN=ghp_..."}
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            className={`w-full rounded-lg border p-3 font-mono text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600 ${
              dragging
                ? "border-emerald-500 bg-emerald-50/40"
                : "border-slate-300 bg-white"
            }`}
          />
          <p className="mt-1 text-[11px] text-slate-400">
            {navigator.userAgent.includes("Mac")
              ? "支持直接拖入 .env 文件；macOS 选择框中按 ⌘ + Shift + . 可显示隐藏文件"
              : "支持直接拖入 .env 文件"}
          </p>
        </div>

        {preview.length > 0 && (
          <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
            <div className="mb-2 text-xs font-medium text-slate-700">
              识别到 {preview.length} 个键名（已隐藏值）
            </div>
            <div className="flex max-h-32 flex-wrap gap-1.5 overflow-y-auto">
              {preview.map((item) => (
                <span
                  key={item.key}
                  className={`rounded px-2 py-0.5 font-mono text-[11px] ${
                    item.alreadyExists
                      ? "bg-amber-50 text-amber-800 ring-1 ring-amber-200"
                      : "bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200"
                  }`}
                >
                  {item.key}
                  {item.alreadyExists ? " (覆盖)" : ""}
                </span>
              ))}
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
                  <option value="global">通用配置</option>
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
                存储通道
              </label>
              <select
                id="import-provider"
                value={provider}
                onChange={(e) => setProvider(e.target.value)}
                className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-800"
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
            disabled={importing || preview.length === 0}
            className="rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50"
          >
            {importing ? "导入中..." : `加密导入 ${preview.length} 项`}
          </button>
        </div>
      </form>
    </Modal>
  );
}
