import { useMutation } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { toast } from "@/lib/toast";
import { ExternalLink } from "../ExternalLink";
import { codenowApi } from "../api";
import { errorMessage, type LaunchOutcome } from "../types";

export function LaunchPage() {
  const launch = useMutation({
    mutationFn: codenowApi.launch,
    onError: (e) => toast.error(errorMessage(e)),
  });

  return (
    <div className="mx-auto max-w-md space-y-5 pt-8 text-center">
      <div className="space-y-1">
        <h2 className="text-lg font-semibold">启动 ChatGPT 桌面端</h2>
        <p className="text-sm text-fg-2">
          配置只在启动时读取。已打开的会先关闭再重新打开，打开后切到 Codex
          即可使用。
        </p>
      </div>
      <Button
        className="w-full"
        disabled={launch.isPending}
        onClick={() => launch.mutate()}
      >
        {launch.isPending ? "正在启动…" : "一键启动"}
      </Button>
      {launch.data && <Outcome outcome={launch.data} />}
    </div>
  );
}

function Outcome({ outcome }: { outcome: LaunchOutcome }) {
  switch (outcome.type) {
    case "started":
      return (
        <p className="text-sm text-fg-2">已打开，请在左上角切换到 Codex。</p>
      );
    case "restarted":
      return <p className="text-sm text-fg-2">已重启，新配置已生效。</p>;
    case "not_installed":
      return (
        <p className="text-sm text-fg-2">
          没有检测到 ChatGPT 桌面端，
          <ExternalLink href={outcome.download_url}>前往官网下载</ExternalLink>
          ，安装后回到这里再点一次。
        </p>
      );
    case "unsupported":
      return (
        <p className="text-sm text-fg-2">
          当前系统没有 ChatGPT 桌面端。配置已写好，可以直接在终端运行 codex。
        </p>
      );
  }
}
