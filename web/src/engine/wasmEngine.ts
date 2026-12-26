import type { EngineTelemetry, PetValidationResult } from '../types/pet';
import { SCENE_BYTE_LENGTH } from './figureShader';
import { WebGLFigureRenderer, type AtlasMipData } from './webglRenderer';

interface WasmExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  wasm_alloc(len: number): number;
  wasm_dealloc(ptr: number, len: number): void;
  engine_new(): number;
  engine_free(engine: number): void;
  engine_json_ptr(engine: number): number;
  engine_json_len(engine: number): number;
  engine_scene_size(): number;
  engine_pet_scene_ptr(engine: number): number;
  engine_nest_scene_ptr(engine: number): number;
  engine_dot_scene_ptr(engine: number): number;
  engine_frame_state_ptr(engine: number): number;
  engine_atlas_level_ptr(engine: number, level: number): number;
  engine_atlas_level_len(engine: number, level: number): number;
  engine_load_toml(engine: number, idPtr: number, idLen: number, textPtr: number, textLen: number): number;
  engine_load_sheet(
    engine: number,
    idPtr: number,
    idLen: number,
    jsonPtr: number,
    jsonLen: number,
    imgPtr: number,
    imgLen: number,
  ): number;
  engine_validate_toml(
    engine: number,
    idPtr: number,
    idLen: number,
    textPtr: number,
    textLen: number,
    checkId: number,
  ): number;
  engine_validate_sheet(
    engine: number,
    idPtr: number,
    idLen: number,
    jsonPtr: number,
    jsonLen: number,
    imgPtr: number,
    imgLen: number,
    checkId: number,
  ): number;
  engine_preview_toml(engine: number, textPtr: number, textLen: number, mode: number, sizePx: number): number;
  engine_preview_sheet(
    engine: number,
    jsonPtr: number,
    jsonLen: number,
    imgPtr: number,
    imgLen: number,
    mode: number,
    sizePx: number,
  ): number;
  engine_preview_scene_ptr(engine: number): number;
  engine_preview_nest_scene_ptr(engine: number): number;
  engine_preview_has_nest(engine: number): number;
  engine_preview_atlas_w(engine: number): number;
  engine_preview_atlas_h(engine: number): number;
  engine_preview_atlas_levels(engine: number): number;
  engine_preview_atlas_level_ptr(engine: number, level: number): number;
  engine_preview_atlas_level_len(engine: number, level: number): number;
  engine_set_options(engine: number, yarn: number, swipeToNest: number, sound: number): void;
  engine_set_nest_pos(engine: number, x: number, y: number): void;
  engine_go_to_nest(engine: number, x: number, y: number): void;
  engine_wake_from_nest(engine: number): void;
  engine_set_loading(engine: number, loading: number): void;
  engine_trigger_volume(engine: number, change: number, level: number): void;
  engine_trigger_shake(engine: number, hard: number): void;
  engine_trigger_posture(engine: number, posture: number): void;
  engine_perform_action(engine: number, index: number): void;
  engine_reset_pos(engine: number, x: number, y: number): void;
  engine_tick(
    engine: number,
    dt: number,
    nowSec: number,
    ptrX: number,
    ptrY: number,
    btnMask: number,
    scroll: number,
    sizePercent: number,
    viewW: number,
    viewH: number,
    dpr: number,
    replaceCursor: number,
  ): void;
}

export interface TickOutput {
  telemetry: EngineTelemetry;
  drawNest: boolean;
  drawDot: boolean;
  soundCue: number;
  soundStop: boolean;
  atlasVersion: number;
  atlasW: number;
  atlasH: number;
  atlasLevels: number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

let wasmPromise: Promise<WasmPetEngine> | null = null;

export class WasmPetEngine {
  private readonly ex: WasmExports;
  private readonly ptr: number;
  private previewCanvas: HTMLCanvasElement | null = null;
  private previewRenderer: WebGLFigureRenderer | null = null;
  private readonly previewCache = new Map<string, string>();

  private constructor(exports: WasmExports) {
    this.ex = exports;
    const size = exports.engine_scene_size();
    if (size !== SCENE_BYTE_LENGTH) {
      throw new Error(`Scene ABI mismatch: expected ${SCENE_BYTE_LENGTH}, got ${size}`);
    }
    this.ptr = exports.engine_new();
  }

