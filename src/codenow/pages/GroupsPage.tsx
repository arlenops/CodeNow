import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { toast } from "@/lib/toast";
import { codenowApi, queryKeys } from "../api";
import { errorMessage, type SyncReport } from "../types";

interface Props {
  /** Called after a successful sync so the shell can move on to "Launch". */
  onSynced: (report: SyncReport) => void;
}

export function GroupsPage({ onSynced }: Props) {
  const groups = useQuery({
    queryKey: queryKeys.groups,
    queryFn: codenowApi.groups,
  });
  const [selected, setSelected] = useState<string | null>(null);
  const [lastSync, setLastSync] = useState<SyncReport | null>(null);

  const sync = useMutation({
    mutationFn: (groupId: string) => codenowApi.sync(groupId),
    onSuccess: (report) => {
      setLastSync(report);
      toast.success(`已同步「${report.group_name}」，模型 ${report.model}`);
      onSynced(report);
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  if (groups.isPending) return <p className="text-sm text-fg-2">加载分组…</p>;
  if (groups.isError)
    return (
      <p className="text-sm text-danger">
        加载分组失败：{errorMessage(groups.error)}
      </p>
    );
  if (groups.data.length === 0)
    return (
      <p className="text-sm text-fg-2">
        当前账号没有可用于 Codex 的分组，请联系站点客服。
      </p>
    );

  const current = selected ?? lastSync?.group_id ?? groups.data[0].id;

  return (
    <div className="mx-auto max-w-2xl space-y-4">
      <div>
        <h2 className="text-base font-semibold">选择分组</h2>
        <p className="text-sm text-fg-2">
          点「同步」后，会在你的账号下创建这个分组的专属密钥，并自动写入本机
          Codex 配置。
        </p>
      </div>

      <ul className="space-y-2">
        {groups.data.map((g) => (
          <li key={g.id}>
            <button
              type="button"
              onClick={() => setSelected(g.id)}
              className={`w-full rounded-lg border p-4 text-left transition-colors ${
                current === g.id
                  ? "border-action bg-subtle"
                  : "border-border hover:bg-subtle"
              }`}
            >
              <div className="flex items-center justify-between gap-3">
                <span className="font-medium">{g.display_name}</span>
                <span className="flex items-center gap-2">
                  {g.ratio != null && (
                    <Badge variant="outline">倍率 {g.ratio}</Badge>
                  )}
                  {lastSync?.group_id === g.id && <Badge>使用中</Badge>}
                </span>
              </div>
              <div className="mt-1 text-sm text-fg-2">
                默认模型 {g.default_model}
                {g.description ? ` · ${g.description}` : ""}
              </div>
            </button>
          </li>
        ))}
      </ul>

      <Button
        className="w-full"
        disabled={sync.isPending}
        onClick={() => sync.mutate(current)}
      >
        {sync.isPending ? "同步中…" : "同步"}
      </Button>

      {lastSync && (
        <p className="text-xs text-fg-3">
          密钥 {lastSync.key_masked} 已写入 {lastSync.config_path}
          {lastSync.backup_path ? `（原配置已备份）` : ""}
        </p>
      )}
    </div>
  );
}
