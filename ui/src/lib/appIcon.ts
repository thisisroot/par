// Renders Par's vector squircle + 3-blade feather mark at exact Windows sizes
// from the current App color palette (always using dark-icon surface contrast
// so it stays crisp on both dark and light Windows taskbars).

import { buildPalette, ICE_HEX } from "./color";

function renderIconCanvas(hex: string, size: number): HTMLCanvasElement {
  const pal = buildPalette(hex, "dark");
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d")!;
  ctx.clearRect(0, 0, size, size);

  const s = size / 100;
  const pad = size <= 24 ? 2 * s : 3 * s;
  const w = size - pad * 2;
  const r = w * 0.24;

  // Rounded squircle background matching icons/icon.png
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(pad, pad, w, w, r);
  ctx.clip();

  const bg = ctx.createLinearGradient(0, 0, size, size);
  bg.addColorStop(0, pal["--par-ink-3"]);
  bg.addColorStop(0.55, pal["--par-ink-1"]);
  bg.addColorStop(1, pal["--par-ink-0"]);
  ctx.fillStyle = bg;
  ctx.fillRect(pad, pad, w, w);

  // Subtle top-left accent glow
  const glow = ctx.createRadialGradient(size * 0.22, size * 0.16, 0, size * 0.22, size * 0.16, size * 0.72);
  glow.addColorStop(0, pal["--par-app-glow-1"]);
  glow.addColorStop(1, "transparent");
  ctx.fillStyle = glow;
  ctx.fillRect(pad, pad, w, w);
  ctx.restore();

  // Thin specular rim for contrast on both dark and light taskbars
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(pad + 0.5, pad + 0.5, w - 1, w - 1, r);
  ctx.strokeStyle = size <= 32 ? "rgba(255,255,255,0.46)" : "rgba(255,255,255,0.28)";
  ctx.lineWidth = Math.max(1, size * 0.025);
  ctx.stroke();
  ctx.restore();

  // 3-blade Par feather mark (scaled from ParMark's 0..48 coordinate space)
  const small = size <= 32;
  const scale = (size * (small ? 0.75 : 0.68)) / 48;
  const ox = size * (small ? 0.16 : 0.18);
  const oy = size * (small ? 0.14 : 0.16);
  const c0 = small ? "#ffffff" : pal["--par-mark-ice-0"] || "#ffffff";
  const c1 = pal["--par-mark-ice-1"] || "#bfe0ff";
  const c2 = small ? pal["--par-mark-ice-1"] || "#bfe0ff" : pal["--par-mark-ice-2"] || "#62aef8";

  const drawBlade = (angleDeg: number, dScale: number, alpha: number) => {
    ctx.save();
    ctx.translate(ox + 9 * scale, oy + 40 * scale);
    ctx.rotate((angleDeg * Math.PI) / 180);
    ctx.scale(scale * dScale, scale * dScale);
    ctx.globalAlpha = alpha;
    const grad = ctx.createLinearGradient(0, -34, 24, 0);
    grad.addColorStop(0, c0);
    grad.addColorStop(0.55, c1);
    grad.addColorStop(1, c2);
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.bezierCurveTo(2, -14, 10, -28, 22, -35);
    ctx.bezierCurveTo(18, -19, 10, -7, 0, 0);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  };

  // Back, middle, front feather blades (stronger opacity at <= 32px for taskbar legibility)
  drawBlade(42, 0.76, small ? 0.8 : 0.56);
  drawBlade(20, 0.9, small ? 0.92 : 0.78);
  drawBlade(-4, 1.0, 1.0);

  return canvas;
}

function canvasToRgba(canvas: HTMLCanvasElement): number[] {
  const ctx = canvas.getContext("2d")!;
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  return Array.from(data);
}

async function canvasToPngBytes(canvas: HTMLCanvasElement): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (!blob) return reject(new Error("toBlob failed"));
      void blob.arrayBuffer().then((buf) => resolve(new Uint8Array(buf)));
    }, "image/png");
  });
}

function buildIcoFile(frames: Array<{ size: number; png: Uint8Array }>): Uint8Array {
  const headerSize = 6 + frames.length * 16;
  const totalSize = headerSize + frames.reduce((sum, f) => sum + f.png.length, 0);
  const out = new Uint8Array(totalSize);
  const view = new DataView(out.buffer);

  view.setUint16(0, 0, true); // reserved
  view.setUint16(2, 1, true); // type = icon
  view.setUint16(4, frames.length, true);

  let offset = headerSize;
  frames.forEach((f, i) => {
    const base = 6 + i * 16;
    out[base] = f.size >= 256 ? 0 : f.size;
    out[base + 1] = f.size >= 256 ? 0 : f.size;
    out[base + 2] = 0; // palette
    out[base + 3] = 0; // reserved
    view.setUint16(base + 4, 1, true); // color planes
    view.setUint16(base + 6, 32, true); // bpp
    view.setUint32(base + 8, f.png.length, true);
    view.setUint32(base + 12, offset, true);
    out.set(f.png, offset);
    offset += f.png.length;
  });

  return out;
}

export async function generateAppIconPayload(
  hex: string,
  bigSize: number,
  smallSize: number
): Promise<{
  bigRgba: number[];
  bigSize: number;
  smallRgba: number[];
  smallSize: number;
  icoBytes: number[];
}> {
  const effectiveHex = hex || ICE_HEX;
  const bigCanvas = renderIconCanvas(effectiveHex, bigSize);
  const smallCanvas = renderIconCanvas(effectiveHex, smallSize);

  const icoSizes = [16, 20, 24, 32, 40, 48, 64];
  const frames = await Promise.all(
    icoSizes.map(async (sz) => ({
      size: sz,
      png: await canvasToPngBytes(renderIconCanvas(effectiveHex, sz))
    }))
  );
  const ico = buildIcoFile(frames);

  return {
    bigRgba: canvasToRgba(bigCanvas),
    bigSize,
    smallRgba: canvasToRgba(smallCanvas),
    smallSize,
    icoBytes: Array.from(ico)
  };
}