  static load(): Promise<WasmPetEngine> {
    if (!wasmPromise) {
      wasmPromise = (async () => {
        const res = await fetch('/wasm/cat_cursor_wasm.wasm');
        if (!res.ok) {
          throw new Error(`Failed to fetch WASM engine (${res.status})`);
        }
        const bytes = await res.arrayBuffer();
        const { instance } = await WebAssembly.instantiate(bytes, {});
        return new WasmPetEngine(instance.exports as WasmExports);
      })();
    }
    return wasmPromise;
  }

  private allocBytes(data: Uint8Array): { ptr: number; len: number } {
    const len = data.byteLength;
    const ptr = this.ex.wasm_alloc(Math.max(1, len));
    if (len > 0) {
      new Uint8Array(this.ex.memory.buffer, ptr, len).set(data);
    }
    return { ptr, len };
  }

  private freeBytes(buf: { ptr: number; len: number }) {
    this.ex.wasm_dealloc(buf.ptr, Math.max(1, buf.len));
  }

  private readJson<T>(): T {
    const ptr = this.ex.engine_json_ptr(this.ptr);
    const len = this.ex.engine_json_len(this.ptr);
    const text = decoder.decode(new Uint8Array(this.ex.memory.buffer, ptr, len));
    return JSON.parse(text) as T;
  }

  loadToml(id: string, tomlText: string): PetValidationResult {
    const idBuf = this.allocBytes(encoder.encode(id));
    const textBuf = this.allocBytes(encoder.encode(tomlText));
    try {
      this.ex.engine_load_toml(this.ptr, idBuf.ptr, idBuf.len, textBuf.ptr, textBuf.len);
      return this.readJson<PetValidationResult>();
    } finally {
      this.freeBytes(idBuf);
      this.freeBytes(textBuf);
    }
  }

  loadSheet(id: string, jsonText: string, imageBytes: Uint8Array): PetValidationResult {
    const idBuf = this.allocBytes(encoder.encode(id));
    const jsonBuf = this.allocBytes(encoder.encode(jsonText));
    const imgBuf = this.allocBytes(imageBytes);
    try {
      this.ex.engine_load_sheet(this.ptr, idBuf.ptr, idBuf.len, jsonBuf.ptr, jsonBuf.len, imgBuf.ptr, imgBuf.len);
      return this.readJson<PetValidationResult>();
    } finally {
      this.freeBytes(idBuf);
      this.freeBytes(jsonBuf);
      this.freeBytes(imgBuf);
    }
  }

  validateToml(id: string, tomlText: string, checkId = true): PetValidationResult {
    const idBuf = this.allocBytes(encoder.encode(id));
    const textBuf = this.allocBytes(encoder.encode(tomlText));
    try {
      this.ex.engine_validate_toml(this.ptr, idBuf.ptr, idBuf.len, textBuf.ptr, textBuf.len, checkId ? 1 : 0);
      return this.readJson<PetValidationResult>();
    } finally {
      this.freeBytes(idBuf);
      this.freeBytes(textBuf);
    }
  }

  validateSheet(id: string, jsonText: string, imageBytes: Uint8Array, checkId = true): PetValidationResult {
    const idBuf = this.allocBytes(encoder.encode(id));
    const jsonBuf = this.allocBytes(encoder.encode(jsonText));
    const imgBuf = this.allocBytes(imageBytes);
    try {
      this.ex.engine_validate_sheet(
        this.ptr,
        idBuf.ptr,
        idBuf.len,
        jsonBuf.ptr,
        jsonBuf.len,
        imgBuf.ptr,
        imgBuf.len,
        checkId ? 1 : 0,
      );
      return this.readJson<PetValidationResult>();
    } finally {
      this.freeBytes(idBuf);
      this.freeBytes(jsonBuf);
      this.freeBytes(imgBuf);
    }
  }

  setOptions(yarn: boolean, swipeToNest: boolean, sound: boolean) {
    this.ex.engine_set_options(this.ptr, yarn ? 1 : 0, swipeToNest ? 1 : 0, sound ? 1 : 0);
  }

