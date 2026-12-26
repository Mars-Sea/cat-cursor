/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_DOWNLOAD_PROXY_PREFIX?: string;
  readonly VITE_DOWNLOAD_PROXY_FALLBACK_PREFIX?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
