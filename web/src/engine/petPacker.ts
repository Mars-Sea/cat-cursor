import { deflateSync, inflateSync, strToU8, unzipSync, zipSync } from 'fflate';
import type { MarketplacePet } from '../types/pet';

/** Converts a base64 or data URL into raw bytes. */
export function dataUrlToBytes(dataUrl: string): Uint8Array {
  const idx = dataUrl.indexOf(',');
  const b64 = idx >= 0 ? dataUrl.slice(idx + 1) : dataUrl;
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

/** Fetches the image bytes of a spritesheet pet (from data URL or remote Storage URL). */
export async function loadPetSheetBytes(pet: MarketplacePet): Promise<Uint8Array | null> {
  if (pet.sheetDataUrl) {
    return dataUrlToBytes(pet.sheetDataUrl);
  }
  if (pet.sheetUrl) {
    const res = await fetch(pet.sheetUrl);
    if (!res.ok) throw new Error(`Failed to fetch spritesheet (${res.status})`);
    return new Uint8Array(await res.arrayBuffer());
  }
  return null;
}

/**
 * Builds a ready-to-install Cat Cursor pet folder inside a `.zip` archive:
 *   `<slug>/pet.toml`   (rig pack)
 *   `<slug>/pet.json` + `<slug>/<spritesheetPath>`   (sprite pack)
 * Drop the unzipped folder into macOS/Windows Cat Cursor pets folder!
 */
export async function buildPetZip(pet: MarketplacePet): Promise<Blob> {
  const folder = sanitizeSlug(pet.slug || pet.id || 'custom-pet');
  const entries: Record<string, Uint8Array> = {};

  if (pet.kind === 'rig' && pet.tomlText) {
    entries[`${folder}/pet.toml`] = strToU8(pet.tomlText);
  } else if (pet.kind === 'sheet' && pet.sheetJson) {
    const filename = pet.sheetFilename || extractSheetFilename(pet.sheetJson) || 'spritesheet.png';
    entries[`${folder}/pet.json`] = strToU8(pet.sheetJson);
    const bytes = await loadPetSheetBytes(pet);
    if (bytes) {
      entries[`${folder}/${filename}`] = bytes;
    }
  } else {
    throw new Error('Missing pet payload');
  }

  const readme = [
    `# ${pet.name} (${folder})`,
    '',
    'Install into PawCursor:',
    '- macOS: ~/Library/Application Support/Cat Cursor/pets/',
    '- Windows: %APPDATA%\\Cat Cursor\\pets\\',
    '',
    `Copy the "${folder}" folder into the pets directory above. PawCursor detects it automatically within 1 second.`,
  ].join('\n');
  entries[`${folder}/README-INSTALL.txt`] = strToU8(readme);

  const zipped = zipSync(entries, { level: 6 });
  return new Blob([zipped as unknown as BlobPart], { type: 'application/zip' });
}

export function triggerBlobDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export interface UnpackedUpload {
  idHint: string;
  kind: 'rig' | 'sheet';
  tomlText?: string;
  sheetJson?: string;
  sheetFilename?: string;
  sheetBytes?: Uint8Array;
}

/** Reads dropped files (.toml, .json + .png/.webp, or a .zip archive) into a pet pack. */
export async function unpackDroppedFiles(files: FileList | File[]): Promise<UnpackedUpload> {
  const list = Array.from(files);
  if (list.length === 0) throw new Error('No files selected');

  // Case 1: single .zip archive
  const zipFile = list.find((f) => f.name.toLowerCase().endsWith('.zip'));
  if (zipFile) {
    const raw = new Uint8Array(await zipFile.arrayBuffer());
    const entries = unzipSync(raw);
    const paths = Object.keys(entries).filter((p) => !p.includes('__MACOSX') && !p.endsWith('/'));
    const tomlPath = paths.find((p) => p.toLowerCase().endsWith('pet.toml'));
    if (tomlPath) {
      const folder = folderFromZipPath(tomlPath, zipFile.name);
      return {
        idHint: folder,
        kind: 'rig',
        tomlText: new TextDecoder().decode(entries[tomlPath]),
      };
    }
    const jsonPath = paths.find((p) => p.toLowerCase().endsWith('pet.json'));
    if (jsonPath) {
      const folder = folderFromZipPath(jsonPath, zipFile.name);
      const sheetJson = new TextDecoder().decode(entries[jsonPath]);
      const expectedName = extractSheetFilename(sheetJson);
      const imgPath =
        paths.find((p) => expectedName && p.endsWith(`/${expectedName}`)) ||
        paths.find((p) => expectedName && p === expectedName) ||
        paths.find((p) => /\.(png|webp)$/i.test(p));
      if (!imgPath) {
        throw new Error(`pet.json requires ${expectedName || 'a PNG/WebP spritesheet'} inside the zip`);
      }
      return {
        idHint: folder,
        kind: 'sheet',
        sheetJson,
        sheetFilename: imgPath.split('/').pop() || expectedName || 'spritesheet.png',
        sheetBytes: entries[imgPath],
      };
    }
    throw new Error('Zip archive does not contain pet.toml or pet.json');
  }

  // Case 2: direct pet.toml file
  const tomlFile = list.find((f) => f.name.toLowerCase().endsWith('.toml'));
  if (tomlFile) {
    const rel = (tomlFile as File & { webkitRelativePath?: string }).webkitRelativePath || '';
    const idHint = rel ? sanitizeSlug(rel.split('/')[0]) : sanitizeSlug(tomlFile.name.replace(/\.toml$/i, ''));
    return {
      idHint: idHint === 'pet' ? 'my-pet' : idHint,
      kind: 'rig',
      tomlText: await tomlFile.text(),
    };
  }

  // Case 3: pet.json + PNG/WebP image
  const jsonFile = list.find((f) => f.name.toLowerCase().endsWith('.json'));
  const imgFile = list.find((f) => /\.(png|webp)$/i.test(f.name));
  if (jsonFile && imgFile) {
    const rel = (jsonFile as File & { webkitRelativePath?: string }).webkitRelativePath || '';
    const idHint = rel ? sanitizeSlug(rel.split('/')[0]) : 'my-sprite-pet';
    return {
      idHint,
      kind: 'sheet',
      sheetJson: await jsonFile.text(),
      sheetFilename: imgFile.name,
      sheetBytes: new Uint8Array(await imgFile.arrayBuffer()),
    };
  }

  throw new Error('Please upload pet.toml, a .zip pet pack, or both pet.json and its PNG/WebP spritesheet.');
}

function folderFromZipPath(entryPath: string, zipName: string): string {
  const parts = entryPath.split('/').filter(Boolean);
  if (parts.length >= 2) return sanitizeSlug(parts[parts.length - 2]);
  return sanitizeSlug(zipName.replace(/\.zip$/i, ''));
}

export function extractSheetFilename(jsonText: string): string | null {
  try {
    const parsed = JSON.parse(jsonText) as { spritesheetPath?: string };
    return typeof parsed.spritesheetPath === 'string' ? parsed.spritesheetPath : null;
  } catch {
    return null;
  }
}

export function sanitizeSlug(raw: string): string {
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

/** Encodes a pet.toml into a URL-safe deflate-compressed token so users can share rig pets via a link. */
export function encodeTomlShareLink(id: string, tomlText: string): string {
  const payload = JSON.stringify({ id, toml: tomlText });
  const compressed = deflateSync(strToU8(payload), { level: 9 });
  const b64 = bytesToBase64(compressed).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  const url = new URL(window.location.href);
  url.search = '';
  url.hash = `share=${b64}`;
  return url.toString();
}

export function decodeTomlShareHash(hash: string): { id: string; toml: string } | null {
  const match = hash.match(/share=([A-Za-z0-9_-]+)/);
  if (!match) return null;
  try {
    const b64 = match[1].replace(/-/g, '+').replace(/_/g, '/');
    const pad = b64.length % 4 ? '='.repeat(4 - (b64.length % 4)) : '';
    const bytes = dataUrlToBytes(b64 + pad);
    const json = new TextDecoder().decode(inflateSync(bytes));
    const parsed = JSON.parse(json) as { id?: string; toml?: string };
    if (typeof parsed.toml === 'string' && parsed.toml.length > 0) {
      return { id: sanitizeSlug(parsed.id || 'shared-pet'), toml: parsed.toml };
    }
    return null;
  } catch {
    return null;
  }
}
