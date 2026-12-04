import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { toast } from "@/lib/toast";
import { ExternalLink } from "../ExternalLink";
import { codenowApi } from "../api";
import { NS } from "../i18n";
import { errorMessage, type LaunchOutcome } from "../types";

export function LaunchPage() {
  const { t } = useTranslation(NS);
  const launch = useMutation({
    mutationFn: codenowApi.launch,
    onError: (e) => toast.error(errorMessage(e)),
  });

  return (
    <div className="mx-auto max-w-md space-y-5 pt-8 text-center">
      <div className="space-y-1">
        <h2 className="text-lg font-semibold">{t("launch.title")}</h2>
        <p className="text-sm text-fg-2">{t("launch.intro")}</p>
      </div>
      <Button
        className="w-full"
        disabled={launch.isPending}
        onClick={() => launch.mutate()}
      >
        {launch.isPending ? t("launch.pending") : t("launch.button")}
      </Button>
      {launch.data && <Outcome outcome={launch.data} />}
    </div>
  );
}

function Outcome({ outcome }: { outcome: LaunchOutcome }) {
  const { t } = useTranslation(NS);
  switch (outcome.type) {
    case "started":
      return <p className="text-sm text-fg-2">{t("launch.started")}</p>;
    case "restarted":
      return <p className="text-sm text-fg-2">{t("launch.restarted")}</p>;
    case "not_installed":
      return (
        <p className="text-sm text-fg-2">
          {t("launch.notInstalledBefore")}
          <ExternalLink href={outcome.download_url}>
            {t("launch.notInstalledLink")}
          </ExternalLink>
          {t("launch.notInstalledAfter")}
        </p>
      );
    case "unsupported":
      return <p className="text-sm text-fg-2">{t("launch.unsupported")}</p>;
  }
}
