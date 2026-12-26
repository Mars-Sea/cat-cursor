export type DownloadChannel = 'mirror' | 'direct';

export const REPO_URL = 'https://github.com/Mars-Sea/cat-cursor';
export const RELEASES_URL = 'https://github.com/Mars-Sea/cat-cursor/releases/latest';

export const MAC_ARM64_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-macos-arm64.dmg';
export const MAC_X64_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-macos-x86_64.dmg';
export const WIN_X64_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-windows-x86_64.exe';
export const WIN_ARM64_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-windows-arm64.exe';
export const LINUX_X64_APPIMAGE_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-linux-x86_64.AppImage';
export const LINUX_X64_DEB_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-linux-x86_64.deb';
export const LINUX_ARM64_APPIMAGE_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-linux-arm64.AppImage';
export const LINUX_ARM64_DEB_URL =
  'https://github.com/Mars-Sea/cat-cursor/releases/latest/download/PawCursor-linux-arm64.deb';

const DEFAULT_PRIMARY_PROXY = 'https://ghfast.top/';
const DEFAULT_FALLBACK_PROXY = 'https://gh-proxy.com/';

function normalizeProxyPrefix(raw: string | undefined): string | null {
  const trimmed = (raw ?? '').trim();
  if (!trimmed) return null;
  if (!/^https?:\/\//i.test(trimmed)) return null;
  return trimmed.endsWith('/') ? trimmed : `${trimmed}/`;
}

export interface MirrorNode {
  prefix: string;
  host: string;
}

function toMirrorNode(prefix: string): MirrorNode {
  let host = prefix.replace(/^https?:\/\//i, '').replace(/\/+$/, '');
  try {
    host = new URL(prefix).host;
  } catch {
    // Keep sanitized fallback string
  }
  return { prefix, host };
}

function buildMirrorNodes(): MirrorNode[] {
  const envPrimary = normalizeProxyPrefix(import.meta.env.VITE_DOWNLOAD_PROXY_PREFIX);
  const envFallback = normalizeProxyPrefix(import.meta.env.VITE_DOWNLOAD_PROXY_FALLBACK_PREFIX);

  const prefixes: string[] = [];
  if (envPrimary) {
    prefixes.push(envPrimary);
    if (envFallback && envFallback !== envPrimary) {
      prefixes.push(envFallback);
    }
  } else {
    prefixes.push(DEFAULT_PRIMARY_PROXY);
    const second = envFallback ?? DEFAULT_FALLBACK_PROXY;
    if (second && second !== DEFAULT_PRIMARY_PROXY) {
      prefixes.push(second);
    }
  }

  return prefixes.map(toMirrorNode);
}

export const MIRROR_NODES: readonly MirrorNode[] = buildMirrorNodes();

export function resolveDownloadUrl(
  directUrl: string,
  channel: DownloadChannel,
  mirrorIndex = 0,
): string {
  if (channel === 'direct' || directUrl === RELEASES_URL) {
    return directUrl;
  }
  const node = MIRROR_NODES[mirrorIndex] ?? MIRROR_NODES[0];
  if (!node) return directUrl;
  return `${node.prefix}${directUrl}`;
}
