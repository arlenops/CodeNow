import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { toast } from "@/lib/toast";
import { ExternalLink } from "../ExternalLink";
import { codenowApi, queryKeys } from "../api";
import { NS } from "../i18n";
import {
  errorMessage,
  isCodeNowError,
  type LoginInput,
  type SiteConfig,
} from "../types";

interface Props {
  site: SiteConfig;
  appName: string;
}

export function LoginPage({ site, appName }: Props) {
  const { t } = useTranslation(NS);
  const queryClient = useQueryClient();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [twoFactor, setTwoFactor] = useState<{ challenge?: string } | null>(
    null,
  );
  const [code, setCode] = useState("");
  const [waitingBrowser, setWaitingBrowser] = useState(false);

  const allowPassword = site.login.mode !== "browser";
  const allowBrowser =
    site.login.mode !== "password" && Boolean(site.login.bridge_url);
  const usernameLabel =
    site.panel === "sub2_api" ? t("login.email") : t("login.username");

  const login = useMutation({
    mutationFn: (input: LoginInput) => codenowApi.login(input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.session });
    },
    onError: (e) => {
      if (isCodeNowError(e) && e.code === "two_factor_required") {
        setTwoFactor({ challenge: e.challenge });
        return;
      }
      toast.error(errorMessage(e));
    },
  });

  const browserLogin = useMutation({
    mutationFn: codenowApi.beginBrowserLogin,
    onSuccess: () => setWaitingBrowser(true),
    onError: (e) => toast.error(errorMessage(e)),
  });

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (twoFactor) {
      login.mutate({
        type: "two_factor",
        challenge: twoFactor.challenge,
        code,
      });
    } else {
      login.mutate({ type: "password", username, password });
    }
  };

  return (
    <div className="flex h-screen items-center justify-center bg-app">
      <div className="w-[360px] space-y-6 rounded-xl border border-border bg-surface p-8">
        <div className="space-y-1 text-center">
          {site.brand.logo_url ? (
            <img
              src={site.brand.logo_url}
              alt=""
              className="mx-auto mb-3 h-12 w-12 rounded-lg"
            />
          ) : null}
          <h1 className="text-lg font-semibold text-fg-1">{appName}</h1>
          <p className="text-sm text-fg-2">
            {t("login.title", { site: site.name })}
          </p>
        </div>

        {allowPassword && (
          <form className="space-y-4" onSubmit={submit}>
            {twoFactor ? (
              <div className="space-y-2">
                <Label htmlFor="otp">{t("login.otp")}</Label>
                <Input
                  id="otp"
                  autoComplete="one-time-code"
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                  autoFocus
                />
                <p className="text-xs text-fg-3">{t("login.otpHint")}</p>
              </div>
            ) : (
              <>
                <div className="space-y-2">
                  <Label htmlFor="username">{usernameLabel}</Label>
                  <Input
                    id="username"
                    autoComplete="username"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    autoFocus
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="password">{t("login.password")}</Label>
                  <Input
                    id="password"
                    type="password"
                    autoComplete="current-password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                  />
                </div>
              </>
            )}
            <Button type="submit" className="w-full" disabled={login.isPending}>
              {login.isPending
                ? t("login.pending")
                : twoFactor
                  ? t("login.verify")
                  : t("login.submit")}
            </Button>
            {twoFactor && (
              <Button
                type="button"
                variant="ghost"
                className="w-full"
                onClick={() => {
                  setTwoFactor(null);
                  setCode("");
                }}
              >
                {t("login.back")}
              </Button>
            )}
          </form>
        )}

        {allowBrowser && (
          <div className="space-y-2">
            <Button
              variant="neutral"
              className="w-full"
              disabled={browserLogin.isPending}
              onClick={() => browserLogin.mutate()}
            >
              {t("login.browser")}
            </Button>
            {waitingBrowser && (
              <p className="text-center text-xs text-fg-3">
                {t("login.browserWaiting")}
              </p>
            )}
          </div>
        )}

        {site.login.register_url ? (
          <p className="text-center text-xs text-fg-3">
            {t("login.noAccount")}
            <ExternalLink href={site.login.register_url}>
              {t("login.register")}
            </ExternalLink>
          </p>
        ) : null}
      </div>
    </div>
  );
}
