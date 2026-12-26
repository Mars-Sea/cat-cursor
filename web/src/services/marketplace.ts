import { SEED_PETS } from '../data/seedPets';
import { buildPetZip, bytesToBase64, sanitizeSlug, triggerBlobDownload } from '../engine/petPacker';
import type { MarketplacePet, PetKind } from '../types/pet';

const LOCAL_PETS_KEY = 'cat-cursor.local-pets.v1';
const LIKED_IDS_KEY = 'cat-cursor.liked-ids.v1';
const LOCAL_COUNTERS_KEY = 'cat-cursor.local-counters.v1';

interface LocalCounters {
  likes: Record<string, number>;
  downloads: Record<string, number>;
}

function readLocalPets(): MarketplacePet[] {
  try {
    const raw = localStorage.getItem(LOCAL_PETS_KEY);
    return raw ? (JSON.parse(raw) as MarketplacePet[]) : [];
  } catch {
    return [];
  }
}

function writeLocalPets(pets: MarketplacePet[]) {
  try {
    localStorage.setItem(LOCAL_PETS_KEY, JSON.stringify(pets));
  } catch {
    // Ignore storage quota overflow for large local spritesheets
  }
}

function readCounters(): LocalCounters {
  try {
    const raw = localStorage.getItem(LOCAL_COUNTERS_KEY);
    if (raw) return JSON.parse(raw) as LocalCounters;
  } catch {
    // Ignore corrupt cache
  }
  return { likes: {}, downloads: {} };
}

function writeCounters(counters: LocalCounters) {
  try {
    localStorage.setItem(LOCAL_COUNTERS_KEY, JSON.stringify(counters));
  } catch {
    // Ignore
  }
}

export function getLikedIds(): Set<string> {
  try {
    const raw = localStorage.getItem(LIKED_IDS_KEY);
    return new Set(raw ? (JSON.parse(raw) as string[]) : []);
  } catch {
    return new Set();
  }
}

function saveLikedIds(ids: Set<string>) {
  try {
    localStorage.setItem(LIKED_IDS_KEY, JSON.stringify(Array.from(ids)));
  } catch {
    // Ignore
  }
}

export interface MarketplaceLoadResult {
  pets: MarketplacePet[];
  cloudEnabled: boolean;
}

export async function fetchMarketplacePets(): Promise<MarketplaceLoadResult> {
  let cloudEnabled = false;
  let cloudPets: MarketplacePet[] = [];

  try {
    const res = await fetch('/api/pets?limit=100');
    if (res.ok) {
      const data = (await res.json()) as { cloud?: boolean; pets?: MarketplacePet[] };
      cloudEnabled = Boolean(data.cloud);
      if (Array.isArray(data.pets)) {
        cloudPets = data.pets;
      }
    }
  } catch {
    // Local dev server without Vercel API routes falls back cleanly
  }

  const localPets = cloudEnabled ? [] : readLocalPets();
  const counters = readCounters();
  const byId = new Map<string, MarketplacePet>();

  for (const pet of [...cloudPets, ...localPets, ...SEED_PETS]) {
    if (!byId.has(pet.id)) {
      const likeDelta = counters.likes[pet.id] || 0;
      const dlDelta = counters.downloads[pet.id] || 0;
      byId.set(pet.id, {
        ...pet,
        likes: Math.max(0, pet.likes + (pet.official || !cloudEnabled ? likeDelta : 0)),
        downloads: pet.downloads + (pet.official || !cloudEnabled ? dlDelta : 0),
      });
    }
  }

  return { pets: Array.from(byId.values()), cloudEnabled };
}

export interface PublishPetPayload {
  slug: string;
  name: string;
  author: string;
  description: string;
  kind: PetKind;
  voice: string;
  nestStyle: string;
  gait: string;
  actionsCount: number;
  tomlText?: string;
  sheetJson?: string;
  sheetFilename?: string;
  sheetBytes?: Uint8Array;
  previewDataUrl?: string | null;
}

