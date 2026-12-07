import type { AvatarSpec, AvatarState } from "./protocol";

/**
 * Layered portrait avatar on a canvas: a still photo plus soft-edged patches
 * (mouth half/open, eyes closed) cross-faded by voice loudness and blinking,
 * an additive neon layer, and cyberpunk overlays per state.
 * Layers come from an avatar pack (ui/public/avatars/<id>, docs/avatars.md).
 */

/** Cap redraws; 30 fps is plenty for a talking head and halves the cost. */
const FPS = 30;
/** Layer pixel size (square); eye coordinates are in this space. */
const SRC = 640;

const TINT: Record<AvatarState, string> = {
  connecting: "#8a8f98",
  idle: "#ffb347",
  listening: "#3ff0ff",
  thinking: "#c77dff",
  looking: "#fff27a",
  speaking: "#ff9a3c",
  error: "#ff3355",
};

const clamp = (v: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));

type Layers = {
  base: HTMLImageElement;
  mouthHalf: HTMLImageElement | null;
  mouthOpen: HTMLImageElement | null;
  eyesClosed: HTMLImageElement | null;
  glow: HTMLImageElement | null;
  eyes: [number, number][];
  maxOpen: number;
  tint: Record<AvatarState, string>;
};

function load(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(`cannot load ${src}`));
    img.src = src;
  });
}

/** Copy of `img` multiplied by a colour (for the RGB-split glitch). */
function tinted(img: HTMLImageElement, color: string): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = SRC;
  const g = c.getContext("2d")!;
  g.drawImage(img, 0, 0, SRC, SRC);
  g.globalCompositeOperation = "multiply";
  g.fillStyle = color;
  g.fillRect(0, 0, SRC, SRC);
  return c;
}

export class Avatar {
  private readonly ctx: CanvasRenderingContext2D;
  private layers: Layers | null = null;
  private red: HTMLCanvasElement | null = null;
  private cyan: HTMLCanvasElement | null = null;
  private state: AvatarState = "connecting";
  private level = 0;
  private mouth = 0;
  private glow = 0.3;
  private raf = 0;
  private lastFrame = 0;
  private nextBlink = performance.now() + 2500;
  private blinkStart = -1;
  private flashUntil = 0;
  private glitchUntil = 0;
  private nextGlitch = 0;
  /** Key of the pack being shown or loaded (id + origin), to skip repeat loads. */
  private loading = "";