  setNestPos(x: number, y: number) {
    this.ex.engine_set_nest_pos(this.ptr, x, y);
  }

  goToNest(x: number, y: number) {
    this.ex.engine_go_to_nest(this.ptr, x, y);
  }

  wakeFromNest() {
    this.ex.engine_wake_from_nest(this.ptr);
  }

  setLoading(loading: boolean) {
    this.ex.engine_set_loading(this.ptr, loading ? 1 : 0);
  }

  triggerVolume(change: 0 | 1 | 2 | 3 | 4, level: number) {
    this.ex.engine_trigger_volume(this.ptr, change, level);
  }

  triggerShake(hard: boolean) {
    this.ex.engine_trigger_shake(this.ptr, hard ? 1 : 0);
  }

  triggerPosture(posture: 0 | 1 | 2 | 3 | 4) {
    this.ex.engine_trigger_posture(this.ptr, posture);
  }

  performAction(index: number) {
    this.ex.engine_perform_action(this.ptr, index);
  }

  resetPos(x: number, y: number) {
    this.ex.engine_reset_pos(this.ptr, x, y);
  }

  tick(
    dt: number,
    nowSec: number,
    ptrX: number,
    ptrY: number,
    btnMask: number,
    scroll: number,
    sizePercent: number,
    viewW: number,
    viewH: number,
    dpr: number,
    replaceCursor: boolean,
  ): TickOutput {
    this.ex.engine_tick(
      this.ptr,
      dt,
      nowSec,
      ptrX,
      ptrY,
      btnMask,
      scroll,
      sizePercent,
      viewW,
      viewH,
      dpr,
      replaceCursor ? 1 : 0,
    );
    const base = this.ex.engine_frame_state_ptr(this.ptr);
    const dv = new DataView(this.ex.memory.buffer, base, 64);
    return {
      telemetry: {
        catX: dv.getFloat32(0, true),
        catY: dv.getFloat32(4, true),
        nestOpen: dv.getFloat32(8, true),
        isResting: dv.getUint32(28, true) !== 0,
        isSettledInNest: dv.getUint32(32, true) !== 0,
        activity: dv.getUint32(36, true),
        posture: dv.getUint32(40, true),
      },
      drawNest: dv.getUint32(12, true) !== 0,
      drawDot: dv.getUint32(16, true) !== 0,
      soundCue: dv.getUint32(20, true),
      soundStop: dv.getUint32(24, true) !== 0,
      atlasVersion: dv.getUint32(44, true),
      atlasW: dv.getUint32(48, true),
      atlasH: dv.getUint32(52, true),
      atlasLevels: dv.getUint32(56, true),
    };
  }

  getPetSceneView(): Uint8Array {
    return new Uint8Array(this.ex.memory.buffer, this.ex.engine_pet_scene_ptr(this.ptr), SCENE_BYTE_LENGTH);
  }

  getNestSceneView(): Uint8Array {
    return new Uint8Array(this.ex.memory.buffer, this.ex.engine_nest_scene_ptr(this.ptr), SCENE_BYTE_LENGTH);
  }

  getDotSceneView(): Uint8Array {
    return new Uint8Array(this.ex.memory.buffer, this.ex.engine_dot_scene_ptr(this.ptr), SCENE_BYTE_LENGTH);
  }

  getCurrentAtlas(width: number, height: number, levelCount: number): AtlasMipData | null {
    if (width === 0 || height === 0 || levelCount === 0) return null;
    const levels: Uint8Array[] = [];
    for (let i = 0; i < levelCount; i++) {
      const ptr = this.ex.engine_atlas_level_ptr(this.ptr, i);
      const len = this.ex.engine_atlas_level_len(this.ptr, i);
      if (!ptr || !len) return null;
      levels.push(new Uint8Array(this.ex.memory.buffer, ptr, len));
    }
    return { width, height, levels };
  }

  private ensurePreviewRenderer(sizePx: number): { canvas: HTMLCanvasElement; renderer: WebGLFigureRenderer } {
    if (!this.previewCanvas || !this.previewRenderer) {
      this.previewCanvas = document.createElement('canvas');
      this.previewRenderer = new WebGLFigureRenderer(this.previewCanvas, true);
    }
    this.previewRenderer.resize(sizePx, sizePx);
    return { canvas: this.previewCanvas, renderer: this.previewRenderer };
  }

