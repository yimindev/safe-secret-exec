import { useEffect, useId, useState } from "react";
import {
  ArrowUpRight,
  Check,
  ChevronRight,
  Copy,
  Eye,
  EyeOff,
  FileUp,
  Globe,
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
  loading?: boolean;
  onRefresh: () => Promise<void>;
  onNavigateGlobal: () => void;
  onError: (msg: string) => void;
}

interface SecretsTableProps {
  items: SecretMetadata[];
  ariaLabel: string;
  isProjectScope: boolean;
  isInheritedSection?: boolean;
  revealed: Record<string, string>;
  busyKey: string | null;
  copiedKey: string | null;
  onRevealToggle: (secret: SecretMetadata) => void;
  onCopy: (secret: SecretMetadata) => void;
  onEdit?: (secret: SecretMetadata) => void;
  onDelete?: (secret: SecretMetadata) => void;
  onOverride?: (secret: SecretMetadata) => void;
}

function SecretsTable({
  items,
  ariaLabel,
  isProjectScope,
  isInheritedSection = false,
  revealed,
  busyKey,
  copiedKey,
  onRevealToggle,
  onCopy,
  onEdit,
  onDelete,
  onOverride,
}: SecretsTableProps) {
  return (
    <table className="w-full table-fixed border-separate border-spacing-0 text-left text-xs">
      <caption className="sr-only">{ariaLabel}</caption>
      <colgroup>
        <col className="w-[30%]" />
        <col className="w-[28%]" />
        <col className="w-[22%]" />
        <col className="w-[172px]" />
      </colgroup>
      <thead className="sticky top-0 z-10">
        <tr className="text-[11px] font-medium text-slate-500">
          <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
            名称
          </th>
          <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
            值
          </th>
          <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
            备注
          </th>
          <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5 text-right">
            操作
          </th>
        </tr>
      </thead>
      <tbody>
        {items.map((s) => {
          const value = revealed[s.key];
          const isRevealed = value !== undefined;
          const isBusy = busyKey === s.key;
          const isCopied = copiedKey === s.key;
          const isLocalOnly = isProjectScope && s.sourceKind === "local";
          const inheritedBadge =
            s.sourceKind === "global" ? "全局" : s.sourceKind === "inherited" ? "上级" : null;

          return (
            <tr key={`${s.sourcePath}-${s.key}`} className="group align-top hover:bg-slate-50/80">
              <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                <div className="flex items-start gap-1.5">
                  <span
                    title={s.key}
                    className={`min-w-0 max-h-16 overflow-y-auto break-all font-mono font-medium leading-relaxed select-all ${
                      isInheritedSection ? "text-slate-700" : "text-slate-900"
                    }`}
                  >
                    {s.key}
                  </span>
                  {isLocalOnly && (
                    <span className="mt-0.5 shrink-0 rounded bg-amber-50 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 ring-1 ring-amber-200/80">
                      仅本机
                    </span>
                  )}
                  {isInheritedSection && inheritedBadge && (
                    <span className="mt-0.5 shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                      {inheritedBadge}
                    </span>
                  )}
                  {s.isPlain && (
                    <span className="mt-0.5 shrink-0 rounded bg-sky-50 px-1.5 py-0.5 text-[10px] font-medium text-sky-700 ring-1 ring-sky-200/80">
                      明文
                    </span>
                  )}
                </div>
              </td>
              <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                {s.isPlain && s.plainValue !== null ? (
                  <code className="block max-h-28 overflow-y-auto break-all whitespace-pre-wrap rounded bg-slate-50 px-2 py-1 font-mono text-[11px] leading-relaxed text-slate-800 select-all">
                    {s.plainValue}
                  </code>
                ) : isRevealed ? (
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
              <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                <span className="line-clamp-2 break-words text-slate-600">
                  {s.description ?? <span className="text-slate-300">—</span>}
                </span>
              </td>
              <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                <div className="flex items-center justify-end gap-0.5 whitespace-nowrap">
                  {!s.isPlain && (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => onRevealToggle(s)}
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
                  )}
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => onCopy(s)}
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
                  {isInheritedSection ? (
                    onOverride && (
                      <button
                        type="button"
                        onClick={() => onOverride(s)}
                        aria-label={`在项目中覆盖 ${s.key}`}
                        title="在当前项目中创建同名覆盖值，不影响全局"
                        className="rounded-md px-1.5 py-1 text-[11px] font-medium text-sky-700 hover:bg-sky-50"
                      >
                        覆盖
                      </button>
                    )
                  ) : (
                    <>
                      {onEdit && (
                        <button
                          type="button"
                          onClick={() => onEdit(s)}
                          aria-label={`编辑 ${s.key}`}
                          className="rounded-md p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
                        >
                          <Pencil className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      )}
                      {onDelete && (
                        <button
                          type="button"
                          onClick={() => onDelete(s)}
                          aria-label={`删除 ${s.key}`}
                          className="rounded-md p-1 text-slate-500 hover:bg-rose-50 hover:text-rose-600"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </button>
                      )}
                    </>
                  )}
                </div>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function SecretsView({
  scope,
  profile,
  secrets,
  providers,
  loading = false,
  onRefresh,
  onNavigateGlobal,
  onError,
}: SecretsViewProps) {
  const [query, setQuery] = useState("");
  const [revealed, setRevealed] = useState<Record<string, string>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const [secretModalOpen, setSecretModalOpen] = useState(false);
  const [editingSecret, setEditingSecret] = useState<SecretMetadata | null>(null);
  const [overrideSecret, setOverrideSecret] = useState<SecretMetadata | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<SecretMetadata | null>(null);
  const [inheritedExpanded, setInheritedExpanded] = useState(false);

  const inheritedPanelId = useId();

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
    setInheritedExpanded(false);
    setOverrideSecret(null);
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
      const existing =
        secret.isPlain && secret.plainValue !== null
          ? secret.plainValue
          : revealed[secret.key];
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

  const isProjectScope = scope.kind === "project";
  const projectSecrets = isProjectScope
    ? secrets.filter((s) => s.sourceKind !== "global" && s.sourceKind !== "inherited")
    : secrets;
  const inheritedSecrets = isProjectScope
    ? secrets.filter((s) => s.sourceKind === "global" || s.sourceKind === "inherited")
    : [];

  const q = query.trim().toLowerCase();
  const matchesQuery = (s: SecretMetadata) =>
    !q ||
    s.key.toLowerCase().includes(q) ||
    (s.description ?? "").toLowerCase().includes(q) ||
    (s.isPlain && (s.plainValue ?? "").toLowerCase().includes(q));

  const filteredProject = projectSecrets.filter(matchesQuery);
  const filteredInherited = inheritedSecrets.filter(matchesQuery);

  const hasQuery = q.length > 0;
  const hasInheritedSearchHit = hasQuery && filteredInherited.length > 0;
  const isInheritedOpen = inheritedExpanded || hasInheritedSearchHit;
  const hasNonGlobalInherited = inheritedSecrets.some((s) => s.sourceKind !== "global");
  const inheritedTitle = hasNonGlobalInherited ? "继承的条目（含全局）" : "继承自全局";

  const showInheritedDrawer =
    isProjectScope && inheritedSecrets.length > 0 && (!hasQuery || filteredInherited.length > 0);
  const fewProject = filteredProject.length <= 4;
  const fewInherited = filteredInherited.length <= 4;
  const capInheritedHeight = isInheritedOpen && !fewInherited && filteredProject.length > 4;

  const inheritedSectionClass = !isInheritedOpen || fewInherited
    ? "shrink-0"
    : capInheritedHeight
      ? "min-h-[140px] max-h-[45%] flex-initial"
      : "min-h-0 flex-initial";

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-3">
        <search className="relative flex-1 min-w-[220px] max-w-md">
          <label htmlFor="secrets-search" className="sr-only">
            搜索条目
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
            placeholder="搜索..."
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
              setOverrideSecret(null);
              setSecretModalOpen(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-emerald-700"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            新建
          </button>
        </div>
      </div>

      {loading ? (
        <div
          aria-busy="true"
          aria-label="加载中"
          className="shrink-0 overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs"
        >
          <div className="grid grid-cols-[30%_28%_22%_1fr] border-b border-slate-200 bg-slate-50 px-3.5 py-2.5 text-[11px] font-medium text-slate-400">
            <span>名称</span>
            <span>值</span>
            <span>备注</span>
            <span className="text-right">操作</span>
          </div>
          <div className="divide-y divide-slate-100">
            {[0, 1, 2].map((i) => (
              <div
                key={i}
                className="grid grid-cols-[30%_28%_22%_1fr] items-center gap-3 px-3.5 py-3 animate-pulse motion-reduce:animate-none"
              >
                <div className="h-3.5 w-2/3 rounded bg-slate-100" />
                <div className="h-3.5 w-1/2 rounded bg-slate-100" />
                <div className="h-3.5 w-3/4 rounded bg-slate-100" />
                <div className="ml-auto h-3.5 w-16 rounded bg-slate-100" />
              </div>
            ))}
          </div>
        </div>
      ) : filteredProject.length === 0 ? (
        isProjectScope && projectSecrets.length === 0 && !hasQuery ? (
          <div className="shrink-0 rounded-xl border border-dashed border-slate-200 bg-slate-50/60 p-10 text-center">
            <KeyRound className="mx-auto h-8 w-8 text-slate-300" aria-hidden="true" />
            <div className="mt-2.5 text-sm font-medium text-slate-700">暂无项目专属条目</div>
            <p className="mt-1 text-xs text-slate-500">
              点击右上角「新建」或「导入 .env」开始
            </p>
          </div>
        ) : isProjectScope && hasQuery && filteredInherited.length > 0 ? (
          <div className="shrink-0 rounded-xl border border-slate-200 bg-slate-50/70 px-4 py-3 text-xs text-slate-600">
            当前项目无匹配，下方全局匹配到 {filteredInherited.length} 项
          </div>
        ) : (
          <div className="shrink-0 rounded-xl border border-dashed border-slate-200 bg-slate-50/60 p-10 text-center">
            <KeyRound className="mx-auto h-8 w-8 text-slate-300" aria-hidden="true" />
            <div className="mt-2.5 text-sm font-medium text-slate-700">
              {secrets.length === 0 ? "暂无内容" : "无匹配结果"}
            </div>
            {secrets.length === 0 && (
              <p className="mt-1 text-xs text-slate-500">
                点击右上角「新建」或「导入 .env」开始
              </p>
            )}
          </div>
        )
      ) : (
        <div
          className={`flex flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs ${
            fewProject ? "shrink-0" : "min-h-[160px] flex-initial"
          }`}
        >
          <div
            tabIndex={0}
            role="region"
            aria-label={isProjectScope ? "项目专属条目列表" : "条目列表"}
            className="min-h-0 flex-1 overflow-auto overscroll-none"
          >
            <SecretsTable
              items={filteredProject}
              ariaLabel={isProjectScope ? "项目专属条目列表" : "条目列表"}
              isProjectScope={isProjectScope}
              revealed={revealed}
              busyKey={busyKey}
              copiedKey={copiedKey}
              onRevealToggle={(s) => void handleRevealToggle(s)}
              onCopy={(s) => void handleCopy(s)}
              onEdit={(s) => {
                setOverrideSecret(null);
                setEditingSecret(s);
                setSecretModalOpen(true);
              }}
              onDelete={(s) => setConfirmDelete(s)}
            />
          </div>
        </div>
      )}

      {!loading && showInheritedDrawer && (
        <section
          aria-label={inheritedTitle}
          className={`flex flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs ${inheritedSectionClass}`}
        >
          <div
            className={`flex shrink-0 items-center justify-between gap-2 bg-slate-50/90 px-3.5 py-2 ${
              isInheritedOpen ? "border-b border-slate-200" : ""
            }`}
          >
            <button
              type="button"
              aria-expanded={isInheritedOpen}
              aria-controls={inheritedPanelId}
              onClick={() => setInheritedExpanded((v) => !v)}
              className="flex min-w-0 flex-1 items-center gap-2 text-left text-xs font-medium text-slate-700 hover:text-slate-900 focus-visible:outline-2 focus-visible:outline-emerald-600"
            >
              <ChevronRight
                className={`h-3.5 w-3.5 shrink-0 text-slate-500 transition-transform motion-reduce:transition-none ${
                  isInheritedOpen ? "rotate-90" : ""
                }`}
                aria-hidden="true"
              />
              <Globe className="h-3.5 w-3.5 shrink-0 text-slate-400" aria-hidden="true" />
              <span className="shrink-0">{inheritedTitle}</span>
              <span className="shrink-0 rounded-full bg-slate-200/70 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                {hasQuery ? `${filteredInherited.length}/${inheritedSecrets.length}` : inheritedSecrets.length}
              </span>
            </button>

            <button
              type="button"
              onClick={onNavigateGlobal}
              className="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-emerald-700 hover:bg-emerald-50"
            >
              管理全局
              <ArrowUpRight className="h-3 w-3" aria-hidden="true" />
            </button>
          </div>

          {isInheritedOpen && (
            <div
              id={inheritedPanelId}
              tabIndex={0}
              role="region"
              aria-label={inheritedTitle}
              className="min-h-0 flex-1 overflow-auto overscroll-none"
            >
              <SecretsTable
                items={filteredInherited}
                ariaLabel={inheritedTitle}
                isProjectScope={isProjectScope}
                isInheritedSection
                revealed={revealed}
                busyKey={busyKey}
                copiedKey={copiedKey}
                onRevealToggle={(s) => void handleRevealToggle(s)}
                onCopy={(s) => void handleCopy(s)}
                onOverride={(s) => {
                  setEditingSecret(null);
                  setOverrideSecret(s);
                  setSecretModalOpen(true);
                }}
              />
            </div>
          )}
        </section>
      )}

      <SecretModal
        open={secretModalOpen}
        onClose={() => {
          setSecretModalOpen(false);
          setOverrideSecret(null);
        }}
        scope={scope}
        profile={profile}
        providers={providers}
        editingSecret={editingSecret}
        overrideSecret={overrideSecret}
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
        title={confirmDelete?.isPlain ? "确认移除明文变量？" : "确认移除密钥？"}
        onClose={() => setConfirmDelete(null)}
        maxWidthClass="max-w-md"
      >
        <div className="space-y-4">
          <p className="text-xs leading-relaxed text-slate-600">
            确定移除{" "}
            <code className="rounded bg-slate-100 px-1.5 py-0.5 font-mono font-semibold text-slate-900">
              {confirmDelete?.key}
            </code>{" "}
            吗？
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
