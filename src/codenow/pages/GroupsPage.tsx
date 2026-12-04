import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { toast } from "@/lib/toast";
import { codenowApi, queryKeys } from "../api";
import { NS } from "../i18n";
import { errorMessage, type SyncReport } from "../types";

interface Props {
  /** Called after a successful sync so the shell can move on to "Launch". */
  onSynced: (report: SyncReport) => void;
}

export function GroupsPage({ onSynced }: Props) {
  const { t } = useTranslation(NS);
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
      toast.success(
        t("groups.synced", { group: report.group_name, model: report.model }),
      );
      onSynced(report);
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  if (groups.isPending)
    return <p className="text-sm text-fg-2">{t("groups.loading")}</p>;
  if (groups.isError)
    return (
      <p className="text-sm text-danger">
        {t("groups.failed", { error: errorMessage(groups.error) })}
      </p>
    );
  if (groups.data.length === 0)
    return <p className="text-sm text-fg-2">{t("groups.empty")}</p>;

  const current = selected ?? lastSync?.group_id ?? groups.data[0].id;

  return (
    <div className="mx-auto max-w-2xl space-y-4">
      <div>
        <h2 className="text-base font-semibold">{t("groups.title")}</h2>
        <p className="text-sm text-fg-2">{t("groups.intro")}</p>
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
                    <Badge variant="outline">
                      {t("groups.ratio", { ratio: g.ratio })}
                    </Badge>
                  )}
                  {lastSync?.group_id === g.id && (
                    <Badge>{t("groups.inUse")}</Badge>
                  )}
                </span>
              </div>
              <div className="mt-1 text-sm text-fg-2">
                {t("groups.defaultModel", { model: g.default_model })}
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
        {sync.isPending ? t("groups.syncing") : t("groups.sync")}
      </Button>

      {lastSync && (
        <p className="text-xs text-fg-3">
          {t("groups.written", {
            key: lastSync.key_masked,
            path: lastSync.config_path,
          })}
          {lastSync.backup_path ? t("groups.backedUp") : ""}
        </p>
      )}
    </div>
  );
}
