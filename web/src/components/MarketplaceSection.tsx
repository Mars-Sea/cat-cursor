import { useMemo, useState } from 'react';
import { Download, Heart, LogOut, Pencil, Search, ShieldCheck, Trash2 } from 'lucide-react';
import { COPY, type Lang } from '../i18n/translations';
import type { WasmPetEngine } from '../engine/wasmEngine';
import type { MarketplacePet, PetKind } from '../types/pet';
import { PetStickerPreview } from './PetStickerPreview';

interface Props {
  lang: Lang;
  engine: WasmPetEngine | null;
  pets: MarketplacePet[];
  activePetId: string;
  likedIds: Set<string>;
  isAdmin: boolean;
  onTryPet: (pet: MarketplacePet) => void;
  onDownloadPet: (pet: MarketplacePet) => void;
  onToggleLike: (pet: MarketplacePet) => void;
  onInspectPet: (pet: MarketplacePet, editMode?: boolean) => void;
  onDeletePet: (pet: MarketplacePet) => Promise<void>;
  onAdminLogout: () => void;
}

export function MarketplaceSection({
  lang,
  engine,
  pets,
  activePetId,
  likedIds,
  isAdmin,
  onTryPet,
  onDownloadPet,
  onToggleLike,
  onInspectPet,
  onDeletePet,
  onAdminLogout,
}: Props) {
  const t = COPY[lang].market;
  const tAdmin = COPY[lang].admin;
  const [query, setQuery] = useState('');
  const [kindFilter, setKindFilter] = useState<'all' | PetKind>('all');
  const [sortBy, setSortBy] = useState<'popular' | 'newest' | 'downloads'>('popular');
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [pendingDeleteId, setPendingDeleteId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = pets.filter((pet) => {
      if (kindFilter !== 'all' && pet.kind !== kindFilter) return false;
      if (!q) return true;
      return (
        pet.name.toLowerCase().includes(q) ||
        pet.slug.toLowerCase().includes(q) ||
        pet.author.toLowerCase().includes(q) ||
        pet.description.toLowerCase().includes(q)
      );
    });
    return [...list].sort((a, b) => {
      if (sortBy === 'newest') return new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime();
      if (sortBy === 'downloads') return b.downloads - a.downloads;
      return b.likes - a.likes || b.downloads - a.downloads;
    });
  }, [pets, query, kindFilter, sortBy]);

  return (
    <section className="mx-auto min-h-[calc(100dvh-108px)] max-w-6xl px-5 py-8 sm:px-8 sm:py-10">
      {isAdmin && (
        <div className="mb-5 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--success)]/25 bg-[var(--success-soft)] px-4 py-2.5 type-sm text-[var(--success)]">
          <div className="flex items-center gap-2 font-medium">
            <ShieldCheck className="h-4 w-4 shrink-0" />
            <span>{tAdmin.bannerText}</span>
          </div>
          <button
            type="button"
            onClick={onAdminLogout}
            className="inline-flex items-center gap-1 rounded-full border border-[var(--success)]/30 bg-[var(--bg-surface)] px-3 py-1 text-xs font-semibold text-[var(--success)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
          >
            <LogOut className="h-3 w-3" />
            <span>{tAdmin.logoutBtn}</span>
          </button>
        </div>
      )}

      {/* Compact single-row filter toolbar */}
      <div className="flex flex-col gap-3 pb-6 sm:flex-row sm:items-center sm:justify-between">
        <div className="relative flex-1 sm:max-w-xs">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[var(--text-secondary)]" />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.searchPlaceholder}
            className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-surface)] py-2 pr-3 pl-9 type-sm text-[var(--text-primary)] outline-none transition-colors duration-150 focus:border-[var(--accent)]"
          />
        </div>

        <div className="flex max-w-full flex-wrap items-center gap-2.5">
          <div
            role="tablist"
            aria-label="Format filter"
            className="inline-flex divide-x divide-[var(--border-hairline)] overflow-hidden rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-surface)] type-sm"
          >
            {(
              [
                ['all', t.filterAll],
                ['rig', t.filterRig],
                ['sheet', t.filterSheet],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={kindFilter === value}
                onClick={() => setKindFilter(value)}
                className={`px-3 py-1.5 font-medium transition-colors duration-150 ${
                  kindFilter === value
                    ? 'bg-[var(--text-primary)] text-white'
                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as 'popular' | 'newest' | 'downloads')}
            aria-label="Sort"
            className="rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1.5 type-sm font-medium text-[var(--text-primary)] outline-none transition-colors duration-150 focus:border-[var(--accent)]"
          >
            <option value="popular">{t.sortPopular}</option>
            <option value="newest">{t.sortNewest}</option>
            <option value="downloads">{t.sortDownloads}</option>
          </select>
        </div>
      </div>

      {/* Clean visual pet gallery */}
      {filtered.length === 0 ? (
        <div className="py-20 text-center type-body text-[var(--text-secondary)]">{t.empty}</div>
      ) : (
        <div className="grid grid-cols-1 gap-5 sm:grid-cols-2 lg:grid-cols-4">
          {filtered.map((pet) => {
            const isActive = pet.id === activePetId;
            const liked = likedIds.has(pet.id);
            const previewMode: 2 | 3 = hoveredId === pet.id ? 2 : 3;

            return (
              <article
                key={pet.id}
                onMouseEnter={() => setHoveredId(pet.id)}
                onMouseLeave={() => setHoveredId((prev) => (prev === pet.id ? null : prev))}
                className={`flex flex-col overflow-hidden rounded-2xl border bg-[var(--bg-surface)] transition-colors duration-150 ${
                  isActive ? 'border-[var(--accent)]' : 'border-[var(--border-hairline)] hover:border-[var(--border-strong)]'
                }`}
              >
                <button
                  type="button"
                  onClick={() => onInspectPet(pet)}
                  className="studio-dot-grid flex h-48 w-full items-center justify-center p-4"
                >
                  <PetStickerPreview
                    engine={engine}
                    pet={pet}
                    mode={previewMode}
                    sizePx={260}
                    className="h-36 w-36 transition-transform duration-200"
                  />
                </button>

                <div className="p-4">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <button
                        type="button"
                        onClick={() => onInspectPet(pet)}
                        className="type-body block truncate text-left font-bold text-[var(--text-primary)] transition-colors duration-150 hover:text-[var(--accent)]"
                      >
                        {pet.name}
                      </button>
                      <p className="type-sm truncate tabular-nums text-[var(--text-secondary)]">
                        {pet.author} · {pet.downloads} {t.downloadsUnit}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => onToggleLike(pet)}
                      aria-label="Like"
                      className={`inline-flex shrink-0 items-center gap-1 rounded-lg px-2 py-1 type-sm tabular-nums transition-colors duration-150 ${
                        liked
                          ? 'font-semibold text-[var(--accent)]'
                          : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
                      }`}
                    >
                      <Heart className={`h-4 w-4 ${liked ? 'fill-current' : ''}`} />
                      <span>{pet.likes}</span>
                    </button>
                  </div>

                  <div className="mt-3.5 flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onTryPet(pet)}
                      className={`flex-1 rounded-lg px-3 py-1.5 type-sm font-semibold transition-colors duration-150 ${
                        isActive
                          ? 'bg-[var(--text-primary)] text-white'
                          : 'bg-[var(--accent-soft)] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-white'
                      }`}
                    >
                      {isActive ? t.trying : t.tryNow}
                    </button>
                    <button
                      type="button"
                      onClick={() => onDownloadPet(pet)}
                      title={t.downloadZip}
                      aria-label={t.downloadZip}
                      className="inline-flex items-center justify-center rounded-lg border border-[var(--border-hairline)] p-1.5 text-[var(--text-primary)] transition-colors duration-150 hover:border-[var(--border-strong)] hover:bg-[var(--bg-subtle)]"
                    >
                      <Download className="h-4 w-4" />
                    </button>
                  </div>

                  {isAdmin && !pet.official && (
                    <div className="mt-2.5 flex items-center gap-1.5 border-t border-[var(--border-hairline)] pt-2.5 text-xs">
                      {pendingDeleteId === pet.id ? (
                        <>
                          <button
                            type="button"
                            disabled={deletingId === pet.id}
                            onClick={async () => {
                              setDeletingId(pet.id);
                              try {
                                await onDeletePet(pet);
                              } finally {
                                setDeletingId(null);
                                setPendingDeleteId(null);
                              }
                            }}
                            className="flex-1 rounded-lg bg-[var(--danger)] px-2.5 py-1 font-semibold text-white transition-opacity duration-150 hover:opacity-90 disabled:opacity-50"
                          >
                            {deletingId === pet.id ? tAdmin.deleting : tAdmin.confirmDelete}
                          </button>
                          <button
                            type="button"
                            disabled={deletingId === pet.id}
                            onClick={() => setPendingDeleteId(null)}
                            className="rounded-lg border border-[var(--border-hairline)] px-2.5 py-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                          >
                            {tAdmin.cancel}
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            onClick={() => onInspectPet(pet, true)}
                            className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg border border-[var(--border-hairline)] px-2.5 py-1 font-medium text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                          >
                            <Pencil className="h-3 w-3" />
                            <span>{tAdmin.editBtn}</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => setPendingDeleteId(pet.id)}
                            className="inline-flex items-center justify-center gap-1 rounded-lg border border-[var(--danger)]/35 px-2.5 py-1 font-medium text-[var(--danger)] transition-colors duration-150 hover:bg-[var(--danger-soft)]"
                          >
                            <Trash2 className="h-3 w-3" />
                            <span>{tAdmin.deleteBtn}</span>
                          </button>
                        </>
                      )}
                    </div>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
