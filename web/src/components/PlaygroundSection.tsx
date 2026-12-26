import { useEffect, useRef, useState } from 'react';
import {
  ChevronUp,
  Download,
  Eye,
  EyeOff,
  Home,
  Loader2,
  SlidersHorizontal,
  Volume1,
  Volume2,
  VolumeX,
} from 'lucide-react';
import {
  LINUX_ARM64_APPIMAGE_URL,
  LINUX_ARM64_DEB_URL,
  LINUX_X64_APPIMAGE_URL,
  LINUX_X64_DEB_URL,
  MAC_ARM64_URL,
  MAC_X64_URL,
  MIRROR_NODES,
  RELEASES_URL,
  WIN_ARM64_URL,
  WIN_X64_URL,
  resolveDownloadUrl,
  type DownloadChannel,
} from '../config/downloads';
import { COPY, type Lang } from '../i18n/translations';
import type { WasmPetEngine } from '../engine/wasmEngine';
import type { EngineSettings, EngineTelemetry, MarketplacePet, PetActionMeta } from '../types/pet';
import type { OverlayController } from './PetOverlayCanvas';
import { PetStickerPreview } from './PetStickerPreview';

interface Props {
  lang: Lang;
  downloadChannel: DownloadChannel;
  mirrorIndex: number;
  engine: WasmPetEngine | null;
  engineError: string | null;
  pets: MarketplacePet[];
  activePet: MarketplacePet;
  activeActions: PetActionMeta[];
  settings: EngineSettings;
  telemetry: EngineTelemetry | null;
  controllerRef: React.MutableRefObject<OverlayController | null>;
  onSelectPet: (pet: MarketplacePet) => void;
  onUpdateSettings: (patch: Partial<EngineSettings>) => void;
}

type PlatformTarget = 'mac-arm' | 'mac-x64' | 'win-x64' | 'win-arm' | 'linux-x64' | 'linux-arm' | 'other';

function detectInitialPlatform(): PlatformTarget {
  if (typeof navigator === 'undefined') return 'other';
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes('mac')) return 'mac-arm';
  if (ua.includes('win')) {
    return ua.includes('arm64') || ua.includes('aarch64') ? 'win-arm' : 'win-x64';
  }
  if (ua.includes('linux') && !ua.includes('android')) {
    return ua.includes('arm64') || ua.includes('aarch64') ? 'linux-arm' : 'linux-x64';
  }
  return 'other';
}

