import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { toast } from "@/lib/toast";
import { codenowApi, queryKeys } from "../api";
import { errorMessage, type SiteConfig, type TopupView } from "../types";

const METHOD_LABELS: Record<string, string> = {
  alipay: "支付宝",
  wxpay: "微信支付",
  stripe: "Stripe",
  easypay: "易支付",
};

export function AccountPage({ site }: { site: SiteConfig }) {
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
      toast.success("充值已到账");
    }
  }, [balance, pollFrom]);

  // …or after five minutes.
  useEffect(() => {
    if (pollFrom === null) return;
    const timer = window.setTimeout(() => setPollFrom(null), 5 * 60_000);
    return () => window.clearTimeout(timer);
  }, [pollFrom]);

  const topup = useMutation({
    mutationFn: () => codenowApi.createTopup(amount, method),
    onSuccess: (view: TopupView) => {
      if (view.type === "qr_code") setQr(view.content);
      setPollFrom(profile.data?.balance ?? 0);
      toast.info("请在打开的页面完成支付，到账后余额会自动刷新");
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  const redeem = useMutation({
    mutationFn: () => codenowApi.redeem(redeemCode.trim()),
    onSuccess: () => {
      setRedeemCode("");
      toast.success("兑换成功");
      void queryClient.invalidateQueries({ queryKey: queryKeys.profile });
    },
    onError: (e) => toast.error(errorMessage(e)),
  });

  return (
    <div className="mx-auto max-w-2xl space-y-8">
      <section className="rounded-lg border border-border p-5">
        <div className="text-sm text-fg-2">账户余额</div>
        <div className="mt-1 text-3xl font-semibold">
          {profile.data ? `$${profile.data.balance.toFixed(2)}` : "—"}
        </div>
        {profile.data?.used != null && (
          <div className="mt-1 text-xs text-fg-3">
            已用 ${profile.data.used.toFixed(2)}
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
          <h2 className="text-base font-semibold">在线充值</h2>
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
                {METHOD_LABELS[m] ?? m}
              </Button>
            ))}
          </div>
          <Button
            disabled={topup.isPending || !method}
            onClick={() => topup.mutate()}
          >
            去支付
          </Button>
          {qr && (
            // TODO: render as a QR image (add a QR library).
            <p className="break-all rounded-md bg-subtle p-3 text-xs text-fg-2">
              请用手机扫码支付：{qr}
            </p>
          )}
        </section>
      )}

      {site.topup.redeem_enabled && (
        <section className="space-y-3">
          <h2 className="text-base font-semibold">兑换码</h2>
          <div className="flex gap-2">
            <Input
              placeholder="输入兑换码"
              value={redeemCode}
              onChange={(e) => setRedeemCode(e.target.value)}
            />
            <Button
              variant="neutral"
              disabled={!redeemCode.trim() || redeem.isPending}
              onClick={() => redeem.mutate()}
            >
              兑换
            </Button>
          </div>
        </section>
      )}
    </div>
  );
}
