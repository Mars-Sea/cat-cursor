import { useEffect, useRef } from 'react';
import { SoundEngine } from '../engine/soundEngine';
import type { WasmPetEngine } from '../engine/wasmEngine';
import { WebGLFigureRenderer } from '../engine/webglRenderer';
import type { EngineSettings, EngineTelemetry } from '../types/pet';

export interface OverlayController {
  goToNest: () => void;
  wakeFromNest: () => void;
  setLoading: (on: boolean) => void;
  triggerVolume: (change: 0 | 1 | 2 | 3 | 4, level: number) => void;
  triggerShake: (hard: boolean) => void;
  triggerPosture: (posture: 0 | 1 | 2 | 3 | 4) => void;
  performAction: (index: number) => void;
  demoScroll: () => void;
  demoClick: (button: 0 | 1 | 2) => void;
  demoMoveSweep: () => void;
  demoDragYarn: () => void;
  unlockAudio: () => void;
}

interface Props {
  engine: WasmPetEngine | null;
  settings: EngineSettings;
  controllerRef: React.MutableRefObject<OverlayController | null>;
  onTelemetry?: (t: EngineTelemetry) => void;
  onWebGLError?: (msg: string) => void;
}

export function PetOverlayCanvas({ engine, settings, controllerRef, onTelemetry, onWebGLError }: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  const soundRef = useRef<SoundEngine | null>(null);

  useEffect(() => {
    const html = document.documentElement;
    if (settings.visible && settings.replaceCursor) {
      html.classList.add('cat-hide-cursor');
    } else {
      html.classList.remove('cat-hide-cursor');
    }
    return () => {
      html.classList.remove('cat-hide-cursor');
    };
  }, [settings.visible, settings.replaceCursor]);

  useEffect(() => {
    if (!engine) return;
    engine.setOptions(settings.yarnEnabled, settings.swipeToNest, settings.soundEnabled);
    if (settings.soundEnabled) {
      soundRef.current?.preload();
    } else {
      soundRef.current?.stop();
    }
  }, [engine, settings.yarnEnabled, settings.swipeToNest, settings.soundEnabled]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !engine) return;

    let renderer: WebGLFigureRenderer;
    try {
      renderer = new WebGLFigureRenderer(canvas, false);
    } catch (err) {
      onWebGLError?.(err instanceof Error ? err.message : 'WebGL2 initialization failed');
      return;
    }

    const sound = new SoundEngine();
    soundRef.current = sound;
    if (settingsRef.current.soundEnabled) {
      sound.preload();
    }

    const computeNestPos = () => {
      const w = window.innerWidth;
      const h = window.innerHeight;
      const unit = (0.9 * settingsRef.current.sizePercent) / 100;
      const marginX = Math.max(76, 68 * unit);
      const marginY = Math.max(66, 56 * unit);
      return { x: w - marginX, y: h - marginY };
    };

    const initialNest = computeNestPos();
    engine.setNestPos(initialNest.x, initialNest.y);

    const state = {
      ptrX: Math.min(window.innerWidth * 0.5, window.innerWidth - 110),
      ptrY: Math.min(window.innerHeight * 0.64, 590),
      buttons: 0,
      scrollAccum: 0,
      lastTime: performance.now(),
      startedAt: performance.now(),
      lastAtlasVersion: 0,
      lastTelemetryAt: 0,
      scriptedUntil: 0,
      scriptedMode: null as null | 'scroll' | 'sweep' | 'yarn',
      scriptedStart: 0,
      scriptedClickMask: 0,
      scriptedClickUntil: 0,
    };

    engine.resetPos(state.ptrX - 50, state.ptrY);

    controllerRef.current = {
      goToNest: () => {
        const pos = computeNestPos();
        engine.goToNest(pos.x, pos.y);
      },
      wakeFromNest: () => engine.wakeFromNest(),
      setLoading: (on) => engine.setLoading(on),
      triggerVolume: (change, level) => {
        if (settingsRef.current.soundEnabled) sound.preload();
        engine.triggerVolume(change, level);
      },
      triggerShake: (hard) => {
        if (settingsRef.current.soundEnabled) sound.preload();
        engine.triggerShake(hard);
      },
      triggerPosture: (p) => engine.triggerPosture(p),
      performAction: (i) => {
        if (settingsRef.current.soundEnabled) sound.preload();
        engine.performAction(i);
      },
      demoScroll: () => {
        state.scriptedMode = 'scroll';
        state.scriptedStart = performance.now();
        state.scriptedUntil = state.scriptedStart + 1350;
      },
      demoClick: (button) => {
        if (settingsRef.current.soundEnabled) sound.preload();
        state.scriptedClickMask = 1 << button;
        state.scriptedClickUntil = performance.now() + 140;
      },
      demoMoveSweep: () => {
        state.scriptedMode = 'sweep';
        state.scriptedStart = performance.now();
        state.scriptedUntil = state.scriptedStart + 1600;
      },
      demoDragYarn: () => {
        state.scriptedMode = 'yarn';
        state.scriptedStart = performance.now();
        state.scriptedUntil = state.scriptedStart + 1400;
      },
      unlockAudio: () => sound.preload(),
    };

    const syncButtons = (e: MouseEvent | PointerEvent) => {
      const b = e.buttons;
      let mask = 0;
      if (b & 1) mask |= 1;
      if (b & 2) mask |= 2;
      if (b & 4) mask |= 4;
      state.buttons = mask;
    };

    const onPointerMove = (e: PointerEvent) => {
      if (performance.now() < state.scriptedUntil && state.scriptedMode !== 'scroll') {
        state.scriptedUntil = 0;
        state.scriptedMode = null;
      }
      state.ptrX = e.clientX;
      state.ptrY = e.clientY;
      syncButtons(e);
    };

    const onPointerDown = (e: PointerEvent) => {
      state.ptrX = e.clientX;
      state.ptrY = e.clientY;
      syncButtons(e);
      if (e.button === 0) state.buttons |= 1;
      if (e.button === 2) state.buttons |= 2;
      if (e.button === 1) state.buttons |= 4;
      if (settingsRef.current.soundEnabled) sound.preload();
    };

    const onPointerUp = (e: PointerEvent) => {
      syncButtons(e);
      if (e.button === 0) state.buttons &= ~1;
      if (e.button === 2) state.buttons &= ~2;
      if (e.button === 1) state.buttons &= ~4;
    };

    const onWheel = (e: WheelEvent) => {
      const delta = Math.abs(e.deltaY) > Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      state.scrollAccum += Math.max(-120, Math.min(120, delta * 0.45));
    };

    const onBlur = () => {
      state.buttons = 0;
    };

    const onResize = () => {
      const pos = computeNestPos();
      engine.setNestPos(pos.x, pos.y);
    };

    window.addEventListener('pointermove', onPointerMove, { passive: true });
    window.addEventListener('pointerdown', onPointerDown, { passive: true });
    window.addEventListener('pointerup', onPointerUp, { passive: true });
    window.addEventListener('pointercancel', onBlur);
    window.addEventListener('wheel', onWheel, { passive: true });
    window.addEventListener('blur', onBlur);
    window.addEventListener('resize', onResize);

    let rafId = 0;

    const frame = (now: number) => {
      rafId = requestAnimationFrame(frame);
      const dt = Math.min(0.05, Math.max(0.004, (now - state.lastTime) / 1000));
      state.lastTime = now;

      const s = settingsRef.current;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const viewW = window.innerWidth;
      const viewH = window.innerHeight;
      renderer.resize(viewW * dpr, viewH * dpr);

      if (!s.visible) {
        renderer.clear();
        return;
      }

      let scroll = state.scrollAccum;
      state.scrollAccum = 0;
      let btnMask = state.buttons;
      let ptrX = state.ptrX;
      let ptrY = state.ptrY;

      if (now < state.scriptedClickUntil) {
        btnMask |= state.scriptedClickMask;
      }

      if (now < state.scriptedUntil && state.scriptedMode) {
        const u = (now - state.scriptedStart) / Math.max(1, state.scriptedUntil - state.scriptedStart);
        if (state.scriptedMode === 'scroll') {
          scroll = 28;
        } else if (state.scriptedMode === 'sweep') {
          const cx = viewW * 0.5;
          const cy = Math.min(viewH * 0.52, 460);
          ptrX = cx + Math.sin(u * Math.PI * 2) * Math.min(260, viewW * 0.28);
          ptrY = cy + Math.sin(u * Math.PI * 4) * 55;
          state.ptrX = ptrX;
          state.ptrY = ptrY;
        } else if (state.scriptedMode === 'yarn') {
          const cx = viewW * 0.5;
          const cy = Math.min(viewH * 0.54, 460);
          ptrX = cx + (u - 0.5) * Math.min(340, viewW * 0.32);
          ptrY = cy + Math.sin(u * Math.PI) * 32;
          state.ptrX = ptrX;
          state.ptrY = ptrY;
          if (u < 0.78) btnMask |= 1;
        }
      } else {
        state.scriptedMode = null;
      }

      const out = engine.tick(
        dt,
        (now - state.startedAt) / 1000,
        ptrX,
        ptrY,
        btnMask,
        scroll,
        s.sizePercent,
        viewW,
        viewH,
        dpr,
        s.replaceCursor,
      );

      if (out.atlasVersion !== state.lastAtlasVersion) {
        state.lastAtlasVersion = out.atlasVersion;
        const atlas = engine.getCurrentAtlas(out.atlasW, out.atlasH, out.atlasLevels);
        renderer.uploadAtlas(atlas);
      }

      if (out.soundStop) {
        sound.stop();
      }
      if (out.soundCue > 0 && s.soundEnabled) {
        sound.play(out.soundCue);
      }

      renderer.clear();
      if (out.drawNest) {
        renderer.drawScene(engine.getNestSceneView());
      }
      renderer.drawScene(engine.getPetSceneView());
      if (out.drawDot) {
        renderer.drawScene(engine.getDotSceneView());
      }

      if (onTelemetry && now - state.lastTelemetryAt > 120) {
        state.lastTelemetryAt = now;
        onTelemetry(out.telemetry);
      }
    };

    rafId = requestAnimationFrame(frame);

    return () => {
      cancelAnimationFrame(rafId);
      controllerRef.current = null;
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('pointerup', onPointerUp);
      window.removeEventListener('pointercancel', onBlur);
      window.removeEventListener('wheel', onWheel);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('resize', onResize);
      sound.stop();
      renderer.destroy();
    };
  }, [engine, controllerRef, onTelemetry, onWebGLError]);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className="pointer-events-none fixed inset-0 z-50 h-full w-full"
    />
  );
}
