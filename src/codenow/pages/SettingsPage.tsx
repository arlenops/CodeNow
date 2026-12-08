import { useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { toast } from "@/lib/toast";
import { ExternalLink } from "../ExternalLink";
import { codenowApi, queryKeys } from "../api";
import { changeLanguage, CODENOW_LANGUAGES, NS } from "../i18n";
import { errorMessage, type SiteConfig } from "../types";

export function SettingsPage({ site }: { site: SiteConfig }) {
  const { t, i18n } = useTranslation(NS);
  const queryClient = useQueryClient();
  const [removeConfig, setRemoveConfig] = useState(true);

  const restore = useMutation({
    mutationFn: codenowApi.restoreCodex,
    onSuccess: (path) =>
      path
        ? toast.success(t("settings.restored"))
        : toast.info(t("settings.noBackup")),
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
        <h2 className="text-base font-semibold">{t("settings.codexTitle")}</h2>
        <p className="text-sm text-fg-2">{t("settings.codexIntro")}</p>
        <Button
          variant="neutral"
          disabled={restore.isPending}
          onClick={() => restore.mutate()}
        >
          {t("settings.restore")}
        </Button>
      </section>

      <section className="space-y-2">
        <h2 className="text-base font-semibold">{t("settings.language")}</h2>
        <div className="flex gap-2">
          {CODENOW_LANGUAGES.map((l) => (
            <Button
              key={l.id}
              size="sm"
              variant={i18n.language === l.id ? "solid" : "neutral"}
              onClick={() => void changeLanguage(l.id)}
            >
              {l.label}
            </Button>
          ))}
        </div>
      </section>

      <UpdateSection />

      <section className="space-y-3">
        <h2 className="text-base font-semibold">{t("settings.logoutTitle")}</h2>
        <div className="flex items-center gap-2">
          <Checkbox
            id="remove-config"
            checked={removeConfig}
            onCheckedChange={setRemoveConfig}
          />
          <Label htmlFor="remove-config">{t("settings.removeConfig")}</Label>
        </div>
        <Button
          variant="destructive"
          disabled={logout.isPending}
          onClick={() => logout.mutate()}
        >
          {t("settings.logout")}
        </Button>
      </section>

      <section className="space-y-1 text-xs text-fg-3">
        <div>{t("settings.site", { name: site.name, url: site.site_url })}</div>
        <div>{t("settings.version", { version: site.version })}</div>
        {site.brand.support_url && (
          <ExternalLink href={site.brand.support_url}>
            {t("settings.support")}
          </ExternalLink>
        )}
        <div>{t("settings.credits")}</div>
      </section>
    </div>
  );
}

/** Shown only in builds made with the operator's updater key (scripts/codenow-build.mjs). */
function UpdateSection() {
  const { t } = useTranslation(NS);
  const configured = useQuery({
    queryKey: ["codenow", "updates-configured"],
    queryFn: codenowApi.updatesConfigured,
    staleTime: Infinity,
  });
  const version = useQuery({
    queryKey: ["codenow", "app-version"],
    queryFn: getVersion,
    staleTime: Infinity,
  });
  const check = useMutation({
    mutationFn: codenowApi.checkUpdate,
    onSuccess: (next) => {
      if (!next) toast.success(t("settings.upToDate"));
    },
    onError: (e) => toast.error(errorMessage(e)),
  });
  const install = useMutation({
    mutationFn: codenowApi.installUpdate,
    // Resolves false when the release was withdrawn meanwhile; on success the app restarts.
    onSuccess: (installed) => {
      if (!installed) toast.info(t("settings.upToDate"));
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  if (!configured.data) return null;
  const available = check.data;
  return (
    <section className="space-y-2">
      <h2 className="text-base font-semibold">{t("settings.updateTitle")}</h2>
      {version.data && (
        <p className="text-sm text-fg-2">
          {t("settings.appVersion", { version: version.data })}
        </p>
      )}
      {available ? (
        <div className="flex items-center gap-3">
          <span className="text-sm">
            {t("settings.updateAvailable", { version: available })}
          </span>
          <Button disabled={install.isPending} onClick={() => install.mutate()}>
            {install.isPending
              ? t("settings.installingUpdate")
              : t("settings.installUpdate")}
          </Button>
        </div>
      ) : (
        <Button
          variant="neutral"
          disabled={check.isPending}
          onClick={() => check.mutate()}
        >
          {check.isPending
            ? t("settings.checkingUpdate")
            : t("settings.checkUpdate")}
        </Button>
      )}
    </section>
  );
}
