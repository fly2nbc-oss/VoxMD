import { useT } from "../i18n/I18nProvider";
import type { KeyStorage } from "../lib/secrets";

/** One line under an API key field: where the key is kept. */
export function KeyStorageHint({ storage }: { storage: KeyStorage }) {
  const { t } = useT();
  if (storage === "pending") return null;
  return (
    <p className="field-hint">
      {storage === "keyring" ? t("settings.keyStorageKeyring") : t("settings.keyStorageFile")}
    </p>
  );
}
