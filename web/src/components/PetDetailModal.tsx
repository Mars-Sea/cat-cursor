import { useEffect, useState } from 'react';
import { Check, Copy, Download, Link2, MousePointerClick, Pencil, Save, Trash2, X } from 'lucide-react';
import { encodeTomlShareLink } from '../engine/petPacker';
import type { WasmPetEngine } from '../engine/wasmEngine';
import { COPY, type Lang } from '../i18n/translations';
import type { UpdatePetPayload } from '../services/marketplace';
import type { MarketplacePet, PetValidationResult } from '../types/pet';
import { PetStickerPreview } from './PetStickerPreview';

interface Props {
  lang: Lang;
  engine: WasmPetEngine | null;
  pet: MarketplacePet | null;
  isAdmin: boolean;
  initialEditMode?: boolean;
  onClose: () => void;
  onTryPet: (pet: MarketplacePet) => void;
  onDownloadPet: (pet: MarketplacePet) => void;
  onUpdatePet: (pet: MarketplacePet, patch: UpdatePetPayload) => Promise<void>;
  onDeletePet: (pet: MarketplacePet) => Promise<void>;
}

const MAC_PETS_PATH = '~/Library/Application Support/Cat Cursor/pets/';
const WIN_PETS_PATH = '%APPDATA%\\Cat Cursor\\pets\\';
const LINUX_PETS_PATH = '~/.local/share/pawcursor/pets/';

