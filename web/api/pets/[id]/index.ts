import type { VercelRequest, VercelResponse } from '@vercel/node';
import { isAdminAuthenticated, isAdminConfigured } from '../../_lib/adminAuth.js';
import { getSupabase, isCloudConfigured, rowToApiPet, type DbPetRow } from '../../_lib/supabase.js';

const MAX_TOML_BYTES = 256 * 1024;
const MAX_PREVIEW_BYTES = 512 * 1024;
const ALLOWED_NESTS = new Set(['cushion', 'box', 'basket', 'grass', 'cloud', 'pad']);
const ALLOWED_GAITS = new Set(['step', 'hop', 'float', 'glide']);

function decodeBase64Data(raw: string): Buffer {
  const idx = raw.indexOf(',');
  return Buffer.from(idx >= 0 ? raw.slice(idx + 1) : raw, 'base64');
}

function isPngOrWebp(buf: Buffer): 'image/png' | 'image/webp' | null {
  if (buf.length < 12) return null;
  if (buf[0] === 0x89 && buf[1] === 0x50 && buf[2] === 0x4e && buf[3] === 0x47) return 'image/png';
  if (buf.subarray(0, 4).toString('ascii') === 'RIFF' && buf.subarray(8, 12).toString('ascii') === 'WEBP') {
    return 'image/webp';
  }
  return null;
}

function extractPetAssetPath(url: string | null): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    const marker = '/storage/v1/object/public/pet-assets/';
    const idx = parsed.pathname.indexOf(marker);
    if (idx < 0) return null;
    const rel = decodeURIComponent(parsed.pathname.slice(idx + marker.length)).replace(/^\/+/, '');
    if (!rel || rel.includes('..')) return null;
    return rel;
  } catch {
    return null;
  }
}

export default async function handler(req: VercelRequest, res: VercelResponse) {
  res.setHeader('Cache-Control', 'no-store');

  if (req.method !== 'PATCH' && req.method !== 'DELETE') {
    return res.status(405).json({ error: 'Method not allowed' });
  }

  if (!isAdminConfigured()) {
    return res.status(503).json({ error: 'ADMIN_SECRET is not configured on the server.' });
  }
  if (!isAdminAuthenticated(req)) {
    return res.status(401).json({ error: 'Admin authentication required.' });
  }

  if (!isCloudConfigured()) {
    return res.status(503).json({ error: 'Cloud marketplace storage (Supabase) is not configured.' });
  }
  const supabase = getSupabase()!;

  const id = typeof req.query.id === 'string' ? req.query.id.trim() : '';
  if (!id) {
    return res.status(400).json({ error: 'Missing pet id.' });
  }

  const { data: existingRow, error: fetchErr } = await supabase
    .from('marketplace_pets')
    .select('*')
    .eq('id', id)
    .maybeSingle();

  if (fetchErr) {
    return res.status(500).json({ error: fetchErr.message });
  }
  if (!existingRow) {
    return res.status(404).json({ error: 'Pet not found.' });
  }
  const existing = existingRow as DbPetRow;

  if (req.method === 'DELETE') {
    const { error: deleteErr } = await supabase.from('marketplace_pets').delete().eq('id', id);
    if (deleteErr) {
      return res.status(500).json({ error: deleteErr.message });
    }

    const assetPaths = Array.from(
      new Set(
        [extractPetAssetPath(existing.sheet_url), extractPetAssetPath(existing.preview_url)].filter(
          (p): p is string => Boolean(p),
        ),
      ),
    );
    if (assetPaths.length > 0) {
      await supabase.storage.from('pet-assets').remove(assetPaths);
    }

    return res.status(200).json({ cloud: true, deletedId: id, cleanedAssets: assetPaths });
  }

  // PATCH: update metadata and/or config source
  const body = (req.body ?? {}) as Record<string, unknown>;
  const updates: Record<string, unknown> = {};

  if (body.name !== undefined) {
    const name = String(body.name).trim().slice(0, 24);
    if (!name) {
      return res.status(400).json({ error: 'Pet name is required (1 to 24 characters).' });
    }
    updates.name = name;
  }

  if (body.author !== undefined) {
    const author = String(body.author).trim().slice(0, 32) || 'Community';
    updates.author = author;
  }

  if (body.description !== undefined) {
    updates.description = String(body.description).trim().slice(0, 240);
  }

  if (body.voice !== undefined) {
    const voice = String(body.voice).trim().slice(0, 8);
    if (voice) updates.voice = voice;
  }

  if (body.nestStyle !== undefined && ALLOWED_NESTS.has(String(body.nestStyle))) {
    updates.nest_style = String(body.nestStyle);
  }

  if (body.gait !== undefined && ALLOWED_GAITS.has(String(body.gait))) {
    updates.gait = String(body.gait);
  }

  if (body.actionsCount !== undefined) {
    const n = Number(body.actionsCount);
    if (Number.isFinite(n)) {
      updates.actions_count = Math.min(Math.max(Math.trunc(n), 0), 64);
    }
  }

  if (existing.kind === 'rig' && body.tomlText !== undefined) {
    const rawToml = String(body.tomlText || '');
    if (!rawToml || Buffer.byteLength(rawToml, 'utf8') > MAX_TOML_BYTES) {
      return res.status(400).json({ error: 'pet.toml is missing or exceeds 256 KB.' });
    }
    if (!rawToml.includes('format') || !rawToml.includes('[colors]')) {
      return res.status(400).json({ error: 'pet.toml must include format = 1 and [colors].' });
    }
    updates.toml_text = rawToml;
  }

  if (existing.kind === 'sheet' && body.sheetJson !== undefined) {
    const rawJson = String(body.sheetJson || '');
    if (!rawJson || Buffer.byteLength(rawJson, 'utf8') > MAX_TOML_BYTES) {
      return res.status(400).json({ error: 'pet.json is missing or exceeds 256 KB.' });
    }
    let parsed: { spritesheetPath?: string };
    try {
      parsed = JSON.parse(rawJson) as { spritesheetPath?: string };
    } catch {
      return res.status(400).json({ error: 'pet.json is not valid JSON.' });
    }
    updates.sheet_json = rawJson;
    if (typeof parsed.spritesheetPath === 'string' && !parsed.spritesheetPath.includes('/')) {
      updates.sheet_filename = parsed.spritesheetPath;
    }
  }

  if (typeof body.previewBase64 === 'string' && body.previewBase64.length > 0) {
    const prevBuf = decodeBase64Data(body.previewBase64);
    const prevMime = isPngOrWebp(prevBuf);
    if (prevMime && prevBuf.length <= MAX_PREVIEW_BYTES) {
      const prevPath = `previews/${id}.png`;
      const up = await supabase.storage.from('pet-assets').upload(prevPath, prevBuf, {
        contentType: prevMime,
        upsert: true,
      });
      if (!up.error) {
        const publicUrl = supabase.storage.from('pet-assets').getPublicUrl(prevPath).data.publicUrl;
        updates.preview_url = `${publicUrl}?v=${Date.now()}`;
      }
    }
  }

  if (Object.keys(updates).length === 0) {
    return res.status(200).json({ cloud: true, pet: rowToApiPet(existing) });
  }

  const { data: updatedRow, error: updateErr } = await supabase
    .from('marketplace_pets')
    .update(updates)
    .eq('id', id)
    .select('*')
    .single();

  if (updateErr || !updatedRow) {
    return res.status(500).json({ error: updateErr?.message || 'Failed to update pet.' });
  }

  return res.status(200).json({ cloud: true, pet: rowToApiPet(updatedRow as DbPetRow) });
}
