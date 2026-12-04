import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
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