export async function publishMarketplacePet(
  payload: PublishPetPayload,
  cloudEnabled: boolean,
): Promise<{ pet: MarketplacePet; savedToCloud: boolean }> {
  const slug = sanitizeSlug(payload.slug || payload.name);

  if (cloudEnabled) {
    const sheetBase64 = payload.sheetBytes ? bytesToBase64(payload.sheetBytes) : undefined;
    const res = await fetch('/api/pets', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        slug,
        name: payload.name,
        author: payload.author,
        description: payload.description,
        kind: payload.kind,
        voice: payload.voice,
        nestStyle: payload.nestStyle,
        gait: payload.gait,
        actionsCount: payload.actionsCount,
        tomlText: payload.tomlText,
        sheetJson: payload.sheetJson,
        sheetFilename: payload.sheetFilename,
        sheetBase64,
        previewBase64: payload.previewDataUrl ?? undefined,
      }),
    });
    const json = (await res.json()) as { pet?: MarketplacePet; error?: string };
    if (!res.ok || !json.pet) {
      throw new Error(json.error || `Publish failed (${res.status})`);
    }
    return { pet: json.pet, savedToCloud: true };
  }

  // Local instant preview mode (before Supabase is linked on Vercel)
  const id = `${slug}-${Date.now().toString(36).slice(-4)}`;
  const sheetDataUrl =
    payload.sheetBytes && payload.kind === 'sheet'
      ? `data:image/png;base64,${bytesToBase64(payload.sheetBytes)}`
      : undefined;

  const localPet: MarketplacePet = {
    id,
    slug,
    name: payload.name,
    author: payload.author || 'Community',
    description: payload.description,
    kind: payload.kind,
    voice: payload.voice,
    nestStyle: payload.nestStyle,
    gait: payload.gait,
    actionsCount: payload.actionsCount,
    tomlText: payload.tomlText,
    sheetJson: payload.sheetJson,
    sheetFilename: payload.sheetFilename,
    sheetDataUrl,
    previewUrl: payload.previewDataUrl ?? undefined,
    likes: 1,
    downloads: 0,
    createdAt: new Date().toISOString(),
    official: false,
  };

  const existing = readLocalPets();
  writeLocalPets([localPet, ...existing]);
  return { pet: localPet, savedToCloud: false };
}

export async function togglePetLike(
  pet: MarketplacePet,
  cloudEnabled: boolean,
): Promise<{ liked: boolean; likes: number }> {
  const likedIds = getLikedIds();
  const wasLiked = likedIds.has(pet.id);
  const delta = wasLiked ? -1 : 1;
  if (wasLiked) likedIds.delete(pet.id);
  else likedIds.add(pet.id);
  saveLikedIds(likedIds);

  if (cloudEnabled && !pet.official) {
    try {
      const res = await fetch(`/api/pets/${encodeURIComponent(pet.id)}/like`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ delta }),
      });
      if (res.ok) {
        const data = (await res.json()) as { likes?: number | null };
        if (typeof data.likes === 'number') {
          return { liked: !wasLiked, likes: data.likes };
        }
      }
    } catch {
      // Fallback to optimistic count
    }
  } else {
    const counters = readCounters();
    counters.likes[pet.id] = (counters.likes[pet.id] || 0) + delta;
    writeCounters(counters);
  }

  return { liked: !wasLiked, likes: Math.max(0, pet.likes + delta) };
}

export async function downloadPetPack(pet: MarketplacePet, cloudEnabled: boolean): Promise<number> {
  const blob = await buildPetZip(pet);
  const slug = sanitizeSlug(pet.slug || pet.id);
  triggerBlobDownload(blob, `${slug}-pawcursor-pet.zip`);

  if (cloudEnabled && !pet.official) {
    try {
      const res = await fetch(`/api/pets/${encodeURIComponent(pet.id)}/download`, { method: 'POST' });
      if (res.ok) {
        const data = (await res.json()) as { downloads?: number | null };
        if (typeof data.downloads === 'number') return data.downloads;
      }
    } catch {
      // Ignore network hiccup
    }
  } else {
    const counters = readCounters();
    counters.downloads[pet.id] = (counters.downloads[pet.id] || 0) + 1;
    writeCounters(counters);
  }

  return pet.downloads + 1;
}

export class AdminAuthError extends Error {
  constructor(message = 'Admin authentication required.') {
    super(message);
    this.name = 'AdminAuthError';
  }
}

