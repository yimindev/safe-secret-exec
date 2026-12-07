import { useEffect, useState, type FormEvent } from "react";
import { RefreshCw, ScrollText, Search } from "lucide-react";
import { api } from "../api";
import type { AuditConfig, AuditEntry, ScopeTarget } from "../types";

interface AuditViewProps {
  scope: ScopeTarget;
  onError: (msg: string) => void;
}

function formatLocalTime(ts: string): string {
  const date = new Date(ts);
  if (Number.isNaN(date.getTime())) return ts;
  return date.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function formatCommandLabel(cmd: string): { source: string; action: string; isAi: boolean } {
  if (cmd === "mcp") return { source: "AI (MCP)", action: "盲执行", isAi: true };
  if (cmd === "exec") return { source: "命令行", action: "注入执行", isAi: false };
  if (cmd === "get") return { source: "桌面/命令行", action: "单条查看", isAi: false };
  if (cmd === "check") return { source: "命令行", action: "校验", isAi: false };
  return { source: "命令行", action: cmd, isAi: false };
}

export function AuditView({ scope, onError }: AuditViewProps) {
  const [config, setConfig] = useState<AuditConfig | null>(null);
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [loading, setLoading] = useState(false);

  const [secretFilter, setSecretFilter] = useState("");
  const [commandFilter, setCommandFilter] = useState("");
  const [toggling, setToggling] = useState(false);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [cfg, logs] = await Promise.all([
        api.getAuditConfig(),
        api.queryAuditLogs({
          scope,
          secret: secretFilter.trim() || null,
          command: commandFilter.trim() || null,
          provider: null,
          limit: 100,
        }),
      ]);
      setConfig(cfg);
      setEntries(logs);
    } catch (error) {
      onError(String(error));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadAll();
  }, [scope]);

  const handleToggleAudit = async (enabled: boolean) => {
    setToggling(true);
    try {
      const updated = await api.saveAuditConfig(enabled, config?.customPath ?? null);
      setConfig(updated);
      await loadAll();
    } catch (error) {
      onError(String(error));
    } finally {
      setToggling(false);
    }
  };

  const handleFilterSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await loadAll();
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4">
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-slate-50/70 px-4 py-3">
        <div>
          <div className="text-xs font-semibold text-slate-900">访问日志开关</div>
          <div className="mt-0.5 text-[11px] text-slate-500">
            记录密钥何时被终端命令、AI 或桌面端读取（仅记录元数据，不含明文）
          </div>
        </div>
        <label className="inline-flex items-center gap-2 text-xs text-slate-700">
          <input
            type="checkbox"
            disabled={toggling || !config}
            checked={config?.enabled ?? false}
            onChange={(e) => void handleToggleAudit(e.target.checked)}
          />
          {config?.enabled ? "已开启" : "已关闭"}
        </label>
      </div>

      <search className="shrink-0">
        <form onSubmit={handleFilterSubmit} className="flex flex-wrap items-center gap-2.5">
          <div className="relative flex-1 min-w-[180px]">
            <label htmlFor="audit-secret-filter" className="sr-only">
              按密钥名称筛选
            </label>
            <Search
              className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400"
              aria-hidden="true"
            />
            <input
              id="audit-secret-filter"
              type="search"
              value={secretFilter}
              onChange={(e) => setSecretFilter(e.target.value)}
              placeholder="按密钥名称精确筛选..."
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              className="w-full rounded-lg border border-slate-200 bg-white py-2 pl-9 pr-3 text-xs text-slate-900 placeholder:text-slate-400"
            />
          </div>

          <select
            aria-label="按来源筛选"
            value={commandFilter}
            onChange={(e) => setCommandFilter(e.target.value)}
            className="rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs text-slate-800"
          >
            <option value="">全部来源</option>
            <option value="mcp">AI (MCP)</option>
            <option value="exec">命令行执行</option>
            <option value="get">单条查看</option>
          </select>

          <button
            type="submit"
            disabled={loading}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
            刷新
          </button>
        </form>
      </search>

      {entries.length === 0 ? (
        <div className="shrink-0 rounded-xl border border-dashed border-slate-200 bg-slate-50/60 p-10 text-center">
          <ScrollText className="mx-auto h-8 w-8 text-slate-300" aria-hidden="true" />
          <div className="mt-2.5 text-sm font-medium text-slate-700">暂无访问记录</div>
          <p className="mt-1 text-xs text-slate-500">
            在「查看/复制」密钥或通过 <code className="font-mono">fnox exec</code> /{" "}
            <code className="font-mono">fnox mcp</code> 执行命令后会记录在此。
          </p>
        </div>
      ) : (
        <div className="flex min-h-0 flex-initial flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs">
          <div
            tabIndex={0}
            role="region"
            aria-label="密钥访问记录"
            className="min-h-0 flex-1 overflow-auto overscroll-none"
          >
            <table className="w-full border-separate border-spacing-0 text-left text-xs">
              <caption className="sr-only">密钥访问记录</caption>
              <thead className="sticky top-0 z-10">
                <tr className="text-[11px] font-medium text-slate-500">
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    时间
                  </th>
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    密钥名称
                  </th>
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    来源
                  </th>
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    动作
                  </th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry, idx) => {
                  const info = formatCommandLabel(entry.command);
                  return (
                    <tr
                      key={`${entry.ts}-${entry.secret}-${idx}`}
                      className="group hover:bg-slate-50/80"
                    >
                      <td className="whitespace-nowrap border-b border-slate-100 px-3.5 py-2.5 font-mono text-[11px] text-slate-500 group-last:border-b-0">
                        {formatLocalTime(entry.ts)}
                      </td>
                      <td className="border-b border-slate-100 px-3.5 py-2.5 font-mono font-medium text-slate-900 group-last:border-b-0">
                        {entry.secret}
                      </td>
                      <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                        <span
                          className={`rounded px-2 py-0.5 text-[11px] font-medium ${
                            info.isAi
                              ? "bg-sky-50 text-sky-700 ring-1 ring-sky-200"
                              : "bg-slate-100 text-slate-700"
                          }`}
                        >
                          {info.source}
                        </span>
                      </td>
                      <td className="border-b border-slate-100 px-3.5 py-2.5 text-slate-600 group-last:border-b-0">
                        {info.action}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
