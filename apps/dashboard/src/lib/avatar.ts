/** Each from 0 to 1. */
function hsb(hue: number, saturation: number, brightness: number): string {
  const lightness = brightness * (1 - saturation / 2);
  const ofLightness = (brightness - lightness) / Math.min(lightness, 1 - lightness);
  const turned = ((hue % 1) + 1) % 1;
  return `hsl(${(turned * 360).toFixed(1)} ${(ofLightness * 100).toFixed(1)}% ${(lightness * 100).toFixed(1)}%)`;
}

/** FNV-1a, 64 bits. */
function hash(text: string): bigint {
  return new TextEncoder()
    .encode(text)
    .reduce((seed, byte) => BigInt.asUintN(64, (seed ^ BigInt(byte)) * 0x100_0000_01b3n), 0xcbf2_9ce4_8422_2325n);
}

export interface Paint {
  /** For CSS. Always light enough for the page's background color on top. */
  background: string;
  initial: string;
}

/** The colors that `AvatarPaint` gives the same name in the app. */
export function paintOf(name: string): Paint {
  const trimmed = name.trim();
  const seed = hash(trimmed.toLowerCase());
  const fraction = (bit: bigint) => Number((seed >> bit) & 0xffn) / 255;
  const hue = fraction(0n);
  const spread = (0.14 + 0.12 * fraction(32n)) * (fraction(40n) < 0.5 ? 1 : -1);
  const at = (along: number, saturation: number) => hsb(hue + spread * along, saturation, 0.96);
  const [x, y] = [fraction(16n), fraction(24n)].map((part) => `${(30 + 40 * part).toFixed(0)}%`);
  return {
    background: `radial-gradient(circle at ${x} ${y}, ${at(0.5, 0.25)}, transparent 60%), linear-gradient(135deg, ${at(0, 0.55)}, ${at(0.5, 0.45)}, ${at(1, 0.55)})`,
    initial: [...trimmed][0]?.toUpperCase() ?? "",
  };
}
