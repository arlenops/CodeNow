import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { QRCodeSVG } from "qrcode.react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { toast } from "@/lib/toast";
import { codenowApi, queryKeys } from "../api";
import { methodLabel, NS } from "../i18n";
import { errorMessage, type SiteConfig, type TopupView } from "../types";

export function AccountPage({ site }: { site: SiteConfig }) {
  const { t } = useTranslation(NS);
  const queryClient = useQueryClient();
  // Balance when a payment page was opened; while set, the balance is polled.
  const [pollFrom, setPollFrom] = useState<number | null>(null);
  const profile = useQuery({
    queryKey: queryKeys.profile,
    queryFn: codenowApi.profile,
    refetchInterval: pollFrom !== null ? 3000 : false,
  });

  const amounts = site.topup.amounts.length
    ? site.topup.amounts
    : [10, 50, 100];
  const [amount, setAmount] = useState<number>(amounts[0]);
  const [method, setMethod] = useState<string>(site.topup.methods[0] ?? "");
  const [qr, setQr] = useState<string | null>(null);
  const [redeemCode, setRedeemCode] = useState("");

  // Stop polling when the balance changes…
  const balance = profile.data?.balance;
  useEffect(() => {
    if (pollFrom !== null && balance !== undefined && balance !== pollFrom) {
      setPollFrom(null);
      setQr(null);
      toast.success(t("account.credited"));
    }
  }, [balance, pollFrom, t]);

  // …or after five minutes.
  useEffect(() => {
    if (pollFrom === null) return;
    const timer = window.setTimeout(() => setPollFrom(null), 5 * 60_000);
    return () => window.clearTimeout(timer);
  }, [pollFrom]);

  const topup = useMutation({
    mutationFn: () => codenowApi.createTopup(amount, method),
    onSuccess: (view: TopupView) => {
      setPollFrom(profile.data?.balance ?? 0);
      if (view.type === "qr_code") {
        setQr(view.content);
      } else {
        toast.info(t("account.payOpened"));
      }
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  const redeem = useMutation({
    mutationFn: () => codenowApi.redeem(redeemCode.trim()),
    onSuccess: () => {
      setRedeemCode("");
      toast.success(t("account.redeemed"));
      void queryClient.invalidateQueries({ queryKey: queryKeys.profile });
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  return (
    <div className="mx-auto max-w-2xl space-y-8">
      <section className="rounded-lg border border-border p-5">
        <div className="text-sm text-fg-2">{t("account.balance")}</div>
        <div className="mt-1 text-3xl font-semibold">
          {profile.data ? `$${profile.data.balance.toFixed(2)}` : "—"}
        </div>
        {profile.data?.used != null && (
          <div className="mt-1 text-xs text-fg-3">
            {t("account.used", { amount: `$${profile.data.used.toFixed(2)}` })}
          </div>
        )}
        {profile.isError && (
          <div className="mt-2 text-sm text-danger">
            {errorMessage(profile.error)}
          </div>
        )}
      </section>

      {site.topup.methods.length > 0 && (
        <section className="space-y-3">
          <h2 className="text-base font-semibold">{t("account.topup")}</h2>
          <div className="flex flex-wrap gap-2">
            {amounts.map((a) => (
              <Button
                key={a}
                variant={a === amount ? "solid" : "neutral"}
                size="sm"
                onClick={() => setAmount(a)}
              >
                {a}
              </Button>
            ))}
          </div>
          <div className="flex flex-wrap gap-2">
            {site.topup.methods.map((m) => (
              <Button
                key={m}
                variant={m === method ? "solid" : "neutral"}
                size="sm"
                onClick={() => setMethod(m)}
              >
                {methodLabel(t, m)}
              </Button>
            ))}
          </div>
          <Button
            disabled={topup.isPending || !method}
            onClick={() => topup.mutate()}
          >
            {t("account.pay")}
          </Button>
          {qr && (
            <div className="flex flex-col items-center gap-2 rounded-lg border border-border p-4">
              <div className="text-sm font-medium">
                {t("account.scanToPay")}
              </div>
              {/* White quiet zone so phone cameras can read it in dark mode too. */}
              <div className="rounded-md bg-white p-3">
                <QRCodeSVG value={qr} size={192} marginSize={0} />
              </div>
              <div className="text-xs text-fg-3">
                {t("account.scanWaiting")}
              </div>
            </div>
          )}
        </section>
      )}

      {site.topup.redeem_enabled && (
        <section className="space-y-3">
          <h2 className="text-base font-semibold">{t("account.redeem")}</h2>
          <div className="flex gap-2">
            <Input
              placeholder={t("account.redeemPlaceholder")}
              value={redeemCode}
              onChange={(e) => setRedeemCode(e.target.value)}
            />
            <Button
              variant="neutral"
              disabled={!redeemCode.trim() || redeem.isPending}
              onClick={() => redeem.mutate()}
            >
              {t("account.redeemButton")}
            </Button>
          </div>
        </section>
      )}
    </div>
  );
}