  /** `origin` prefixes the pack's server paths ("" = same origin as the page). */
  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly origin = "",
  ) {
    this.ctx = canvas.getContext("2d")!;
    this.raf = requestAnimationFrame(this.frame);
  }

  /** Switch to a pack; the old one stays on screen until the new layers load. */
  setPack(spec: AvatarSpec | null): void {
    const key = spec ? `${spec.id}@${spec.base_url}` : "";
    if (key === this.loading) return;
    this.loading = key;
    if (!spec) {
      this.layers = null;
      this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
      return;
    }
    const url = (f: string) => `${this.origin}${spec.base_url}${encodeURIComponent(f)}`;
    const opt = (f?: string) => (f ? load(url(f)).catch(() => null) : Promise.resolve(null));
    const L = spec.layers;
    Promise.all([load(url(L.base)), opt(L.mouth_half), opt(L.mouth_open), opt(L.eyes_closed), opt(L.glow)])
      .then(([base, mouthHalf, mouthOpen, eyesClosed, glow]) => {
        if (this.loading !== key) return; // another pack was picked meanwhile
        this.layers = {
          base,
          mouthHalf,
          mouthOpen,
          eyesClosed,
          glow,
          eyes: spec.eyes,
          maxOpen: spec.max_open,
          tint: { ...TINT, ...spec.tint },
        };
        this.red = tinted(base, "#ff2050");
        this.cyan = tinted(base, "#20f0ff");
      })
      .catch((e) => console.warn("[Dixie] avatar:", e));
  }

  destroy(): void {
    cancelAnimationFrame(this.raf);
    this.raf = -1;
  }

  setState(state: AvatarState): void {
    if (state !== this.state && (state === "thinking" || state === "error")) this.glitchUntil = performance.now() + 220;
    this.state = state;
  }

  setLevel(value: number): void {
    this.level = value;
  }

  /** Camera-flash effect when a screenshot is taken. */
  flashScreenshot(): void {
    this.flashUntil = performance.now() + 250;
  }

  private frame = (now: number): void => {
    if (this.raf === -1) return;
    this.raf = requestAnimationFrame(this.frame);
    if (now - this.lastFrame < 1000 / FPS) return;
    this.lastFrame = now;
    this.fitCanvas();
    if (this.layers) this.draw(now, this.layers);
  };

  private fitCanvas(): void {
    const px = Math.min(SRC, Math.round(this.canvas.clientWidth * (window.devicePixelRatio || 1))) || SRC;
    if (this.canvas.width !== px) this.canvas.width = this.canvas.height = px;
  }

  private draw(now: number, L: Layers): void {
    const { ctx, state } = this;
    const S = this.canvas.width;
    const k = S / SRC;
    const t = now / 1000;
    const tint = L.tint[state];
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, S, S);

    // Subtle breathing so the still photo doesn't look frozen.
    const breathe = 1.012 + Math.sin(t * 1.4) * 0.004;
    ctx.setTransform(breathe * k, 0, 0, breathe * k, (S - SRC * breathe * k) / 2, (S - SRC * breathe * k) / 2 - Math.sin(t * 1.4) * 1.5 * k);

    // Glitch: random horizontal slices shifted (thinking / error / state change).
    if ((state === "thinking" || state === "error") && now > this.nextGlitch) {
      this.glitchUntil = now + 90 + Math.random() * 120;
      this.nextGlitch = now + (state === "error" ? 400 : 900) + Math.random() * 900;
    }
    const glitch = now < this.glitchUntil;
    ctx.drawImage(L.base, 0, 0, SRC, SRC);
    if (glitch) {
      // Source rect in the image's own pixels (packs are 640, but don't rely on it).
      const k = L.base.naturalWidth / SRC || 1;
      for (let i = 0; i < 5; i++) {
        const y = Math.random() * SRC;
        const h = 6 + Math.random() * 30;
        ctx.drawImage(L.base, 0, y * k, SRC * k, h * k, (Math.random() - 0.5) * 24, y, SRC, h);
      }
    }

    // Mouth: cross-fade closed -> half -> open by voice loudness.
    const mouthTarget = state === "speaking" ? clamp(this.level) : 0;
    this.mouth += (mouthTarget - this.mouth) * (mouthTarget > this.mouth ? 0.5 : 0.3);
    // Mostly the half-open mouth; the wide "ah" only shows faintly on loud peaks.
    const half = clamp(this.mouth * 2);
    const open = clamp((this.mouth - 0.7) * 1.6) * L.maxOpen;
    if (half > 0.02 && L.mouthHalf) {
      ctx.globalAlpha = half;
      ctx.drawImage(L.mouthHalf, 0, 0, SRC, SRC);
    }
    if (open > 0.02 && L.mouthOpen) {
      ctx.globalAlpha = open;
      ctx.drawImage(L.mouthOpen, 0, 0, SRC, SRC);
    }

    // Blink every 2.5-6 s, ~150 ms.
    if (this.blinkStart < 0 && now > this.nextBlink) this.blinkStart = now;
    if (this.blinkStart >= 0) {
      const p = (now - this.blinkStart) / 150;
      if (p >= 1) {
        this.blinkStart = -1;
        this.nextBlink = now + 2500 + Math.random() * 3500;
      } else if (L.eyesClosed) {
        ctx.globalAlpha = 1 - Math.abs(p * 2 - 1);
        ctx.drawImage(L.eyesClosed, 0, 0, SRC, SRC);
      }
    }

    // RGB split while glitching.
    if (glitch && this.red && this.cyan) {
      ctx.globalCompositeOperation = "lighter";
      ctx.globalAlpha = 0.35;
      ctx.drawImage(this.red, -5, 0, SRC, SRC);
      ctx.drawImage(this.cyan, 5, 0, SRC, SRC);
      ctx.globalCompositeOperation = "source-over";
    }

    // Neon lines + eyes glow: brighter with voice, pulsing when listening.
    const glowTarget =
      state === "speaking" ? 0.35 + this.mouth * 1.1
      : state === "listening" ? 0.55 + Math.sin(t * 5) * 0.25
      : state === "thinking" ? 0.3 + (Math.random() < 0.15 ? 0.5 : 0)
      : state === "looking" ? 0.7
      : state === "error" || state === "connecting" ? 0.05
      : 0.3 + Math.sin(t * 1.4) * 0.08;
    this.glow += (glowTarget - this.glow) * 0.35;
    ctx.globalCompositeOperation = "lighter";
    if (L.glow) {
      ctx.globalAlpha = clamp(this.glow);
      ctx.drawImage(L.glow, 0, 0, SRC, SRC);
      if (this.glow > 1) {
        ctx.globalAlpha = clamp(this.glow - 1);
        ctx.drawImage(L.glow, 0, 0, SRC, SRC);
      }
    }
    ctx.globalAlpha = clamp(0.25 + this.glow * 0.5);
    for (const [x, y] of L.eyes) {
      const g = ctx.createRadialGradient(x, y, 0, x, y, 26);
      g.addColorStop(0, tint);
      g.addColorStop(1, "transparent");
      ctx.fillStyle = g;
      ctx.fillRect(x - 26, y - 26, 52, 52);
    }
    ctx.globalCompositeOperation = "source-over";
    ctx.globalAlpha = 1;

    // Screen-space overlays (no breathing transform).
    ctx.setTransform(k, 0, 0, k, 0, 0);
    if (state === "looking") {
      // Scanner sweep.
      const y = ((t * 0.9) % 1) * (SRC + 120) - 60;
      const g = ctx.createLinearGradient(0, y - 40, 0, y + 6);
      g.addColorStop(0, "transparent");
      g.addColorStop(1, "rgba(255,242,122,0.55)");
      ctx.fillStyle = g;
      ctx.fillRect(0, y - 40, SRC, 46);
    }
    if (state === "connecting" || state === "error") {
      ctx.fillStyle = state === "error" ? "rgba(120,0,20,0.35)" : "rgba(8,10,16,0.55)";
      ctx.fillRect(0, 0, SRC, SRC);
    }
    // Scanlines: faint always, CRT feel.
    ctx.fillStyle = "rgba(0,0,0,0.10)";
    for (let y = (t * 20) % 4; y < SRC; y += 4) ctx.fillRect(0, y, SRC, 1);
    // Vignette in the state colour.
    const v = ctx.createRadialGradient(SRC / 2, SRC / 2, SRC * 0.32, SRC / 2, SRC / 2, SRC * 0.72);
    v.addColorStop(0, "transparent");
    v.addColorStop(1, "rgba(5,6,12,0.85)");
    ctx.fillStyle = v;
    ctx.fillRect(0, 0, SRC, SRC);
    ctx.strokeStyle = tint;
    ctx.globalAlpha = state === "listening" ? 0.5 + Math.sin(t * 5) * 0.3 : 0.45;
    const lw = 10;
    const pad = lw / 2;
    const r = SRC * 0.08 - pad;
    ctx.lineWidth = lw;
    ctx.beginPath();
    ctx.moveTo(pad + r, pad);
    ctx.arcTo(SRC - pad, pad, SRC - pad, SRC - pad, r);
    ctx.arcTo(SRC - pad, SRC - pad, pad, SRC - pad, r);
    ctx.arcTo(pad, SRC - pad, pad, pad, r);
    ctx.arcTo(pad, pad, SRC - pad, pad, r);
    ctx.closePath();
    ctx.stroke();
    ctx.globalAlpha = 1;
    if (now < this.flashUntil) {
      ctx.fillStyle = `rgba(255,255,255,${(((this.flashUntil - now) / 250) * 0.8).toFixed(2)})`;
      ctx.fillRect(0, 0, SRC, SRC);
    }
  }
}
