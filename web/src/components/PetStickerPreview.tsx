import { useEffect, useState } from 'react';
import { loadPetSheetBytes } from '../engine/petPacker';
import type { WasmPetEngine } from '../engine/wasmEngine';
import type { MarketplacePet } from '../types/pet';

interface Props {
  engine: WasmPetEngine | null;
  pet: MarketplacePet;
  mode?: 0 | 1 | 2 | 3;
  sizePx?: number;
  className?: string;
  alt?: string;
}

/**
 * Renders a crisp die-cut sticker preview of any rig or sprite pet
 * using the shared offscreen WebGL2 renderer inside WasmPetEngine.
 */
export function PetStickerPreview({ engine, pet, mode = 3, sizePx = 280, className = '', alt }: Props) {
  const [src, setSrc] = useState<string | null>(pet.previewUrl && mode === 3 ? pet.previewUrl : null);

  useEffect(() => {
    let cancelled = false;
    if (pet.previewUrl && mode === 3 && !pet.tomlText) {
      setSrc(pet.previewUrl);
      return;
    }
    if (!engine) return;

    const run = async () => {
      const cacheKey = `${pet.id}:${pet.createdAt}`;
      if (pet.kind === 'rig' && pet.tomlText) {
        const rendered = engine.renderTomlPreview(pet.tomlText, mode, sizePx, cacheKey);
        if (!cancelled && rendered) setSrc(rendered);
        return;
      }
      if (pet.kind === 'sheet' && pet.sheetJson) {
        if (pet.previewUrl && mode === 3) {
          if (!cancelled) setSrc(pet.previewUrl);
          return;
        }
        try {
          const bytes = await loadPetSheetBytes(pet);
          if (!bytes || cancelled) return;
          const sheetMode: 0 | 1 | 2 = mode === 2 ? 2 : mode === 0 ? 0 : 1;
          const rendered = engine.renderSheetPreview(pet.sheetJson, bytes, sheetMode, sizePx, cacheKey);
          if (!cancelled && rendered) setSrc(rendered);
        } catch {
          if (!cancelled && pet.previewUrl) setSrc(pet.previewUrl);
        }
      }
    };

    void run();
    return () => {
      cancelled = true;
    };
  }, [engine, pet, mode, sizePx]);

  if (!src) {
    return (
      <div
        className={`flex items-center justify-center rounded-xl bg-[var(--bg-subtle)] text-[var(--text-secondary)] type-sm ${className}`}
        aria-label={alt || pet.name}
      >
        <span className="h-6 w-6 rounded-full border-2 border-[var(--border-strong)] border-t-[var(--accent)] animate-spin" />
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={alt || pet.name}
      draggable={false}
      className={`select-none object-contain ${className}`}
    />
  );
}
