import { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Code2,
  Copy,
  Download,
  Link2,
  MousePointerClick,
  Send,
  Sparkles,
  Upload,
  X,
  XCircle,
} from 'lucide-react';
import { SEED_PETS } from '../data/seedPets';
import { SKILL_PROMPT } from '../data/skillPrompt';
import {
  buildPetZip,
  bytesToBase64,
  encodeTomlShareLink,
  sanitizeSlug,
  triggerBlobDownload,
  unpackDroppedFiles,
} from '../engine/petPacker';
import type { WasmPetEngine } from '../engine/wasmEngine';
import { COPY, type Lang } from '../i18n/translations';
import { publishMarketplacePet } from '../services/marketplace';
import type { MarketplacePet, PetKind, PetValidationResult } from '../types/pet';

interface Props {
  open: boolean;
  lang: Lang;
  engine: WasmPetEngine | null;
  cloudEnabled: boolean;
  onClose: () => void;
  onTryDraft: (pet: MarketplacePet) => void;
  onPublished: (pet: MarketplacePet, savedToCloud: boolean) => void;
}

const DEFAULT_TEMPLATE =
  SEED_PETS.find((p) => p.id === 'meadow-fox')?.tomlText || SEED_PETS[0]?.tomlText || '';

const DEFAULT_SHEET_JSON = JSON.stringify(
  {
    id: 'my-sprite-pet',
    displayName: '我的精灵宠物',
    author: 'Community',
    spritesheetPath: 'spritesheet.png',
    voice: 'HEY!',
    scale: 1.0,
    nest: { style: 'cloud', badge: 'star' },
  },
  null,
  2,
);