export interface AdminSessionStatus {
  configured: boolean;
  authenticated: boolean;
  apiAvailable: boolean;
}

export async function fetchAdminSession(): Promise<AdminSessionStatus> {
  try {
    const res = await fetch('/api/admin/session', {
      method: 'GET',
      credentials: 'same-origin',
    });
    if (!res.ok) {
      return { configured: false, authenticated: false, apiAvailable: false };
    }
    const data = (await res.json()) as { configured?: boolean; authenticated?: boolean };
    return {
      configured: Boolean(data.configured),
      authenticated: Boolean(data.authenticated),
      apiAvailable: true,
    };
  } catch {
    return { configured: false, authenticated: false, apiAvailable: false };
  }
}

export async function loginAdminSession(secret: string): Promise<void> {
  const res = await fetch('/api/admin/session', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ secret }),
  });
  const data = (await res.json().catch(() => ({}))) as { error?: string; authenticated?: boolean };
  if (!res.ok || !data.authenticated) {
    throw new Error(data.error || `Login failed (${res.status})`);
  }
}

export async function logoutAdminSession(): Promise<void> {
  try {
    await fetch('/api/admin/session', {
      method: 'DELETE',
      credentials: 'same-origin',
    });
  } catch {
    // Ignore network error on logout
  }
}

export interface UpdatePetPayload {
  name?: string;
  author?: string;
  description?: string;
  voice?: string;
  nestStyle?: string;
  gait?: string;
  actionsCount?: number;
  tomlText?: string;
  sheetJson?: string;
  previewBase64?: string | null;
}

export async function updateMarketplacePet(
  pet: MarketplacePet,
  patch: UpdatePetPayload,
  cloudEnabled: boolean,
): Promise<MarketplacePet> {
  if (cloudEnabled) {
    const res = await fetch(`/api/pets/${encodeURIComponent(pet.id)}`, {
      method: 'PATCH',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        name: patch.name,
        author: patch.author,
        description: patch.description,
        voice: patch.voice,
        nestStyle: patch.nestStyle,
        gait: patch.gait,
        actionsCount: patch.actionsCount,
        tomlText: patch.tomlText,
        sheetJson: patch.sheetJson,
        previewBase64: patch.previewBase64 ?? undefined,
      }),
    });
    const data = (await res.json().catch(() => ({}))) as { pet?: MarketplacePet; error?: string };
    if (res.status === 401) {
      throw new AdminAuthError(data.error || 'Admin session expired.');
    }
    if (!res.ok || !data.pet) {
      throw new Error(data.error || `Update failed (${res.status})`);
    }
    return data.pet;
  }

  const updated: MarketplacePet = {
    ...pet,
    name: patch.name?.trim() || pet.name,
    author: patch.author?.trim() || 'Community',
    description: patch.description !== undefined ? patch.description.trim() : pet.description,
    voice: patch.voice || pet.voice,
    nestStyle: patch.nestStyle || pet.nestStyle,
    gait: patch.gait || pet.gait,
    actionsCount: patch.actionsCount ?? pet.actionsCount,
    tomlText: patch.tomlText ?? pet.tomlText,
    sheetJson: patch.sheetJson ?? pet.sheetJson,
    previewUrl: patch.previewBase64 ?? pet.previewUrl,
  };
  const nextList = readLocalPets().map((item) => (item.id === pet.id ? updated : item));
  writeLocalPets(nextList);
  return updated;
}

export async function deleteMarketplacePet(
  pet: MarketplacePet,
  cloudEnabled: boolean,
): Promise<void> {
  if (cloudEnabled) {
    const res = await fetch(`/api/pets/${encodeURIComponent(pet.id)}`, {
      method: 'DELETE',
      credentials: 'same-origin',
    });
    const data = (await res.json().catch(() => ({}))) as { error?: string };
    if (res.status === 401) {
      throw new AdminAuthError(data.error || 'Admin session expired.');
    }
    if (!res.ok) {
      throw new Error(data.error || `Delete failed (${res.status})`);
    }
    return;
  }

  const nextList = readLocalPets().filter((item) => item.id !== pet.id);
  writeLocalPets(nextList);
}
