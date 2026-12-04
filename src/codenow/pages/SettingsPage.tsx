import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { toast } from "@/lib/toast";
import { ExternalLink } from "../ExternalLink";
import { codenowApi, queryKeys } from "../api";
import { errorMessage, type SiteConfig } from "../types";

export function SettingsPage({ site }: { site: SiteConfig }) {
  const queryClient = useQueryClient();
  const [removeConfig, setRemoveConfig] = useState(true);

  const restore = useMutation({
    mutationFn: codenowApi.restoreCodex,
    onSuccess: (path) =>
      path
        ? toast.success("已恢复同步前的 Codex 配置")
        : toast.info("没有可恢复的备份"),
    onError: (e) => toast.error(errorMessage(e)),
  });

  const logout = useMutation({
    mutationFn: () => codenowApi.logout(removeConfig),
    onSuccess: () => {
      queryClient.removeQueries({ queryKey: queryKeys.profile });
      queryClient.removeQueries({ queryKey: queryKeys.groups });
      queryClient.setQueryData(queryKeys.session, null);
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  return (
    <div className="mx-auto max-w-2xl space-y-8">
      <section className="space-y-2">
        <h2 className="text-base font-semibold">Codex 配置</h2>
        <p className="text-sm text-fg-2">
          每次同步前都会自动备份
          ~/.codex/config.toml，可以随时恢复到上一次同步前的状态。
        </p>
        <Button
          variant="neutral"
          disabled={restore.isPending}
          onClick={() => restore.mutate()}
        >
          恢复上一次的配置
        </Button>
      </section>

      <section className="space-y-3">
        <h2 className="text-base font-semibold">退出登录</h2>
        <div className="flex items-center gap-2">
          <Checkbox
            id="remove-config"
            checked={removeConfig}
            onCheckedChange={setRemoveConfig}
          />
          <Label htmlFor="remove-config">同时从 Codex 配置中移除本站点</Label>
        </div>
        <Button
          variant="destructive"
          disabled={logout.isPending}
          onClick={() => logout.mutate()}
        >
          退出登录
        </Button>
      </section>

      <section className="space-y-1 text-xs text-fg-3">
        <div>
          站点：{site.name}（{site.site_url}）
        </div>
        <div>配置版本：{site.version}</div>
        {site.brand.support_url && (
          <ExternalLink href={site.brand.support_url}>联系客服</ExternalLink>
        )}
        <div>基于开源项目 CC Switch（MIT）开发。</div>
      </section>
    </div>
  );
}
