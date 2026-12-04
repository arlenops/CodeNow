import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { codenowApi, onSessionChanged, queryKeys } from "./api";
import { errorMessage } from "./types";
import { LoginPage } from "./pages/LoginPage";
import { AccountPage } from "./pages/AccountPage";
import { GroupsPage } from "./pages/GroupsPage";
import { LaunchPage } from "./pages/LaunchPage";
import { SettingsPage } from "./pages/SettingsPage";

type Tab = "groups" | "account" | "launch" | "settings";

/**
 * Root of the single-site client. Replaces cc-switch's multi-provider <App/>
 * when VITE_CODENOW_MODE is not "off" (see src/main.tsx).
 */
export function CodeNowApp() {
  const queryClient = useQueryClient();
  const [tab, setTab] = useState<Tab>("groups");

  const site = useQuery({
    queryKey: queryKeys.site,
    queryFn: codenowApi.getSite,
    staleTime: Infinity,
  });
  const session = useQuery({
    queryKey: queryKeys.session,
    queryFn: codenowApi.getSession,
    enabled: site.isSuccess,
  });

  // Browser login finishes outside the window; refresh when it comes back.
  useEffect(() => {
    const unlisten = onSessionChanged(() => {
      void queryClient.invalidateQueries({ queryKey: ["codenow"] });
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [queryClient]);

  if (site.isPending) {
    return <CenteredNote>正在加载站点配置…</CenteredNote>;
  }
  if (site.isError) {
    return (
      <CenteredNote>
        无法加载站点配置：{errorMessage(site.error)}
        <br />
        请检查网络后重启软件，或联系站点客服。
      </CenteredNote>
    );
  }

  const appName = site.data.brand.app_name || site.data.name;

  if (session.isPending) {
    return <CenteredNote>正在检查登录状态…</CenteredNote>;
  }
  if (!session.data) {
    return <LoginPage site={site.data} appName={appName} />;
  }

  return (
    <div className="flex h-screen flex-col bg-app text-fg-1">
      <header className="flex items-center justify-between gap-4 border-b border-border px-6 py-3">
        <div className="flex items-center gap-3">
          {site.data.brand.logo_url ? (
            <img
              src={site.data.brand.logo_url}
              alt=""
              className="h-7 w-7 rounded-md"
            />
          ) : null}
          <span className="text-base font-semibold">{appName}</span>
        </div>
        <SegmentedControl<Tab>
          aria-label="导航"
          value={tab}
          onValueChange={setTab}
          items={[
            { value: "groups", label: "分组与同步" },
            { value: "account", label: "账户与充值" },
            { value: "launch", label: "启动" },
            { value: "settings", label: "设置" },
          ]}
        />
        <span className="text-sm text-fg-2">{session.data.username}</span>
      </header>

      {site.data.notice ? (
        <div className="border-b border-border bg-subtle px-6 py-2 text-sm text-fg-2">
          {site.data.notice}
        </div>
      ) : null}

      <main className="flex-1 overflow-auto px-6 py-5">
        {tab === "groups" && <GroupsPage onSynced={() => setTab("launch")} />}
        {tab === "account" && <AccountPage site={site.data} />}
        {tab === "launch" && <LaunchPage />}
        {tab === "settings" && <SettingsPage site={site.data} />}
      </main>
    </div>
  );
}

function CenteredNote({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex h-screen items-center justify-center bg-app p-8 text-center text-sm text-fg-2">
      <p>{children}</p>
    </div>
  );
}
