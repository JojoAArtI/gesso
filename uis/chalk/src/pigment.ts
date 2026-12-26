import { useEffect, useState } from "preact/hooks";

const known = new Map<string, Promise<string | null>>();

/** The strongest colour in an icon, as "h s". Null for grey icons, which use the ink. */
function pigment(url: string): Promise<string | null> {
  let found = known.get(url);
  if (!found) known.set(url, (found = read(url)));
  return found;
}

async function read(url: string): Promise<string | null> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const canvas = new OffscreenCanvas(24, 24);
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.drawImage(img, 0, 0, 24, 24);
  const { data } = ctx.getImageData(0, 0, 24, 24);

  // Vote for a hue, weighted by how colourful and solid each pixel is.
  const bins = Array.from({ length: 24 }, () => ({ weight: 0, x: 0, y: 0, s: 0 }));
  let solid = 0;
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b, a] = [data[i] / 255, data[i + 1] / 255, data[i + 2] / 255, data[i + 3] / 255];
    const max = Math.max(r, g, b);
    const d = max - Math.min(r, g, b);
    solid += a;
    if (a < 0.5 || d < 0.12) continue;
    const h = (max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4) * 60;
    const w = d * a;
    const bin = bins[Math.floor(h / 15) % 24];
    bin.weight += w;
    bin.x += Math.cos((h * Math.PI) / 180) * w;
    bin.y += Math.sin((h * Math.PI) / 180) * w;
    bin.s += (d / max) * w;
  }
  const top = bins.reduce((a, b) => (b.weight > a.weight ? b : a));
  if (top.weight < solid * 0.04) return null;
  const hue = ((Math.atan2(top.y, top.x) * 180) / Math.PI + 360) % 360;
  return `${hue.toFixed(0)} ${Math.min(80, Math.max(38, (top.s / top.weight) * 80)).toFixed(0)}%`;
}

export function usePigment(url: string | null) {
  const [value, set] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    set(null);
    if (url) pigment(url).then((v) => live && set(v), () => {});
    return () => void (live = false);
  }, [url]);
  return value;
}
