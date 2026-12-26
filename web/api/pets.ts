import type { VercelRequest, VercelResponse } from '@vercel/node';
import crypto from 'node:crypto';
import { getSupabase, isCloudConfigured, rowToApiPet, type DbPetRow } from './_lib/supabase.js';

const MAX_TOML_BYTES = 256 * 1024;
const MAX_IMAGE_BYTES = 3_500_000;
const ALLOWED_NESTS = new Set(['cushion', 'box', 'basket', 'grass', 'cloud', 'pad']);
const ALLOWED_GAITS = new Set(['step', 'hop', 'float', 'glide']);

function sanitizeSlug(raw: string): string {
  const cleaned = raw
    .toLowerCase()
    .trim()
    .replace(/[^a-z0-9-_]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 36);
  if (!cleaned || cleaned === 'black' || cleaned === 'orange') {
    return cleaned ? `${cleaned}-custom` : 'custom-pet';
  }
  return cleaned;
}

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

export default async function handler(req: VercelRequest, res: VercelResponse) {
  res.setHeader('Cache-Control', 'no-store');

  if (req.method === 'GET') {
    const supabase = getSupabase();
    if (!supabase) {
      return res.status(200).json({ cloud: false, pets: [] });
    }

    const q = typeof req.query.q === 'string' ? req.query.q.trim() : '';
    const kind = typeof req.query.kind === 'string' ? req.query.kind : 'all';
    const sort = typeof req.query.sort === 'string' ? req.query.sort : 'popular';
    const limit = Math.min(Math.max(Number(req.query.limit) || 60, 1), 100);

    let query = supabase.from('marketplace_pets').select('*').limit(limit);
    if (kind === 'rig' || kind === 'sheet') {
      query = query.eq('kind', kind);
    }
    if (q) {
      const safe = q.replace(/[%_,]/g, '');
      if (safe) {
        query = query.or(`name.ilike.%${safe}%,author.ilike.%${safe}%,description.ilike.%${safe}%,slug.ilike.%${safe}%`);
      }
    }
    if (sort === 'newest') {
      query = query.order('created_at', { ascending: false });
    } else if (sort === 'downloads') {
      query = query.order('downloads', { ascending: false }).order('created_at', { ascending: false });
    } else {
      query = query.order('likes', { ascending: false }).order('downloads', { ascending: false });
    }

    const { data, error } = await query;
    if (error) {
      return res.status(500).json({ error: error.message });
    }
    const pets = ((data ?? []) as DbPetRow[]).map(rowToApiPet);
    return res.status(200).json({ cloud: true, pets });
  }

  if (req.method === 'POST') {
    if (!isCloudConfigured()) {
      return res.status(503).json({
        error: 'Cloud marketplace storage (Supabase) is not configured yet.',
        cloud: false,
      });
    }
    const supabase = getSupabase()!;
    const body = (req.body ?? {}) as Record<string, unknown>;

    const kind = body.kind === 'sheet' ? 'sheet' : 'rig';
    const slug = sanitizeSlug(String(body.slug || body.name || 'pet'));
    const name = String(body.name || '').trim().slice(0, 24);
    const author = String(body.author || 'Community').trim().slice(0, 32) || 'Community';
    const description = String(body.description || '').trim().slice(0, 240);
    const voice = String(body.voice || (kind === 'sheet' ? 'HEY!' : 'MEOW!')).trim().slice(0, 8);
    const nestStyle = ALLOWED_NESTS.has(String(body.nestStyle)) ? String(body.nestStyle) : 'cushion';
    const gait = ALLOWED_GAITS.has(String(body.gait)) ? String(body.gait) : 'step';
    const actionsCount = Math.min(Math.max(Number(body.actionsCount) || 0, 0), 64);

    if (!name) {
      return res.status(400).json({ error: 'Pet name is required (1 to 24 characters).' });
    }

    const id = `${slug}-${crypto.randomBytes(3).toString('hex')}`;
    let tomlText: string | null = null;
    let sheetJson: string | null = null;
    let sheetFilename: string | null = null;
    let sheetUrl: string | null = null;
    let previewUrl: string | null = null;

    if (kind === 'rig') {
      const rawToml = String(body.tomlText || '');
      if (!rawToml || Buffer.byteLength(rawToml, 'utf8') > MAX_TOML_BYTES) {
        return res.status(400).json({ error: 'pet.toml is missing or exceeds 256 KB.' });
      }
      if (!rawToml.includes('format') || !rawToml.includes('[colors]')) {
        return res.status(400).json({ error: 'pet.toml must include format = 1 and [colors].' });
      }
      tomlText = rawToml;
    } else {
      const rawJson = String(body.sheetJson || '');
      const rawImg = String(body.sheetBase64 || '');
      if (!rawJson || Buffer.byteLength(rawJson, 'utf8') > MAX_TOML_BYTES) {
        return res.status(400).json({ error: 'pet.json is missing or exceeds 256 KB.' });
      }
      let parsed: { spritesheetPath?: string };
      try {
        parsed = JSON.parse(rawJson) as { spritesheetPath?: string };
      } catch {
        return res.status(400).json({ error: 'pet.json is not valid JSON.' });
      }
      const imgBuf = decodeBase64Data(rawImg);
      if (imgBuf.length === 0 || imgBuf.length > MAX_IMAGE_BYTES) {
        return res.status(400).json({ error: 'Spritesheet image is missing or exceeds 3.5 MB.' });
      }
      const mime = isPngOrWebp(imgBuf);
      if (!mime) {
        return res.status(400).json({ error: 'Spritesheet must be a valid PNG or WebP image.' });
      }
      const ext = mime === 'image/webp' ? 'webp' : 'png';
      sheetFilename =
        typeof parsed.spritesheetPath === 'string' && !parsed.spritesheetPath.includes('/')
          ? parsed.spritesheetPath
          : `spritesheet.${ext}`;
      const storagePath = `sheets/${id}.${ext}`;
      const upload = await supabase.storage.from('pet-assets').upload(storagePath, imgBuf, {
        contentType: mime,
        upsert: false,
      });
      if (upload.error) {
        return res.status(500).json({ error: `Storage upload failed: ${upload.error.message}` });
      }
      sheetUrl = supabase.storage.from('pet-assets').getPublicUrl(storagePath).data.publicUrl;
      sheetJson = rawJson;
    }

    if (typeof body.previewBase64 === 'string' && body.previewBase64.length > 0) {
      const prevBuf = decodeBase64Data(body.previewBase64);
      const prevMime = isPngOrWebp(prevBuf);
      if (prevMime && prevBuf.length <= 512 * 1024) {
        const prevPath = `previews/${id}.png`;
        const up = await supabase.storage.from('pet-assets').upload(prevPath, prevBuf, {
          contentType: prevMime,
          upsert: false,
        });
        if (!up.error) {
          previewUrl = supabase.storage.from('pet-assets').getPublicUrl(prevPath).data.publicUrl;
        }
      }
    }

    const { data, error } = await supabase
      .from('marketplace_pets')
      .insert({
        id,
        slug,
        name,
        author,
        description,
        kind,
        voice,
        nest_style: nestStyle,
        gait,
        actions_count: actionsCount,
        toml_text: tomlText,
        sheet_json: sheetJson,
        sheet_filename: sheetFilename,
        sheet_url: sheetUrl,
        preview_url: previewUrl,
      })
      .select('*')
      .single();

    if (error || !data) {
      return res.status(500).json({ error: error?.message || 'Failed to save pet.' });
    }

    return res.status(201).json({ cloud: true, pet: rowToApiPet(data as DbPetRow) });
  }

  return res.status(405).json({ error: 'Method not allowed' });
}
