import { settingsApi } from "@/lib/api/settings";

/** Opens in the system browser (a plain target=_blank does nothing in the webview). */
export function ExternalLink({
  href,
  children,
}: {
  href: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      className="text-action-text hover:underline"
      onClick={() => void settingsApi.openExternal(href)}
    >
      {children}
    </button>
  );
}