export function PetDetailModal({
  lang,
  engine,
  pet,
  isAdmin,
  initialEditMode = false,
  onClose,
  onTryPet,
  onDownloadPet,
  onUpdatePet,
  onDeletePet,
}: Props) {
  const t = COPY[lang];
  const [poseMode, setPoseMode] = useState<0 | 1 | 2 | 3>(3);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [meta, setMeta] = useState<PetValidationResult | null>(null);

  const [editing, setEditing] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [draftName, setDraftName] = useState('');
  const [draftAuthor, setDraftAuthor] = useState('');
  const [draftDesc, setDraftDesc] = useState('');
  const [draftSource, setDraftSource] = useState('');
  const [busyAction, setBusyAction] = useState<'save' | 'delete' | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    setPoseMode(3);
    setConfirmingDelete(false);
    setBusyAction(null);
    setActionError(null);
    if (!pet) {
      setMeta(null);
      setEditing(false);
      return;
    }
    setDraftName(pet.name);
    setDraftAuthor(pet.author);
    setDraftDesc(pet.description || '');
    setDraftSource(pet.kind === 'rig' ? pet.tomlText || '' : pet.sheetJson || '');
    setEditing(Boolean(initialEditMode && isAdmin && !pet.official));

    if (engine && pet.kind === 'rig' && pet.tomlText) {
      setMeta(engine.validateToml(pet.slug, pet.tomlText, false));
    } else {
      setMeta(null);
    }
  }, [pet, engine, initialEditMode, isAdmin]);

  useEffect(() => {
    if (!pet) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [pet, onClose]);

  if (!pet) return null;

  const copyText = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 2000);
    } catch {
      // Ignore
    }
  };

  const canManage = isAdmin && !pet.official;
  const desc = lang === 'en' && pet.descriptionEn ? pet.descriptionEn : pet.description;
  const nestName = t.market.nestNames[pet.nestStyle] || pet.nestStyle;
  const gaitName = t.market.gaitNames[pet.gait] || pet.gait;
  const sourceCode = pet.tomlText || pet.sheetJson || '';

  const handleSaveEdit = async () => {
    const cleanName = draftName.trim();
    if (!cleanName) {
      setActionError(lang === 'zh' ? '请填写宠物名称' : 'Pet name is required.');
      return;
    }
    setActionError(null);
    const patch: UpdatePetPayload = {
      name: cleanName,
      author: draftAuthor.trim() || 'Community',
      description: draftDesc.trim(),
    };

    if (pet.kind === 'rig') {
      const sourceChanged = draftSource !== (pet.tomlText || '');
      if (sourceChanged) {
        if (engine) {
          const check = engine.validateToml(pet.slug, draftSource, true);
          if (!check.ok) {
            setActionError(`${t.admin.validationFail}: ${check.error || 'Invalid pet.toml'}`);
            return;
          }
          patch.voice = check.voice || pet.voice;
          patch.nestStyle = check.nestStyle || pet.nestStyle;
          patch.gait = check.gait || pet.gait;
          patch.actionsCount = check.actions?.length ?? pet.actionsCount;
          const renderedPreview = engine.renderTomlPreview(draftSource, 3, 240);
          if (renderedPreview) patch.previewBase64 = renderedPreview;
        }
        patch.tomlText = draftSource;
      }
    } else if (pet.kind === 'sheet') {
      const sourceChanged = draftSource !== (pet.sheetJson || '');
      if (sourceChanged) {
        try {
          JSON.parse(draftSource);
        } catch {
          setActionError(`${t.admin.validationFail}: Invalid JSON`);
          return;
        }
        patch.sheetJson = draftSource;
      }
    }

    setBusyAction('save');
    try {
      await onUpdatePet(pet, patch);
      setEditing(false);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Update failed');
    } finally {
      setBusyAction(null);
    }
  };

  const handleConfirmDelete = async () => {
    setActionError(null);
    setBusyAction('delete');
    try {
      await onDeletePet(pet);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : 'Delete failed');
      setBusyAction(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-[#11161d]/45 p-4 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={pet.name}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[90dvh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-surface)] shadow-2xl"
      >
        <div className="flex items-start justify-between gap-4 border-b border-[var(--border-hairline)] px-6 py-4">
          <div>
            <h3 className="type-heading text-[var(--text-primary)]">{pet.name}</h3>
            <p className="type-sm mt-0.5 text-[var(--text-secondary)]">
              {pet.author} · {pet.kind === 'rig' ? t.market.rigKind : t.market.sheetKind} · {nestName} · {gaitName}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t.modal.close}
            className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        <div className="grid grid-cols-1 gap-6 p-6 sm:grid-cols-12">
          <div className="sm:col-span-5">
            <div className="studio-dot-grid flex h-52 items-center justify-center rounded-xl border border-[var(--border-hairline)] p-4">
              <PetStickerPreview engine={engine} pet={pet} mode={poseMode} sizePx={300} className="h-44 w-44" />
            </div>

            <div className="mt-3 grid grid-cols-3 divide-x divide-[var(--border-hairline)] overflow-hidden rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-surface)] type-sm">
              {(
                [
                  [3, t.modal.poseBody],
                  [0, t.modal.poseIcon],
                  [2, t.modal.poseNest],
                ] as const
              ).map(([mode, label]) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => setPoseMode(mode)}
                  className={`py-1.5 font-medium transition-colors duration-150 ${
                    poseMode === mode
                      ? 'bg-[var(--text-primary)] text-white'
                      : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <div className="flex flex-col gap-4 sm:col-span-7">
            {actionError && (
              <p className="type-sm rounded-xl border border-[var(--danger)]/25 bg-[var(--danger-soft)] px-3 py-2 text-[var(--danger)]">
                {actionError}
              </p>
            )}

            {canManage && editing ? (
              <div className="space-y-3">
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <label className="block">
                    <span className="type-sm font-medium text-[var(--text-secondary)]">{t.admin.nameLabel}</span>
                    <input
                      type="text"
                      maxLength={24}
                      value={draftName}
                      onChange={(e) => setDraftName(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-3 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                    />
                  </label>
                  <label className="block">
                    <span className="type-sm font-medium text-[var(--text-secondary)]">{t.admin.authorLabel}</span>
                    <input
                      type="text"
                      maxLength={32}
                      value={draftAuthor}
                      onChange={(e) => setDraftAuthor(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-3 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                    />
                  </label>
                </div>

                <label className="block">
                  <span className="type-sm font-medium text-[var(--text-secondary)]">{t.admin.descLabel}</span>
                  <textarea
                    rows={2}
                    maxLength={240}
                    value={draftDesc}
                    onChange={(e) => setDraftDesc(e.target.value)}
                    className="mt-1 w-full resize-none rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-3 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                </label>

                <label className="block">
                  <span className="type-sm font-medium text-[var(--text-secondary)]">
                    {t.admin.sourceLabel} ({pet.kind === 'rig' ? 'pet.toml' : 'pet.json'})
                  </span>
                  <textarea
                    rows={6}
                    value={draftSource}
                    onChange={(e) => setDraftSource(e.target.value)}
                    spellCheck={false}
                    className="font-code mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] p-2.5 text-[12px] leading-relaxed text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                </label>

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    disabled={busyAction !== null}
                    onClick={handleSaveEdit}
                    className="inline-flex items-center gap-1.5 rounded-full bg-[var(--accent)] px-4 py-2 type-sm font-semibold text-white transition-colors duration-150 hover:bg-[var(--accent-hover)] disabled:opacity-50"
                  >
                    <Save className="h-4 w-4" />
                    <span>{busyAction === 'save' ? t.admin.saving : t.admin.saveBtn}</span>
                  </button>
                  <button
                    type="button"
                    disabled={busyAction !== null}
                    onClick={() => {
                      setEditing(false);
                      setActionError(null);
                      setDraftName(pet.name);
                      setDraftAuthor(pet.author);
                      setDraftDesc(pet.description || '');
                      setDraftSource(pet.kind === 'rig' ? pet.tomlText || '' : pet.sheetJson || '');
                    }}
                    className="rounded-full border border-[var(--border-hairline)] px-4 py-2 type-sm font-medium text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
                  >
                    {t.admin.cancel}
                  </button>
                </div>
              </div>
            ) : (
              <>
                {desc && <p className="type-sm text-[var(--text-secondary)]">{desc}</p>}

                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      onTryPet(pet);
                      onClose();
                    }}
                    className="inline-flex items-center gap-1.5 rounded-full bg-[var(--accent)] px-4 py-2 type-sm font-semibold text-white transition-colors duration-150 hover:bg-[var(--accent-hover)]"
                  >
                    <MousePointerClick className="h-4 w-4" />
                    <span>{t.modal.tryOnCursor}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onDownloadPet(pet)}
                    className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-strong)] px-4 py-2 type-sm font-semibold text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                  >
                    <Download className="h-4 w-4" />
                    <span>{t.modal.downloadZip}</span>
                  </button>
                  {pet.kind === 'rig' && pet.tomlText && (
                    <button
                      type="button"
                      onClick={() => copyText('share', encodeTomlShareLink(pet.slug, pet.tomlText!))}
                      className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-hairline)] px-3.5 py-2 type-sm text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
                    >
                      {copiedKey === 'share' ? <Check className="h-4 w-4 text-[var(--success)]" /> : <Link2 className="h-4 w-4" />}
                      <span>{copiedKey === 'share' ? t.modal.linkCopied : t.modal.copyShareLink}</span>
                    </button>
                  )}
                </div>

                {canManage && (
                  <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-hairline)] pt-3">
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => {
                        setConfirmingDelete(false);
                        setActionError(null);
                        setEditing(true);
                      }}
                      className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-strong)] px-3.5 py-1.5 type-sm font-medium text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                    >
                      <Pencil className="h-3.5 w-3.5" />
                      <span>{t.admin.editBtn}</span>
                    </button>
                    {confirmingDelete ? (
                      <>
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={handleConfirmDelete}
                          className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger)] px-3.5 py-1.5 type-sm font-semibold text-white transition-opacity duration-150 hover:opacity-90 disabled:opacity-50"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                          <span>{busyAction === 'delete' ? t.admin.deleting : t.admin.confirmDelete}</span>
                        </button>
                        <button
                          type="button"
                          disabled={busyAction !== null}
                          onClick={() => setConfirmingDelete(false)}
                          className="rounded-full border border-[var(--border-hairline)] px-3 py-1.5 type-sm text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        >
                          {t.admin.cancel}
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        disabled={busyAction !== null}
                        onClick={() => setConfirmingDelete(true)}
                        className="inline-flex items-center gap-1.5 rounded-full border border-[var(--danger)]/35 px-3.5 py-1.5 type-sm font-medium text-[var(--danger)] transition-colors duration-150 hover:bg-[var(--danger-soft)]"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                        <span>{t.admin.deleteBtn}</span>
                      </button>
                    )}
                  </div>
                )}
              </>
            )}

            {meta?.actions && meta.actions.length > 0 && (
              <div className="border-t border-[var(--border-hairline)] pt-3">
                <h4 className="type-sm font-semibold text-[var(--text-primary)]">{t.modal.actionsTitle}</h4>
                <p className="type-sm mt-1 text-[var(--text-secondary)]">
                  {meta.actions.map((a) => `${a.on}${a.say ? ` (${a.say})` : ''}`).join(' · ')}
                </p>
              </div>
            )}

            <div className="border-t border-[var(--border-hairline)] pt-3 space-y-1.5">
              <h4 className="type-sm font-semibold text-[var(--text-primary)]">{t.modal.installTitle}</h4>
              {[
                { key: 'mac', label: 'macOS', value: MAC_PETS_PATH },
                { key: 'win', label: 'Windows', value: WIN_PETS_PATH },
                { key: 'linux', label: 'Linux', value: LINUX_PETS_PATH },
              ].map((row) => (
                <div
                  key={row.key}
                  className="flex items-center justify-between gap-2 rounded-lg bg-[var(--bg-subtle)] px-3 py-1.5 type-sm"
                >
                  <code className="font-code truncate text-[12px] text-[var(--text-primary)]">
                    {row.label}: {row.value}
                  </code>
                  <button
                    type="button"
                    onClick={() => copyText(row.key, row.value)}
                    className="inline-flex shrink-0 items-center gap-1 text-[var(--accent)] hover:text-[var(--accent-hover)]"
                  >
                    {copiedKey === row.key ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    <span>{copiedKey === row.key ? t.modal.copied : t.modal.copyPath}</span>
                  </button>
                </div>
              ))}
            </div>
          </div>
        </div>

        {sourceCode && !editing && (
          <details className="border-t border-[var(--border-hairline)] px-6 py-3">
            <summary className="cursor-pointer type-sm font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]">
              {t.modal.sourceTitle}
            </summary>
            <pre className="font-code mt-2 max-h-48 overflow-auto rounded-xl bg-[var(--bg-page)] p-3 text-[12px] leading-relaxed text-[var(--text-primary)]">
              {sourceCode}
            </pre>
          </details>
        )}
      </div>
    </div>
  );
}