export function CreatorStudioSection({
  open,
  lang,
  engine,
  cloudEnabled,
  onClose,
  onTryDraft,
  onPublished,
}: Props) {
  const t = COPY[lang].publish;
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const sheetImgInputRef = useRef<HTMLInputElement | null>(null);

  const [tab, setTab] = useState<PetKind>('rig');
  const [showCode, setShowCode] = useState(false);
  const [slug, setSlug] = useState('meadow-fox');
  const [author, setAuthor] = useState('');
  const [description, setDescription] = useState('');
  const [tomlText, setTomlText] = useState(DEFAULT_TEMPLATE);
  const [sheetJson, setSheetJson] = useState(DEFAULT_SHEET_JSON);
  const [sheetFilename, setSheetFilename] = useState('spritesheet.png');
  const [sheetBytes, setSheetBytes] = useState<Uint8Array | null>(null);

  const [validation, setValidation] = useState<PetValidationResult | null>(null);
  const [previewBody, setPreviewBody] = useState<string | null>(null);
  const [previewNest, setPreviewNest] = useState<string | null>(null);
  const [isDraggingOver, setIsDraggingOver] = useState(false);
  const [busyPublish, setBusyPublish] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  const runValidation = useCallback(() => {
    if (!engine) return null;
    const cleanId = sanitizeSlug(slug || 'custom-pet');
    if (tab === 'rig') {
      const res = engine.validateToml(cleanId, tomlText, true);
      setValidation(res);
      if (res.ok) {
        setPreviewBody(engine.renderTomlPreview(tomlText, 3, 240));
        setPreviewNest(engine.renderTomlPreview(tomlText, 2, 240));
        if (!author && res.author) setAuthor(res.author);
        if (!description && res.description) setDescription(res.description);
      } else {
        setPreviewBody(null);
        setPreviewNest(null);
      }
      return res;
    }

    if (!sheetBytes) {
      const errRes: PetValidationResult = { ok: false, error: t.noImg };
      setValidation(errRes);
      setPreviewBody(null);
      setPreviewNest(null);
      return errRes;
    }
    const res = engine.validateSheet(cleanId, sheetJson, sheetBytes, true);
    setValidation(res);
    if (res.ok) {
      setPreviewBody(engine.renderSheetPreview(sheetJson, sheetBytes, 1, 240));
      setPreviewNest(engine.renderSheetPreview(sheetJson, sheetBytes, 2, 240));
      if (!author && res.author) setAuthor(res.author);
      if (!description && res.description) setDescription(res.description);
    } else {
      setPreviewBody(null);
      setPreviewNest(null);
    }
    return res;
  }, [engine, slug, tab, tomlText, sheetJson, sheetBytes, author, description, t.noImg]);

  useEffect(() => {
    if (!open || !engine) return;
    const timer = window.setTimeout(() => runValidation(), 160);
    return () => window.clearTimeout(timer);
  }, [open, engine, tab, slug, tomlText, sheetJson, sheetBytes, runValidation]);

  if (!open) return null;

  const handleFiles = async (files: FileList | File[]) => {
    setErrorText(null);
    try {
      const unpacked = await unpackDroppedFiles(files);
      setSlug(unpacked.idHint);
      if (unpacked.kind === 'rig' && unpacked.tomlText) {
        setTab('rig');
        setTomlText(unpacked.tomlText);
      } else if (unpacked.kind === 'sheet' && unpacked.sheetJson && unpacked.sheetBytes) {
        setTab('sheet');
        setSheetJson(unpacked.sheetJson);
        setSheetFilename(unpacked.sheetFilename || 'spritesheet.png');
        setSheetBytes(unpacked.sheetBytes);
      }
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : 'Unable to read files');
    }
  };

  const makeDraftPet = (res: PetValidationResult): MarketplacePet => {
    const cleanId = sanitizeSlug(slug || res.name || 'custom-pet');
    return {
      id: `draft-${cleanId}`,
      slug: cleanId,
      name: res.name || cleanId,
      author: author.trim() || res.author || 'Community',
      description: description.trim() || res.description || '',
      kind: tab,
      voice: res.voice || (tab === 'sheet' ? 'HEY!' : 'MEOW!'),
      nestStyle: res.nestStyle || 'cushion',
      gait: res.gait || 'step',
      actionsCount: res.actions?.length || 0,
      tomlText: tab === 'rig' ? tomlText : undefined,
      sheetJson: tab === 'sheet' ? sheetJson : undefined,
      sheetFilename: tab === 'sheet' ? sheetFilename : undefined,
      sheetDataUrl:
        tab === 'sheet' && sheetBytes ? `data:image/png;base64,${bytesToBase64(sheetBytes)}` : undefined,
      previewUrl: previewBody ?? undefined,
      likes: 0,
      downloads: 0,
      createdAt: new Date().toISOString(),
    };
  };

  const handleTryLocal = () => {
    const res = runValidation();
    if (!res?.ok) return;
    onTryDraft(makeDraftPet(res));
    onClose();
  };

  const handleDownloadDraft = async () => {
    const res = runValidation();
    if (!res?.ok) return;
    const draft = makeDraftPet(res);
    const blob = await buildPetZip(draft);
    triggerBlobDownload(blob, `${draft.slug}-pawcursor-pet.zip`);
  };

  const handlePublish = async () => {
    setErrorText(null);
    const res = runValidation();
    if (!res?.ok) return;
    setBusyPublish(true);
    try {
      const cleanId = sanitizeSlug(slug || res.name || 'custom-pet');
      const { pet, savedToCloud } = await publishMarketplacePet(
        {
          slug: cleanId,
          name: res.name || cleanId,
          author: author.trim() || res.author || 'Community',
          description: description.trim() || res.description || '',
          kind: tab,
          voice: res.voice || (tab === 'sheet' ? 'HEY!' : 'MEOW!'),
          nestStyle: res.nestStyle || 'cushion',
          gait: res.gait || 'step',
          actionsCount: res.actions?.length || 0,
          tomlText: tab === 'rig' ? tomlText : undefined,
          sheetJson: tab === 'sheet' ? sheetJson : undefined,
          sheetFilename: tab === 'sheet' ? sheetFilename : undefined,
          sheetBytes: tab === 'sheet' ? sheetBytes ?? undefined : undefined,
          previewDataUrl: previewBody,
        },
        cloudEnabled,
      );
      onPublished(pet, savedToCloud);
      onClose();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : 'Publish failed');
    } finally {
      setBusyPublish(false);
    }
  };

  const copyText = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      setTimeout(() => setCopiedKey((c) => (c === key ? null : c)), 2000);
    } catch {
      // Ignore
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
        aria-label={t.title}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[90dvh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-surface)] shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[var(--border-hairline)] px-6 py-4">
          <h2 className="type-body font-bold text-[var(--text-primary)]">{t.title}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={COPY[lang].modal.close}
            className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        <div className="space-y-5 p-6">
          {/* Drop zone */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setIsDraggingOver(true);
            }}
            onDragLeave={() => setIsDraggingOver(false)}
            onDrop={(e) => {
              e.preventDefault();
              setIsDraggingOver(false);
              if (e.dataTransfer.files?.length) void handleFiles(e.dataTransfer.files);
            }}
            onClick={() => fileInputRef.current?.click()}
            role="button"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') fileInputRef.current?.click();
            }}
            className={`flex cursor-pointer flex-col items-center justify-center rounded-xl border-2 border-dashed px-4 py-6 text-center transition-colors duration-150 ${
              isDraggingOver
                ? 'border-[var(--accent)] bg-[var(--accent-soft)]/50'
                : 'border-[var(--border-strong)] bg-[var(--bg-page)] hover:border-[var(--accent)]'
            }`}
          >
            <Upload className="h-5 w-5 text-[var(--accent)]" />
            <p className="type-sm mt-2 font-semibold text-[var(--text-primary)]">{t.dropTitle}</p>
            <p className="type-sm mt-0.5 text-[var(--text-secondary)]">{t.dropDesc}</p>
            <input
              ref={fileInputRef}
              type="file"
              multiple
              accept=".toml,.json,.png,.webp,.zip"
              className="hidden"
              onChange={(e) => {
                if (e.target.files?.length) void handleFiles(e.target.files);
                e.target.value = '';
              }}
            />
          </div>

          {/* Live Sticker Preview + Validation Status */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-12">
            <div className="studio-dot-grid grid grid-cols-2 divide-x divide-[var(--border-hairline)] overflow-hidden rounded-xl border border-[var(--border-hairline)] sm:col-span-5">
              <div className="flex h-32 items-center justify-center p-2">
                {previewBody ? (
                  <img src={previewBody} alt="Pet" className="h-24 w-24 object-contain" />
                ) : (
                  <span className="type-sm text-[var(--text-secondary)]">{COPY[lang].modal.poseBody}</span>
                )}
              </div>
              <div className="flex h-32 items-center justify-center p-2">
                {previewNest ? (
                  <img src={previewNest} alt="Nest" className="h-24 w-24 object-contain" />
                ) : (
                  <span className="type-sm text-[var(--text-secondary)]">{COPY[lang].modal.poseNest}</span>
                )}
              </div>
            </div>

            <div className="flex flex-col justify-between gap-3 sm:col-span-7">
              <div className="grid grid-cols-2 gap-2.5">
                <label className="block">
                  <span className="type-sm text-[var(--text-secondary)]">{t.idLabel}</span>
                  <input
                    type="text"
                    value={slug}
                    onChange={(e) => setSlug(e.target.value)}
                    placeholder="red-panda"
                    className="mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-2.5 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                </label>
                <label className="block">
                  <span className="type-sm text-[var(--text-secondary)]">{t.authorLabel}</span>
                  <input
                    type="text"
                    value={author}
                    onChange={(e) => setAuthor(e.target.value)}
                    placeholder="Name"
                    className="mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-2.5 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                </label>
              </div>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder={t.descLabel}
                className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)] px-2.5 py-1.5 type-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
              />
            </div>
          </div>

          {/* Rust WASM Validation Result */}
          {validation && (
            <div
              className={`rounded-xl border px-4 py-3 type-sm ${
                validation.ok
                  ? 'border-[var(--success)]/30 bg-[var(--success-soft)] text-[var(--text-primary)]'
                  : 'border-[var(--danger)]/30 bg-[var(--danger-soft)] text-[var(--danger)]'
              }`}
            >
              <div className="flex items-start gap-2">
                {validation.ok ? (
                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--success)]" />
                ) : (
                  <XCircle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--danger)]" />
                )}
                <div className="min-w-0 flex-1">
                  <span className="font-semibold">{validation.ok ? t.validPass : t.validFail}</span>
                  {validation.ok ? (
                    <span className="ml-2 text-[var(--text-secondary)]">
                      {validation.name} · {validation.voice} ·{' '}
                      {COPY[lang].market.nestNames[validation.nestStyle || 'cushion'] || validation.nestStyle}
                    </span>
                  ) : (
                    <pre className="font-code mt-1.5 whitespace-pre-wrap break-words text-[12px]">{validation.error}</pre>
                  )}
                </div>
              </div>
              {validation.ok && validation.warnings && validation.warnings.length > 0 && (
                <div className="mt-2 flex items-start gap-1.5 border-t border-[var(--success)]/20 pt-2 text-[#8a5200]">
                  <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                  <span>{validation.warnings.join(' · ')}</span>
                </div>
              )}
            </div>
          )}

          {errorText && <p className="type-sm text-[var(--danger)]">{errorText}</p>}

          {/* Collapsible Source Editor / Sheet Picker */}
          <div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                onClick={() => setShowCode((v) => !v)}
                className="inline-flex items-center gap-1.5 type-sm font-medium text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
              >
                <Code2 className="h-4 w-4" />
                <span>{showCode ? t.editCodeHide : t.editCodeShow}</span>
              </button>

              {showCode && (
                <div className="flex items-center gap-2 type-sm">
                  <div className="inline-flex divide-x divide-[var(--border-hairline)] overflow-hidden rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)]">
                    <button
                      type="button"
                      onClick={() => setTab('rig')}
                      className={`px-2.5 py-1 font-medium ${tab === 'rig' ? 'bg-[var(--text-primary)] text-white' : 'text-[var(--text-secondary)]'}`}
                    >
                      {t.tabRig}
                    </button>
                    <button
                      type="button"
                      onClick={() => setTab('sheet')}
                      className={`px-2.5 py-1 font-medium ${tab === 'sheet' ? 'bg-[var(--text-primary)] text-white' : 'text-[var(--text-secondary)]'}`}
                    >
                      {t.tabSheet}
                    </button>
                  </div>
                  {tab === 'rig' && (
                    <button
                      type="button"
                      onClick={() => {
                        setSlug('meadow-fox');
                        setTomlText(DEFAULT_TEMPLATE);
                      }}
                      className="text-[var(--accent)] hover:text-[var(--accent-hover)]"
                    >
                      {t.loadTemplate}
                    </button>
                  )}
                </div>
              )}
            </div>

            {showCode && (
              <div className="mt-3 space-y-3">
                {tab === 'rig' ? (
                  <textarea
                    value={tomlText}
                    onChange={(e) => setTomlText(e.target.value)}
                    spellCheck={false}
                    rows={10}
                    className="font-code w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-page)] p-3 text-[13px] leading-relaxed text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                  />
                ) : (
                  <>
                    <div className="flex items-center gap-3 type-sm">
                      <button
                        type="button"
                        onClick={() => sheetImgInputRef.current?.click()}
                        className="rounded-lg border border-[var(--border-strong)] bg-[var(--bg-page)] px-3 py-1.5 font-medium text-[var(--text-primary)]"
                      >
                        {t.pickSheetImg}
                      </button>
                      <span className="tabular-nums text-[var(--text-secondary)]">
                        {sheetBytes ? `${sheetFilename} (${(sheetBytes.byteLength / 1024).toFixed(0)} KB)` : t.noImg}
                      </span>
                      <input
                        ref={sheetImgInputRef}
                        type="file"
                        accept=".png,.webp,image/png,image/webp"
                        className="hidden"
                        onChange={async (e) => {
                          const f = e.target.files?.[0];
                          if (!f) return;
                          setSheetFilename(f.name);
                          setSheetBytes(new Uint8Array(await f.arrayBuffer()));
                          try {
                            const parsed = JSON.parse(sheetJson) as Record<string, unknown>;
                            parsed.spritesheetPath = f.name;
                            setSheetJson(JSON.stringify(parsed, null, 2));
                          } catch {
                            // Keep user JSON
                          }
                          e.target.value = '';
                        }}
                      />
                    </div>
                    <textarea
                      value={sheetJson}
                      onChange={(e) => setSheetJson(e.target.value)}
                      spellCheck={false}
                      rows={8}
                      className="font-code w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-page)] p-3 text-[13px] leading-relaxed text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
                    />
                  </>
                )}
              </div>
            )}
          </div>

          {/* Primary & Secondary Actions */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-hairline)] pt-4">
            <div className="flex flex-wrap items-center gap-2 type-sm">
              <button
                type="button"
                disabled={!validation?.ok}
                onClick={handleTryLocal}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-surface)] px-3 py-2 font-medium text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)] disabled:opacity-45"
              >
                <MousePointerClick className="h-4 w-4" />
                <span>{t.tryLocal}</span>
              </button>
              <button
                type="button"
                disabled={!validation?.ok}
                onClick={handleDownloadDraft}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-hairline)] px-3 py-2 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)] disabled:opacity-45"
              >
                <Download className="h-4 w-4" />
                <span>{t.downloadZip}</span>
              </button>
              {tab === 'rig' && validation?.ok && (
                <button
                  type="button"
                  onClick={() => copyText('draftLink', encodeTomlShareLink(sanitizeSlug(slug), tomlText))}
                  className="inline-flex items-center gap-1 px-2 py-2 text-[var(--text-secondary)] hover:text-[var(--accent)]"
                >
                  {copiedKey === 'draftLink' ? <Check className="h-4 w-4 text-[var(--success)]" /> : <Link2 className="h-4 w-4" />}
                  <span>{copiedKey === 'draftLink' ? COPY[lang].modal.linkCopied : t.copyLink}</span>
                </button>
              )}
            </div>

            <button
              type="button"
              disabled={!validation?.ok || busyPublish}
              onClick={handlePublish}
              className="inline-flex items-center gap-2 rounded-full bg-[var(--accent)] px-6 py-2.5 type-sm font-semibold text-white transition-colors duration-150 hover:bg-[var(--accent-hover)] disabled:opacity-45"
            >
              <Send className="h-4 w-4" />
              <span>{busyPublish ? t.publishing : t.publishBtn}</span>
            </button>
          </div>

          {/* Compact AI Prompt Footer inside modal */}
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-hairline)] pt-3 type-sm text-[var(--text-secondary)]">
            <button
              type="button"
              onClick={() => copyText('skill', SKILL_PROMPT)}
              className="inline-flex items-center gap-1.5 font-medium text-[var(--accent)] transition-colors duration-150 hover:text-[var(--accent-hover)]"
            >
              {copiedKey === 'skill' ? <Check className="h-4 w-4 text-[var(--success)]" /> : <Sparkles className="h-4 w-4" />}
              <span>{copiedKey === 'skill' ? COPY[lang].modal.copied : t.copyAiPrompt}</span>
            </button>
            <a
              href="/cat-cursor-pet-SKILL.md"
              download="SKILL.md"
              className="inline-flex items-center gap-1 transition-colors duration-150 hover:text-[var(--text-primary)]"
            >
              <Copy className="h-3.5 w-3.5" />
              <span>{t.downloadSkill}</span>
            </a>
          </div>
        </div>
      </div>
    </div>
  );
}