export function PlaygroundSection({
  lang,
  downloadChannel,
  mirrorIndex,
  engine,
  engineError,
  pets,
  activePet,
  activeActions,
  settings,
  telemetry,
  controllerRef,
  onSelectPet,
  onUpdateSettings,
}: Props) {
  const t = COPY[lang].play;
  const [platform, setPlatform] = useState<PlatformTarget>(() => detectInitialPlatform());
  const stageRef = useRef<HTMLDivElement | null>(null);
  const dockRef = useRef<HTMLDivElement | null>(null);

  const [moreOpen, setMoreOpen] = useState(false);
  const [loadingSim, setLoadingSim] = useState(false);
  const [simVolume, setSimVolume] = useState(0.65);

  useEffect(() => {
    const nav = navigator as Navigator & {
      userAgentData?: { getHighEntropyValues?: (hints: string[]) => Promise<{ architecture?: string; platform?: string }> };
    };
    if (nav.userAgentData?.getHighEntropyValues) {
      void nav.userAgentData
        .getHighEntropyValues(['architecture', 'platform'])
        .then((vals) => {
          const arch = (vals.architecture || '').toLowerCase();
          const os = (vals.platform || '').toLowerCase();
          if (os.includes('mac')) {
            setPlatform(arch === 'x86' ? 'mac-x64' : 'mac-arm');
          } else if (os.includes('win')) {
            setPlatform(arch === 'arm' ? 'win-arm' : 'win-x64');
          } else if (os.includes('linux') && !os.includes('android')) {
            setPlatform(arch === 'arm' ? 'linux-arm' : 'linux-x64');
          }
        })
        .catch(() => {});
    }
  }, []);

  const directDownloadUrl =
    platform === 'mac-arm'
      ? MAC_ARM64_URL
      : platform === 'mac-x64'
        ? MAC_X64_URL
        : platform === 'win-arm'
          ? WIN_ARM64_URL
          : platform === 'win-x64'
            ? WIN_X64_URL
            : platform === 'linux-arm'
              ? LINUX_ARM64_APPIMAGE_URL
              : platform === 'linux-x64'
                ? LINUX_X64_APPIMAGE_URL
                : RELEASES_URL;
  const linuxDebDirectUrl =
    platform === 'linux-arm'
      ? LINUX_ARM64_DEB_URL
      : platform === 'linux-x64'
        ? LINUX_X64_DEB_URL
        : null;
  const hasPlatformBinary = directDownloadUrl !== RELEASES_URL;
  const primaryDownloadUrl = resolveDownloadUrl(directDownloadUrl, downloadChannel, mirrorIndex);
  const mirrorDownloadUrl = resolveDownloadUrl(directDownloadUrl, 'mirror', mirrorIndex);
  const backupMirrorIndex = MIRROR_NODES.length > 1 ? (mirrorIndex + 1) % MIRROR_NODES.length : -1;
  const backupMirrorUrl =
    backupMirrorIndex >= 0 ? resolveDownloadUrl(directDownloadUrl, 'mirror', backupMirrorIndex) : null;
  const primaryDownloadLabel =
    platform === 'mac-arm'
      ? t.ctaMacArm
      : platform === 'mac-x64'
        ? t.ctaMacIntel
        : platform === 'win-arm'
          ? t.ctaWinArm
          : platform === 'win-x64'
            ? t.ctaWinX64
            : platform === 'linux-arm'
              ? t.ctaLinuxArm
              : platform === 'linux-x64'
                ? t.ctaLinuxX64
                : t.ctaDefault;

  const isResting = Boolean(telemetry?.isResting);

  // Build quick pet dock: always include active pet first if it's beyond the initial 8
  const dockPets = pets.slice(0, 8).some((p) => p.id === activePet.id)
    ? pets.slice(0, 8)
    : [activePet, ...pets.slice(0, 7)];

  // Prevent browser page bounce when scrolling on the single-screen play canvas so wheel cleanly rolls the pet
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (dockRef.current?.contains(e.target as Node)) return;
      e.preventDefault();
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  // Close popover when clicking outside the dock
  useEffect(() => {
    if (!moreOpen) return;
    const onDown = (e: PointerEvent) => {
      if (dockRef.current && !dockRef.current.contains(e.target as Node)) {
        setMoreOpen(false);
      }
    };
    window.addEventListener('pointerdown', onDown);
    return () => window.removeEventListener('pointerdown', onDown);
  }, [moreOpen]);

  const handleToggleLoading = () => {
    const next = !loadingSim;
    setLoadingSim(next);
    controllerRef.current?.setLoading(next);
  };

  const handleVolume = (kind: 0 | 1 | 2) => {
    let next = simVolume;
    if (kind === 0) next = Math.min(1, simVolume + 0.15);
    if (kind === 1) next = Math.max(0.05, simVolume - 0.15);
    if (kind === 2) next = 0;
    setSimVolume(next);
    controllerRef.current?.triggerVolume(kind, next);
  };

  return (
    <section
      ref={stageRef}
      onContextMenu={(e) => {
        if (!dockRef.current?.contains(e.target as Node)) {
          e.preventDefault();
        }
      }}
      className="studio-dot-grid relative flex min-h-[calc(100dvh-108px)] flex-col items-center justify-between px-5 pt-10 pb-8 select-none sm:px-8 sm:pt-14 sm:pb-10"
    >
      {/* Top Centered Hero: razor-sharp, airy, one CTA */}
      <div className="mx-auto max-w-4xl text-center">
        <h1 className="hero-display text-balance text-[var(--text-primary)]">{t.title}</h1>
        <p className="type-sm mt-4 text-[var(--text-secondary)]">{t.subtitle}</p>
        <div className="mt-6 flex flex-col items-center gap-2">
          <a
            href={primaryDownloadUrl}
            className="inline-flex items-center gap-2 rounded-full bg-[var(--accent)] px-6 py-3 type-body font-semibold text-white shadow-sm transition-colors duration-150 hover:bg-[var(--accent-hover)]"
          >
            <Download className="h-4 w-4" />
            <span>{primaryDownloadLabel}</span>
          </a>
          {hasPlatformBinary && (
            <div className="type-sm flex flex-wrap items-center justify-center gap-x-2 gap-y-1 text-[var(--text-secondary)]">
              <span>{downloadChannel === 'mirror' ? t.viaMirror : t.viaDirect}</span>
              <span aria-hidden="true">·</span>
              <a
                href={downloadChannel === 'mirror' ? directDownloadUrl : mirrorDownloadUrl}
                className="font-medium text-[var(--text-primary)] underline decoration-[var(--border-strong)] underline-offset-4 transition-colors duration-150 hover:text-[var(--accent)]"
              >
                {downloadChannel === 'mirror' ? t.altDirectLink : t.altMirrorLink}
              </a>
              {linuxDebDirectUrl && (
                <>
                  <span aria-hidden="true">·</span>
                  <a
                    href={resolveDownloadUrl(linuxDebDirectUrl, downloadChannel, mirrorIndex)}
                    className="font-medium text-[var(--text-primary)] underline decoration-[var(--border-strong)] underline-offset-4 transition-colors duration-150 hover:text-[var(--accent)]"
                  >
                    {t.altDebLink}
                  </a>
                </>
              )}
              {downloadChannel === 'mirror' && backupMirrorUrl && (
                <>
                  <span aria-hidden="true">·</span>
                  <a
                    href={backupMirrorUrl}
                    className="font-medium text-[var(--text-secondary)] underline decoration-[var(--border-strong)] underline-offset-4 transition-colors duration-150 hover:text-[var(--accent)]"
                  >
                    {t.backupMirrorLink}
                  </a>
                </>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Open Spacious Stage Center (the live WebGL2 pet plays right here!) */}
      <div className="flex flex-1 items-center justify-center py-8">
        {engineError ? (
          <p className="rounded-xl border border-[var(--danger)]/30 bg-[var(--danger-soft)] px-4 py-2.5 type-sm text-[var(--danger)]">
            {t.engineError}: {engineError}
          </p>
        ) : !engine ? (
          <div className="flex items-center gap-2.5 type-sm text-[var(--text-secondary)]">
            <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
            <span>{t.engineLoading}</span>
          </div>
        ) : null}
      </div>

      {/* Bottom Floating Mac-Dock Control Pill + On-Demand Popover */}
      <div ref={dockRef} className="relative z-20 flex max-w-full flex-col items-center">
        {moreOpen && (
          <div className="mb-3 w-[min(92vw,540px)] rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-surface)]/98 p-4 shadow-[0_18px_48px_rgba(17,22,29,0.12)] backdrop-blur-md">
            {/* Row 1: Scale & Toggles */}
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2.5 pb-3 border-b border-[var(--border-hairline)] type-sm">
              <label className="flex items-center gap-2 text-[var(--text-secondary)]">
                <span>{t.size}</span>
                <input
                  type="range"
                  min={50}
                  max={200}
                  step={5}
                  value={settings.sizePercent}
                  onChange={(e) => onUpdateSettings({ sizePercent: Number(e.target.value) })}
                  className="h-1.5 w-24 accent-[var(--accent)]"
                />
                <span className="tabular-nums w-10 font-medium text-[var(--text-primary)]">{settings.sizePercent}%</span>
              </label>

              <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1.5 text-[var(--text-primary)]">
                <label className="inline-flex items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={settings.replaceCursor}
                    onChange={(e) => onUpdateSettings({ replaceCursor: e.target.checked })}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <span>{t.replaceCursor}</span>
                </label>
                <label className="inline-flex items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={settings.yarnEnabled}
                    onChange={(e) => onUpdateSettings({ yarnEnabled: e.target.checked })}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <span>{t.yarn}</span>
                </label>
                <label className="inline-flex items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={settings.swipeToNest}
                    onChange={(e) => onUpdateSettings({ swipeToNest: e.target.checked })}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <span>{t.swipeNest}</span>
                </label>
                <button
                  type="button"
                  onClick={() => onUpdateSettings({ visible: !settings.visible })}
                  className="inline-flex items-center gap-1 text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
                >
                  {settings.visible ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                  <span>{settings.visible ? t.hidePet : t.showPet}</span>
                </button>
              </div>
            </div>

            {/* Row 2: Instant Action Triggers */}
            <div className="mt-3 flex flex-wrap items-center gap-1.5 type-sm">
              <div className="inline-flex divide-x divide-[var(--border-hairline)] overflow-hidden rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)]">
                <button
                  type="button"
                  onClick={() => handleVolume(0)}
                  className="inline-flex items-center gap-1 px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  <Volume2 className="h-3.5 w-3.5" />
                  <span>{t.volUp}</span>
                </button>
                <button
                  type="button"
                  onClick={() => handleVolume(1)}
                  className="inline-flex items-center gap-1 px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  <Volume1 className="h-3.5 w-3.5" />
                  <span>{t.volDown}</span>
                </button>
                <button
                  type="button"
                  onClick={() => handleVolume(2)}
                  className="inline-flex items-center gap-1 px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  <VolumeX className="h-3.5 w-3.5" />
                  <span>{t.volMute}</span>
                </button>
                <button
                  type="button"
                  onClick={handleToggleLoading}
                  className={`inline-flex items-center gap-1 px-2.5 py-1 transition-colors duration-150 ${
                    loadingSim ? 'bg-[var(--text-primary)] text-white' : 'text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]'
                  }`}
                >
                  <Loader2 className={`h-3.5 w-3.5 ${loadingSim ? 'animate-spin' : ''}`} />
                  <span>{t.loading}</span>
                </button>
              </div>

              <div className="inline-flex divide-x divide-[var(--border-hairline)] overflow-hidden rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-page)]">
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerShake(false)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.gentleShake}
                </button>
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerShake(true)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.hardShake}
                </button>
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerPosture(1)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.sit}
                </button>
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerPosture(2)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.lie}
                </button>
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerPosture(3)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.sleep}
                </button>
                <button
                  type="button"
                  onClick={() => controllerRef.current?.triggerPosture(4)}
                  className="px-2.5 py-1 text-[var(--text-primary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)]"
                >
                  {t.stretch}
                </button>
              </div>
            </div>

            {/* Active pet custom actions if present */}
            {activeActions.length > 0 && (
              <div className="mt-3 flex flex-wrap items-center gap-1.5 border-t border-[var(--border-hairline)] pt-2.5 type-sm">
                <span className="text-[var(--text-secondary)]">{t.customActions}:</span>
                {activeActions.slice(0, 6).map((act, idx) => (
                  <button
                    key={`${act.on}-${idx}`}
                    type="button"
                    onClick={() => controllerRef.current?.performAction(idx)}
                    className="rounded-md border border-[var(--border-hairline)] bg-[var(--bg-page)] px-2 py-0.5 text-[var(--text-primary)] transition-colors duration-150 hover:border-[var(--accent)] hover:text-[var(--accent)]"
                  >
                    {act.on}
                    {act.say ? ` (${act.say})` : ''}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Main Compact Floating Dock Bar */}
        <div className="flex max-w-full items-center gap-1.5 rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)]/95 px-2.5 py-1.5 shadow-[0_10px_32px_rgba(17,22,29,0.08)] backdrop-blur-md">
          <div className="flex max-w-[46vw] items-center gap-1 overflow-x-auto sm:max-w-none">
            {dockPets.map((pet) => {
              const selected = pet.id === activePet.id;
              return (
                <button
                  key={pet.id}
                  type="button"
                  title={pet.name}
                  aria-label={pet.name}
                  onClick={() => onSelectPet(pet)}
                  className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full border transition-colors duration-150 ${
                    selected
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                      : 'border-transparent hover:bg-[var(--bg-subtle)]'
                  }`}
                >
                  <PetStickerPreview engine={engine} pet={pet} mode={0} sizePx={72} className="h-7 w-7" />
                </button>
              );
            })}
          </div>

          <span className="mx-0.5 h-5 w-px shrink-0 bg-[var(--border-hairline)]" />

          <button
            type="button"
            onClick={() => (isResting ? controllerRef.current?.wakeFromNest() : controllerRef.current?.goToNest())}
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 type-sm font-medium transition-colors duration-150 ${
              isResting
                ? 'bg-[var(--accent)] text-white'
                : 'bg-[var(--bg-subtle)] text-[var(--text-primary)] hover:bg-[#e1e7ee]'
            }`}
          >
            <Home className="h-3.5 w-3.5" />
            <span>{isResting ? t.nestWake : t.nestGo}</span>
          </button>

          <button
            type="button"
            title={t.sound}
            aria-label={t.sound}
            onClick={() => {
              const next = !settings.soundEnabled;
              if (next) controllerRef.current?.unlockAudio();
              onUpdateSettings({ soundEnabled: next });
            }}
            className={`inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition-colors duration-150 ${
              settings.soundEnabled
                ? 'bg-[var(--text-primary)] text-white'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
            }`}
          >
            {settings.soundEnabled ? <Volume2 className="h-4 w-4" /> : <VolumeX className="h-4 w-4" />}
          </button>

          <button
            type="button"
            onClick={() => setMoreOpen((v) => !v)}
            className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 type-sm font-medium transition-colors duration-150 ${
              moreOpen
                ? 'bg-[var(--text-primary)] text-white'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
            }`}
          >
            <SlidersHorizontal className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">{t.more}</span>
            <ChevronUp className={`h-3.5 w-3.5 transition-transform duration-150 ${moreOpen ? 'rotate-180' : ''}`} />
          </button>
        </div>
      </div>
    </section>
  );
}
