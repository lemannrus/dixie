import type { AvatarState } from "./protocol";

const NS = "http://www.w3.org/2000/svg";

const COLORS: Record<AvatarState, string> = {
  connecting: "#8a8f98",
  idle: "#3fd0c9",
  listening: "#5be37d",
  thinking: "#ffb547",
  looking: "#b07cff",
  speaking: "#57a6ff",
  error: "#ff5c6c",
};

function el<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | number>,
  parent?: Element,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  parent?.appendChild(node);
  return node;
}

/** Cap redraws; 30 fps is plenty for a talking head and halves the cost. */
const FPS = 30;

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

/**
 * Procedural SVG avatar. Mouth follows output loudness, eyes blink and
 * move with state. Swap for Live2D/VRM later behind the same API.
 */
export class Avatar {
  private state: AvatarState = "connecting";
  private level = 0;
  private mouth = 0;
  private color = COLORS.connecting;
  private gaze = { x: 0, y: 0 };
  private blinkUntil = 0;
  private nextBlink = performance.now() + 2000;
  private flashUntil = 0;

  private readonly root: SVGGElement;
  private readonly aura: SVGCircleElement;
  private readonly auraGlow: SVGCircleElement;
  private lastFrame = 0;
  private raf = 0;
  private readonly antennaBall: SVGCircleElement;
  private readonly eyes: SVGEllipseElement[];
  private readonly mouthPath: SVGPathElement;
  private readonly dots: SVGCircleElement[];
  private readonly flash: SVGCircleElement;

  constructor(svg: SVGSVGElement) {
    const defs = el("defs", {}, svg);
    const grad = el("radialGradient", { id: "skin", cx: "40%", cy: "35%", r: "75%" }, defs);
    el("stop", { offset: "0%", "stop-color": "#ffffff" }, grad);
    el("stop", { offset: "100%", "stop-color": "#dfe6f3" }, grad);
    // Fake glow (wide faint stroke + thin bright one): an animated SVG blur filter
    // costs a full re-blur every frame and starves games of GPU on the Deck.
    this.auraGlow = el("circle", { cx: 100, cy: 108, r: 84, fill: "none", "stroke-width": 14, opacity: 0.18 }, svg);
    this.aura = el("circle", { cx: 100, cy: 108, r: 84, fill: "none", "stroke-width": 4, opacity: 0.9 }, svg);
    this.root = el("g", {}, svg);

    el("line", { x1: 100, y1: 40, x2: 100, y2: 22, stroke: "#c3ccdc", "stroke-width": 4, "stroke-linecap": "round" }, this.root);
    this.antennaBall = el("circle", { cx: 100, cy: 18, r: 7 }, this.root);

    el("rect", { x: 34, y: 40, width: 132, height: 128, rx: 58, fill: "url(#skin)", stroke: "#c3ccdc", "stroke-width": 2 }, this.root);
    el("rect", { x: 50, y: 66, width: 100, height: 58, rx: 28, fill: "#1d2333" }, this.root);

    this.eyes = [78, 122].map((cx) => el("ellipse", { cx, cy: 94, rx: 9, ry: 12 }, this.root));
    el("ellipse", { cx: 62, cy: 138, rx: 10, ry: 6, fill: "#ffb3c1", opacity: 0.7 }, this.root);
    el("ellipse", { cx: 138, cy: 138, rx: 10, ry: 6, fill: "#ffb3c1", opacity: 0.7 }, this.root);

    this.mouthPath = el("path", { fill: "#3a2230", stroke: "#3a2230", "stroke-width": 4, "stroke-linecap": "round", "stroke-linejoin": "round" }, this.root);

    this.dots = [0, 1, 2].map(() => el("circle", { r: 5, opacity: 0 }, svg));
    this.flash = el("circle", { cx: 100, cy: 104, r: 96, fill: "#fff", opacity: 0 }, svg);

    this.raf = requestAnimationFrame(this.frame);
  }

  /** Stop animating (call when the host view unmounts). */
  destroy(): void {
    cancelAnimationFrame(this.raf);
    this.raf = -1;
  }

  setState(state: AvatarState): void {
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
    const t = now / 1000;
    const target = COLORS[this.state];
    this.color = target; // CSS transition handles smoothing
    this.aura.style.stroke = this.color;
    this.antennaBall.style.fill = this.color;

    // Aura breathing: faster when listening, steady when idle.
    const pulseSpeed = this.state === "listening" ? 6 : this.state === "thinking" ? 3 : 1.5;
    const pulse = 84 + Math.sin(t * pulseSpeed) * (this.state === "listening" ? 4 : 2) + this.mouth * 6;
    this.aura.setAttribute("r", pulse.toFixed(2));
    this.auraGlow.setAttribute("r", pulse.toFixed(2));
    this.auraGlow.style.stroke = this.color;

    // Gaze.
    const gazeTarget =
      this.state === "looking" ? { x: 6 * Math.sin(t * 2.5), y: -2 }
      : this.state === "thinking" ? { x: -5, y: -5 }
      : { x: Math.sin(t * 0.4) * 2, y: 0 };
    this.gaze.x = lerp(this.gaze.x, gazeTarget.x, 0.12);
    this.gaze.y = lerp(this.gaze.y, gazeTarget.y, 0.12);

    // Blink.
    if (now > this.nextBlink) {
      this.blinkUntil = now + 130;
      this.nextBlink = now + 2200 + Math.random() * 3500;
    }
    const blinking = now < this.blinkUntil;
    const eyeH = blinking ? 1.5 : this.state === "listening" ? 13 : 12;
    for (const [i, eye] of this.eyes.entries()) {
      eye.setAttribute("cx", ((i === 0 ? 78 : 122) + this.gaze.x).toFixed(2));
      eye.setAttribute("cy", (94 + this.gaze.y).toFixed(2));
      eye.setAttribute("ry", eyeH.toString());
      eye.style.fill = this.state === "error" ? COLORS.error : "#9ff3ff";
    }

    // Mouth: open with voice level, smile otherwise.
    const mouthTarget = this.state === "speaking" ? Math.min(1, this.level * 1.4) : 0;
    this.mouth = lerp(this.mouth, mouthTarget, 0.35);
    const smile = this.state === "error" ? -4 : 6;
    const open = this.mouth * 20;
    const w = 16 - this.mouth * 4;
    this.mouthPath.setAttribute(
      "d",
      `M ${100 - w} 146 Q 100 ${146 + smile - open * 0.2} ${100 + w} 146 Q 100 ${146 + smile + open} ${100 - w} 146 Z`,
    );

    // Gentle bob while speaking.
    const bob = this.state === "speaking" ? Math.sin(t * 8) * 1.5 * (0.3 + this.mouth) : Math.sin(t * 1.2) * 1;
    this.root.setAttribute("transform", `translate(0 ${bob.toFixed(2)})`);

    // Thinking dots orbit above the head.
    for (const [i, dot] of this.dots.entries()) {
      const show = this.state === "thinking" || this.state === "connecting";
      const a = t * 3 + (i * Math.PI * 2) / 3;
      dot.setAttribute("cx", (100 + Math.cos(a) * 30).toFixed(2));
      dot.setAttribute("cy", (14 + Math.sin(a) * 6).toFixed(2));
      dot.setAttribute("opacity", show ? (0.5 + 0.5 * Math.sin(a)).toFixed(2) : "0");
      dot.style.fill = this.color;
    }

    this.flash.setAttribute("opacity", now < this.flashUntil ? ((this.flashUntil - now) / 250 * 0.8).toFixed(2) : "0");
  };
}
