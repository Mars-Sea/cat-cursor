// Plays the exact 7 bundled Cat Cursor WAV cues via Web Audio API.

const CUE_FILES: Record<number, string> = {
  1: '/audio/meow.wav',
  2: '/audio/mew.wav',
  3: '/audio/pat.wav',
  4: '/audio/brush.wav',
  5: '/audio/fall.wav',
  6: '/audio/purr.wav',
  7: '/audio/sleep.wav',
};

export class SoundEngine {
  private ctx: AudioContext | null = null;
  private readonly buffers = new Map<number, AudioBuffer>();
  private readonly loading = new Set<number>();
  private activeSource: AudioBufferSourceNode | null = null;

  private ensureContext(): AudioContext | null {
    if (typeof window === 'undefined') return null;
    if (!this.ctx) {
      const Ctor = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (!Ctor) return null;
      this.ctx = new Ctor();
    }
    if (this.ctx.state === 'suspended') {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  preload() {
    const ctx = this.ensureContext();
    if (!ctx) return;
    for (const codeStr of Object.keys(CUE_FILES)) {
      void this.loadBuffer(Number(codeStr));
    }
  }

  private async loadBuffer(code: number): Promise<AudioBuffer | null> {
    if (this.buffers.has(code)) return this.buffers.get(code)!;
    const url = CUE_FILES[code];
    if (!url || this.loading.has(code)) return null;
    const ctx = this.ensureContext();
    if (!ctx) return null;
    this.loading.add(code);
    try {
      const res = await fetch(url);
      if (!res.ok) return null;
      const arr = await res.arrayBuffer();
      const decoded = await ctx.decodeAudioData(arr);
      this.buffers.set(code, decoded);
      return decoded;
    } catch {
      return null;
    } finally {
      this.loading.delete(code);
    }
  }

  stop() {
    if (this.activeSource) {
      try {
        this.activeSource.stop();
      } catch {
        // Ignore already stopped source
      }
      this.activeSource = null;
    }
  }

  play(cueCode: number) {
    if (!cueCode || !CUE_FILES[cueCode]) return;
    const ctx = this.ensureContext();
    if (!ctx) return;
    const cached = this.buffers.get(cueCode);
    if (cached) {
      this.startBuffer(ctx, cached);
      return;
    }
    void this.loadBuffer(cueCode).then((buf) => {
      if (buf && this.ctx) {
        this.startBuffer(this.ctx, buf);
      }
    });
  }

  private startBuffer(ctx: AudioContext, buffer: AudioBuffer) {
    this.stop();
    const src = ctx.createBufferSource();
    const gain = ctx.createGain();
    gain.gain.value = 0.72;
    src.buffer = buffer;
    src.connect(gain);
    gain.connect(ctx.destination);
    src.onended = () => {
      if (this.activeSource === src) {
        this.activeSource = null;
      }
    };
    this.activeSource = src;
    try {
      src.start();
    } catch {
      this.activeSource = null;
    }
  }
}
