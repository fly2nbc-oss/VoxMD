import { invoke } from "@tauri-apps/api/core";
import { Store } from "@tauri-apps/plugin-store";
import { useCallback, useEffect, useRef, useState } from "react";
import { defaultConfig } from "../defaults";
import { CONFIG_KEY, mergeConfig, QUEUE_KEY, STORE_FILE } from "../lib/configStore";
import { UPDATE_KEY } from "../lib/update";
import { toMsg } from "../lib/jobs";
import {
  combineLoaded,
  pickSecrets,
  sameSecrets,
  withoutSecrets,
  type KeyStorage,
  type LoadedSecrets,
  type Secrets,
} from "../lib/secrets";
import type { AppConfig, QueueItem } from "../types";

export interface ConfigStore {
  config: AppConfig;
  /** What is on disk. Differs from `config` exactly while edits are unsaved. */
  saved: AppConfig;
  /** Live edit, not persisted until `save` (or a `persist` call) runs. */
  setConfig: (next: AppConfig | ((prev: AppConfig) => AppConfig)) => void;
  /** Write to disk. Accepts an updater so callers running after an `await`
   *  cannot resurrect a value captured before it. */
  persist: (update: AppConfig | ((prev: AppConfig) => AppConfig)) => Promise<void>;
  /** Drop unsaved edits, e.g. when the settings drawer is dismissed. */
  revert: () => void;
  loadQueue: () => Promise<unknown>;
  saveQueue: (items: QueueItem[]) => Promise<void>;
  /** Update-check bookkeeping lives beside the settings, not in them: the backend never needs it. */
  loadUpdates: () => Promise<unknown>;
  saveUpdates: (state: unknown) => Promise<void>;
  ready: boolean;
  loadError: string;
  /** Where the API keys are kept: the OS credential store, or (when there is
   *  none, e.g. Linux without a Secret Service) the settings file as before. */
  keyStorage: KeyStorage;
}

export function useConfigStore(): ConfigStore {
  const [config, setConfigState] = useState<AppConfig>(defaultConfig);
  const [saved, setSaved] = useState<AppConfig>(defaultConfig);
  const [ready, setReady] = useState(false);
  const [loadError, setLoadError] = useState("");
  const [keyStorage, setKeyStorage] = useState<KeyStorage>("pending");
  const keyStorageRef = useRef<KeyStorage>("pending");
  /** The keys last written to the credential store; skips needless writes
   *  (and unlock prompts) when an unrelated setting is persisted. */
  const storedSecretsRef = useRef<Secrets | null>(null);

  const storeRef = useRef<Awaited<ReturnType<typeof Store.load>> | null>(null);
  /** Mirrors `config` so async callers read the current value. */
  const currentRef = useRef(config);
  /** Last value written to disk, used to discard unsaved edits. */
  const savedRef = useRef(config);

  const setConfig = useCallback((next: AppConfig | ((prev: AppConfig) => AppConfig)) => {
    setConfigState((prev) => {
      const value = typeof next === "function" ? next(prev) : next;
      currentRef.current = value;
      return value;
    });
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const store = await Store.load(STORE_FILE, { autoSave: true, defaults: {} });
        storeRef.current = store;
        const saved = await store.get<AppConfig>(CONFIG_KEY);
        const fromFile = mergeConfig(saved ?? undefined);
        let merged = fromFile;
        let storage: KeyStorage = "file";
        try {
          const loaded = await invoke<LoadedSecrets>("secrets_load");
          const combined = combineLoaded(fromFile, loaded);
          merged = combined.config;
          if (loaded.available) {
            storage = "keyring";
            if (combined.migrate) {
              // Keys from an older version (or entered while the store was
              // missing): into the credential store first, out of the file after.
              await invoke("secrets_save", { keys: pickSecrets(merged) });
              await store.set(CONFIG_KEY, withoutSecrets(merged));
              await store.save();
            }
            storedSecretsRef.current = pickSecrets(merged);
          }
        } catch {
          storage = "file";
          storedSecretsRef.current = null;
        }
        keyStorageRef.current = storage;
        setKeyStorage(storage);
        currentRef.current = merged;
        savedRef.current = merged;
        setSaved(merged);
        setConfigState(merged);
      } catch (e) {
        // Surfaced rather than silently reverting to defaults, since the next
        // save would otherwise overwrite the file still on disk.
        setLoadError(toMsg(e));
      } finally {
        setReady(true);
      }
    })();
  }, []);

  const persist = useCallback(async (update: AppConfig | ((prev: AppConfig) => AppConfig)) => {
    const next = typeof update === "function" ? update(currentRef.current) : update;
    currentRef.current = next;
    savedRef.current = next;
    setSaved(next);
    setConfigState(next);
    const store =
      storeRef.current ?? (await Store.load(STORE_FILE, { autoSave: true, defaults: {} }));
    let toFile = next;
    if (keyStorageRef.current === "keyring") {
      const secrets = pickSecrets(next);
      const stored = storedSecretsRef.current;
      try {
        if (!stored || !sameSecrets(stored, secrets)) {
          await invoke("secrets_save", { keys: secrets });
          storedSecretsRef.current = secrets;
        }
        toFile = withoutSecrets(next);
      } catch {
        // The store went away (locked, daemon stopped): keep the keys in the
        // file rather than lose them. The next start moves them back.
        keyStorageRef.current = "file";
        setKeyStorage("file");
      }
    }
    await store.set(CONFIG_KEY, toFile);
    await store.save();
  }, []);

  const revert = useCallback(() => {
    currentRef.current = savedRef.current;
    setConfigState(savedRef.current);
  }, []);

  const loadQueue = useCallback(async () => {
    const store =
      storeRef.current ?? (await Store.load(STORE_FILE, { autoSave: true, defaults: {} }));
    return store.get(QUEUE_KEY);
  }, []);

  const saveQueue = useCallback(async (items: QueueItem[]) => {
    const store =
      storeRef.current ?? (await Store.load(STORE_FILE, { autoSave: true, defaults: {} }));
    await store.set(QUEUE_KEY, items);
    await store.save();
  }, []);

  const loadUpdates = useCallback(async () => {
    const store =
      storeRef.current ?? (await Store.load(STORE_FILE, { autoSave: true, defaults: {} }));
    return store.get(UPDATE_KEY);
  }, []);

  const saveUpdates = useCallback(async (state: unknown) => {
    const store =
      storeRef.current ?? (await Store.load(STORE_FILE, { autoSave: true, defaults: {} }));
    await store.set(UPDATE_KEY, state);
    await store.save();
  }, []);

  return {
    config,
    saved,
    setConfig,
    persist,
    revert,
    loadQueue,
    saveQueue,
    loadUpdates,
    saveUpdates,
    ready,
    loadError,
    keyStorage,
  };
}