  /** Renders a crisp sticker preview PNG DataURL for any TOML pet using a shared offscreen WebGL2 context. */
  renderTomlPreview(tomlText: string, mode: 0 | 1 | 2 | 3 = 3, sizePx = 280, cacheKey?: string): string | null {
    const key = cacheKey ? `${cacheKey}:${mode}:${sizePx}` : undefined;
    if (key && this.previewCache.has(key)) {
      return this.previewCache.get(key)!;
    }
    const textBuf = this.allocBytes(encoder.encode(tomlText));
    let ok = 0;
    try {
      ok = this.ex.engine_preview_toml(this.ptr, textBuf.ptr, textBuf.len, mode, sizePx);
    } finally {
      this.freeBytes(textBuf);
    }
    if (!ok) return null;

    const { canvas, renderer } = this.ensurePreviewRenderer(sizePx);
    renderer.uploadAtlas(null);
    renderer.clear();
    if (this.ex.engine_preview_has_nest(this.ptr)) {
      const nestBytes = new Uint8Array(
        this.ex.memory.buffer,
        this.ex.engine_preview_nest_scene_ptr(this.ptr),
        SCENE_BYTE_LENGTH,
      );
      renderer.drawScene(nestBytes);
    }
    const petBytes = new Uint8Array(
      this.ex.memory.buffer,
      this.ex.engine_preview_scene_ptr(this.ptr),
      SCENE_BYTE_LENGTH,
    );
    renderer.drawScene(petBytes);
    const dataUrl = canvas.toDataURL('image/png');
    if (key) this.previewCache.set(key, dataUrl);
    return dataUrl;
  }

  /** Renders a crisp sticker preview PNG DataURL for a spritesheet pet pack. */
  renderSheetPreview(
    jsonText: string,
    imageBytes: Uint8Array,
    mode: 0 | 1 | 2 = 0,
    sizePx = 280,
    cacheKey?: string,
  ): string | null {
    const key = cacheKey ? `${cacheKey}:${mode}:${sizePx}` : undefined;
    if (key && this.previewCache.has(key)) {
      return this.previewCache.get(key)!;
    }
    const jsonBuf = this.allocBytes(encoder.encode(jsonText));
    const imgBuf = this.allocBytes(imageBytes);
    let ok = 0;
    try {
      ok = this.ex.engine_preview_sheet(this.ptr, jsonBuf.ptr, jsonBuf.len, imgBuf.ptr, imgBuf.len, mode, sizePx);
    } finally {
      this.freeBytes(jsonBuf);
      this.freeBytes(imgBuf);
    }
    if (!ok) return null;

    const w = this.ex.engine_preview_atlas_w(this.ptr);
    const h = this.ex.engine_preview_atlas_h(this.ptr);
    const lvls = this.ex.engine_preview_atlas_levels(this.ptr);
    const levels: Uint8Array[] = [];
    for (let i = 0; i < lvls; i++) {
      const ptr = this.ex.engine_preview_atlas_level_ptr(this.ptr, i);
      const len = this.ex.engine_preview_atlas_level_len(this.ptr, i);
      if (ptr && len) {
        levels.push(new Uint8Array(this.ex.memory.buffer, ptr, len));
      }
    }

    const { canvas, renderer } = this.ensurePreviewRenderer(sizePx);
    renderer.uploadAtlas(w && h && levels.length ? { width: w, height: h, levels } : null);
    renderer.clear();
    if (this.ex.engine_preview_has_nest(this.ptr)) {
      const nestBytes = new Uint8Array(
        this.ex.memory.buffer,
        this.ex.engine_preview_nest_scene_ptr(this.ptr),
        SCENE_BYTE_LENGTH,
      );
      renderer.drawScene(nestBytes);
    }
    const petBytes = new Uint8Array(
      this.ex.memory.buffer,
      this.ex.engine_preview_scene_ptr(this.ptr),
      SCENE_BYTE_LENGTH,
    );
    renderer.drawScene(petBytes);
    const dataUrl = canvas.toDataURL('image/png');
    if (key) this.previewCache.set(key, dataUrl);
    return dataUrl;
  }
}
