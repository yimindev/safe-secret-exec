import { useEffect, useRef, useState } from "react";
import { ChevronDown, ScrollText, Search } from "lucide-react";
import { api } from "../api";
import type { AuditEntry, ScopeTarget } from "../types";

interface AuditViewProps {
  scope: ScopeTarget;
  refreshSeq: number;
  auditEnabled: boolean;
  onLoadingChange: (loading: boolean) => void;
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

function formatAuditDisplay(entry: AuditEntry): {
  source: string;
  action: string;
  badgeClass: string;
} {
  switch (entry.origin) {
    case "desktop":
      return {
        source: "桌面端",
        action: entry.desktopAction === "copy" ? "复制密钥" : "查看明文",
        badgeClass: "bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200/80",
      };
    case "mcp":
      return {
        source: "AI (MCP)",
        action: "MCP 盲执行",
        badgeClass: "bg-sky-50 text-sky-700 ring-1 ring-sky-200/80",
      };
    case "exec":
      return {
        source: "命令行 / Skill",
        action: "注入执行 (exec)",
        badgeClass: "bg-slate-100 text-slate-700",
      };
    case "cli_get":
      return {
        source: "命令行",
        action: "单条读取 (get)",
        badgeClass: "bg-amber-50 text-amber-700 ring-1 ring-amber-200/80",
      };
    case "legacy_get":
      return {
        source: "桌面/命令行",
        action: "单条查看",
        badgeClass: "bg-slate-100 text-slate-600",
      };
    default:
      return {
        source: "命令行",
        action: entry.command === "check" ? "连通性校验" : entry.command,
        badgeClass: "bg-slate-100 text-slate-600",
      };
  }
}

export function AuditView({
  scope,
  refreshSeq,
  auditEnabled,
  onLoadingChange,
  onError,
}: AuditViewProps) {
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [loading, setLoading] = useState(false);

  const [secretFilter, setSecretFilter] = useState("");
  const [debouncedSecret, setDebouncedSecret] = useState("");
  const [commandFilter, setCommandFilter] = useState("");
  const requestSeqRef = useRef(0);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedSecret(secretFilter.trim());
    }, 200);
    return () => window.clearTimeout(timer);
  }, [secretFilter]);

  useEffect(() => {
    const seq = ++requestSeqRef.current;
    setLoading(true);
    onLoadingChange(true);

    void api
      .queryAuditLogs({
        scope,
        secret: debouncedSecret || null,
        command: commandFilter || null,
        provider: null,
        limit: 100,
      })
      .then((logs) => {
        if (seq !== requestSeqRef.current) return;
        setEntries(logs);
      })
      .catch((error) => {
        if (seq !== requestSeqRef.current) return;
        onError(String(error));
      })
      .finally(() => {
        if (seq === requestSeqRef.current) {
          setLoading(false);
          onLoadingChange(false);
        }
      });

    return () => {
      onLoadingChange(false);
    };
  }, [scope, debouncedSecret, commandFilter, refreshSeq, auditEnabled, onLoadingChange, onError]);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      {!auditEnabled && (
        <div
          role="status"
          className="shrink-0 rounded-lg border border-amber-200/80 bg-amber-50/70 px-3.5 py-2 text-xs text-amber-800"
        >
          访问记录已暂停，开启右上角「记录开关」后将继续记录新的读取事件。
        </div>
      )}

      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5">
        <search className="flex min-w-0 flex-1 flex-wrap items-center gap-2.5">
          <div className="relative min-w-[200px] max-w-md flex-1">
            <label htmlFor="audit-secret-filter" className="sr-only">
              按名称筛选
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
              placeholder="筛选名称..."
              autoCorrect="off"
              autoCapitalize="none"
              spellCheck={false}
              className="h-8 w-full rounded-lg border border-slate-200 bg-white pl-9 pr-3 text-xs text-slate-900 placeholder:text-slate-400 focus-visible:outline-2 focus-visible:outline-emerald-600"
            />
          </div>

          <div className="relative shrink-0">
            <select
              aria-label="按来源筛选"
              value={commandFilter}
              onChange={(e) => setCommandFilter(e.target.value)}
              className="h-8 appearance-none rounded-lg border border-slate-200 bg-white pl-3 pr-8 text-xs text-slate-700 hover:border-slate-300 focus-visible:outline-2 focus-visible:outline-emerald-600"
            >
              <option value="">全部来源</option>
              <option value="desktop">桌面端</option>
              <option value="exec">命令行 / Skill</option>
              <option value="cli_get">命令行读取</option>
              <option value="mcp">AI (MCP)</option>
            </select>
            <ChevronDown
              className="pointer-events-none absolute right-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400"
              aria-hidden="true"
            />
          </div>
        </search>

        <span className="shrink-0 text-[11px] text-slate-400">
          {loading && entries.length === 0 ? "加载中..." : `共 ${entries.length} 条`}
        </span>
      </div>

      {loading && entries.length === 0 ? (
        <div
          aria-busy="true"
          aria-label="加载访问记录中"
          className="shrink-0 overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs"
        >
          <div className="grid grid-cols-[136px_27%_18%_132px_1fr] border-b border-slate-200 bg-slate-50 px-3.5 py-2.5 text-[11px] font-medium text-slate-400">
            <span>时间</span>
            <span>名称</span>
            <span>范围</span>
            <span>来源</span>
            <span>动作</span>
          </div>
          <div className="divide-y divide-slate-100">
            {[0, 1, 2].map((i) => (
              <div
                key={i}
                className="grid grid-cols-[136px_27%_18%_132px_1fr] items-center gap-3 px-3.5 py-3 animate-pulse motion-reduce:animate-none"
              >
                <div className="h-3.5 w-24 rounded bg-slate-100" />
                <div className="h-3.5 w-2/3 rounded bg-slate-100" />
                <div className="h-3.5 w-14 rounded bg-slate-100" />
                <div className="h-3.5 w-16 rounded bg-slate-100" />
                <div className="h-3.5 w-20 rounded bg-slate-100" />
              </div>
            ))}
          </div>
        </div>
      ) : entries.length === 0 ? (
        <div className="shrink-0 rounded-xl border border-dashed border-slate-200 bg-slate-50/60 p-10 text-center">
          <ScrollText className="mx-auto h-8 w-8 text-slate-300" aria-hidden="true" />
          <div className="mt-2.5 text-sm font-medium text-slate-700">暂无访问记录</div>
          <p className="mt-1 text-xs text-slate-500">
            在桌面端查看/复制密钥，或通过命令行 / AI 执行 fnox 后会显示在此
          </p>
        </div>
      ) : (
        <div className="flex min-h-0 flex-initial flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs">
          <div
            tabIndex={0}
            role="region"
            aria-label="访问记录"
            className="min-h-0 flex-1 overflow-auto overscroll-none"
          >
            <table className="w-full table-fixed border-separate border-spacing-0 text-left text-xs">
              <caption className="sr-only">访问记录</caption>
              <colgroup>
                <col className="w-[136px]" />
                <col className="w-[27%]" />
                <col className="w-[18%]" />
                <col className="w-[132px]" />
                <col />
              </colgroup>
              <thead className="sticky top-0 z-10">
                <tr className="text-[11px] font-medium text-slate-500">
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    时间
                  </th>
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    名称
                  </th>
                  <th scope="col" className="border-b border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    范围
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
                  const info = formatAuditDisplay(entry);
                  const scopeLabel = entry.scopeLabel || "—";
                  return (
                    <tr
                      key={`${entry.ts}-${entry.secret}-${entry.command}-${idx}`}
                      className="group hover:bg-slate-50/80"
                    >
                      <td className="whitespace-nowrap border-b border-slate-100 px-3.5 py-2.5 font-mono text-[11px] text-slate-500 group-last:border-b-0">
                        {formatLocalTime(entry.ts)}
                      </td>
                      <td className="truncate border-b border-slate-100 px-3.5 py-2.5 font-mono font-medium text-slate-900 group-last:border-b-0">
                        <span title={entry.secret}>{entry.secret}</span>
                      </td>
                      <td className="truncate border-b border-slate-100 px-3.5 py-2.5 text-slate-500 group-last:border-b-0">
                        <span title={entry.config || undefined}>{scopeLabel}</span>
                      </td>
                      <td className="border-b border-slate-100 px-3.5 py-2.5 group-last:border-b-0">
                        <span
                          className={`inline-block whitespace-nowrap rounded px-2 py-0.5 text-[11px] font-medium ${info.badgeClass}`}
                        >
                          {info.source}
                        </span>
                      </td>
                      <td className="truncate border-b border-slate-100 px-3.5 py-2.5 text-slate-600 group-last:border-b-0">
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
