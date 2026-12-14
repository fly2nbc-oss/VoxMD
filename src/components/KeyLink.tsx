import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";

/** A link under a key field to the provider's own key page, opened in the browser. */
export function KeyLink({ url, label }: { url: string | undefined; label: string }) {
  if (!url) return null;
  return (
    <button type="button" className="link-btn key-link" title={url} onClick={() => void openUrl(url)}>
      <ExternalLink size={16} aria-hidden />
      <span>{label}</span>
    </button>
  );
}
