import { useEffect, useState } from "react";
import {
  Check,
  Copy,
  Eye,
  EyeOff,
  FileUp,
  KeyRound,
  Pencil,
  Plus,
  Search,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import type {
  ImportDotenvRequest,
  ProviderInfo,
  ScopeTarget,
  SecretMetadata,
  SetSecretRequest,
  TargetConfigFile,
} from "../types";
import { ImportEnvModal } from "./ImportEnvModal";
import { Modal } from "./Modal";
import { SecretModal } from "./SecretModal";

interface SecretsViewProps {
  scope: ScopeTarget;
  profile: string;
  secrets: SecretMetadata[];
  providers: ProviderInfo[];
  onRefresh: () => Promise<void>;
  onError: (msg: string) => void;
}

export function SecretsView({
  scope,
  profile,
  secrets,
  providers,
  onRefresh,
  onError,
}: SecretsViewProps) {
  const [query, setQuery] = useState("");
  const [revealed, setRevealed] = useState<Record<string, string>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const [secretModalOpen, setSecretModalOpen] = useState(false);
  const [editingSecret, setEditingSecret] = useState<SecretMetadata | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<SecretMetadata | null>(null);

  // Silent security hygiene: clear in-memory revealed values on blur, hidden tab, or scope/profile change.
  useEffect(() => {
    const clearAll = () => {
      setRevealed({});
    };
    const onVisChange = () => {
      if (document.hidden) clearAll();
    };
    window.addEventListener("blur", clearAll);
    document.addEventListener("visibilitychange", onVisChange);
    return () => {
      window.removeEventListener("blur", clearAll);
      document.removeEventListener("visibilitychange", onVisChange);
      clearAll();
    };
  }, []);

  useEffect(() => {
    setRevealed({});
    setCopiedKey(null);
  }, [scope, profile]);

  const handleRevealToggle = async (secret: SecretMetadata) => {
    if (revealed[secret.key] !== undefined) {
      setRevealed((prev) => {
        const next = { ...prev };
        delete next[secret.key];
        return next;
      });
      return;
    }
    setBusyKey(secret.key);
    try {
      const value = await api.revealSecret(scope, profile, secret.key);
      setRevealed((prev) => ({ ...prev, [secret.key]: value }));
    } catch (error) {
      onError(String(error));
    } finally {
      setBusyKey(null);
    }
  };

  const handleCopy = async (secret: SecretMetadata) => {
    setBusyKey(secret.key);
    try {
      const existing = revealed[secret.key];
      const val = existing ?? (await api.revealSecret(scope, profile, secret.key));
      await navigator.clipboard.writeText(val);
      setCopiedKey(secret.key);
      window.setTimeout(() => {
        setCopiedKey((curr) => (curr === secret.key ? null : curr));
      }, 1500);
    } catch (error) {
      onError(String(error));
    } finally {
      setBusyKey(null);
    }
  };

  const handleDelete = async (secret: SecretMetadata) => {
    const targetFile: TargetConfigFile =
      secret.sourceKind === "global"
        ? "global"
        : secret.sourceKind === "local"
          ? "project_local"
          : "project_main";
    try {
      await api.removeSecret(scope, targetFile, profile, secret.key);
      setConfirmDelete(null);
      await onRefresh();
    } catch (error) {
      onError(String(error));
    }
  };

  const filtered = secrets.filter((s) => {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      s.key.toLowerCase().includes(q) ||
      (s.description ?? "").toLowerCase().includes(q)
    );
  });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <search className="relative flex-1 min-w-[220px] max-w-md">
          <label htmlFor="secrets-search" className="sr-only">
            搜索密钥
          </label>
          <Search
            className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400"
            aria-hidden="true"
          />
          <input
            id="secrets-search"
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索名称或备注..."
            autoCorrect="off"
            autoCapitalize="none"
            spellCheck={false}
            className="w-full rounded-lg border border-slate-200 bg-white py-2 pl-9 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
          />
        </search>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setImportOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50"
          >
            <FileUp className="h-3.5 w-3.5 text-slate-500" aria-hidden="true" />
            导入 .env
          </button>
          <button
            type="button"
            onClick={() => {
              setEditingSecret(null);
              setSecretModalOpen(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-emerald-700"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            添加密钥
          </button>
        </div>
      </div>

      {filtered.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-200 bg-slate-50/60 p-10 text-center">
          <KeyRound className="mx-auto h-8 w-8 text-slate-300" aria-hidden="true" />
          <div className="mt-2.5 text-sm font-medium text-slate-700">
            {secrets.length === 0 ? "当前空间暂无密钥" : "没有匹配的密钥"}
          </div>
          <p className="mt-1 text-xs text-slate-500">
            点击右上角「添加密钥」或「导入 .env」即可开始，列表默认隐藏明文。
          </p>
        </div>
      ) : (
        <div className="overflow-x-auto overscroll-x-none rounded-xl border border-slate-200 bg-white shadow-xs">
          <table className="w-full table-fixed border-collapse text-left text-xs">
            <caption className="sr-only">密钥列表</caption>
            <colgroup>
              <col className="w-[30%]" />
              <col className="w-[28%]" />
              <col className="w-[22%]" />
              <col className="w-[164px]" />
            </colgroup>
            <thead>
              <tr className="border-b border-slate-200 bg-slate-50/80 text-[11px] font-medium text-slate-500">
                <th scope="col" className="px-3.5 py-2.5">名称</th>
                <th scope="col" className="px-3.5 py-2.5">值</th>
                <th scope="col" className="px-3.5 py-2.5">备注</th>
                <th scope="col" className="px-3.5 py-2.5 text-right">操作</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {filtered.map((s) => {
                const value = revealed[s.key];
                const isRevealed = value !== undefined;
                const isBusy = busyKey === s.key;
                const isCopied = copiedKey === s.key;
                const isInheritedGlobal = scope.kind === "project" && s.sourceKind === "global";
                return (
                  <tr key={`${s.sourcePath}-${s.key}`} className="align-top hover:bg-slate-50/80">
                    <td className="px-3.5 py-2.5">
                      <div className="flex items-start gap-1.5">
                        <span
                          title={s.key}
                          className="min-w-0 max-h-16 overflow-y-auto break-all font-mono font-medium leading-relaxed text-slate-900 select-all"
                        >
                          {s.key}
                        </span>
                        {isInheritedGlobal && (
                          <span className="mt-0.5 shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                            通用
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="px-3.5 py-2.5">
                      {isRevealed ? (
                        <code className="block max-h-28 overflow-y-auto break-all whitespace-pre-wrap rounded bg-slate-100 px-2 py-1 font-mono text-[11px] leading-relaxed text-slate-900 select-all">
                          {value}
                        </code>
                      ) : (
                        <span
                          aria-label="已隐藏"
                          className="font-mono tracking-widest text-slate-400 select-none"
                        >
                          ••••••••••••
                        </span>
                      )}
                    </td>
                    <td className="px-3.5 py-2.5">
                      <span className="line-clamp-2 break-words text-slate-600">
                        {s.description ?? <span className="text-slate-300">—</span>}
                      </span>
                    </td>
                    <td className="px-3.5 py-2.5">
                      <div className="flex items-center justify-end gap-0.5 whitespace-nowrap">
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => void handleRevealToggle(s)}
                          aria-label={isRevealed ? `隐藏 ${s.key}` : `查看 ${s.key}`}
                          className="inline-flex w-[50px] items-center justify-center gap-1 rounded-md py-1 text-[11px] text-slate-600 hover:bg-slate-100 hover:text-slate-900 disabled:opacity-50"
                        >
                          {isRevealed ? (
                            <>
                              <EyeOff className="h-3.5 w-3.5 text-emerald-600" aria-hidden="true" />
                              隐藏
                            </>
                          ) : (
                            <>
                              <Eye className="h-3.5 w-3.5" aria-hidden="true" />
                              查看
                            </>
                          )}
                        </button>
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => void handleCopy(s)}
                          aria-label={`复制 ${s.key}`}
                          className="inline-flex w-[56px] items-center justify-center gap-1 rounded-md py-1 text-[11px] text-slate-600 hover:bg-slate-100 hover:text-slate-900 disabled:opacity-50"
                        >
                          {isCopied ? (
                            <>
                              <Check className="h-3.5 w-3.5 text-emerald-600" aria-hidden="true" />
                              已复制
                            </>
                          ) : (
                            <>
                              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                              复制
                            </>
                          )}
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setEditingSecret(s);
                            setSecretModalOpen(true);
                          }}
                          aria-label={`编辑 ${s.key}`}
                          className="rounded-md p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
                        >
                          <Pencil className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDelete(s)}
                          aria-label={`删除 ${s.key}`}
                          className="rounded-md p-1 text-slate-500 hover:bg-rose-50 hover:text-rose-600"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      <SecretModal
        open={secretModalOpen}
        onClose={() => setSecretModalOpen(false)}
        scope={scope}
        profile={profile}
        providers={providers}
        editingSecret={editingSecret}
        onSaveValue={async (req: SetSecretRequest) => {
          await api.setSecret(req);
          await onRefresh();
        }}
        onUpdateMeta={async (sourcePath, prof, key, description, ifMissing, url) => {
          await api.updateSecretMeta({
            sourcePath,
            profile: prof,
            key,
            description,
            ifMissing,
            url,
          });
          await onRefresh();
        }}
      />

      <ImportEnvModal
        open={importOpen}
        onClose={() => setImportOpen(false)}
        scope={scope}
        profile={profile}
        providers={providers}
        onImport={async (req: ImportDotenvRequest) => {
          await api.importDotenv(req);
          await onRefresh();
        }}
      />

      <Modal
        open={Boolean(confirmDelete)}
        title="确认移除密钥？"
        onClose={() => setConfirmDelete(null)}
        maxWidthClass="max-w-md"
      >
        <div className="space-y-4">
          <p className="text-xs leading-relaxed text-slate-600">
            将从当前配置中移除{" "}
            <code className="rounded bg-slate-100 px-1.5 py-0.5 font-mono font-semibold text-slate-900">
              {confirmDelete?.key}
            </code>
            。
          </p>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              autoFocus
              onClick={() => setConfirmDelete(null)}
              className="rounded-lg border border-slate-200 px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-50"
            >
              取消
            </button>
            <button
              type="button"
              onClick={() => confirmDelete && void handleDelete(confirmDelete)}
              className="rounded-lg bg-rose-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-rose-700"
            >
              确认移除
            </button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
