import type { CSSProperties } from "react";
import type { Festival } from "@evd/sdk";

export type Colors = Pick<Festival, "primaryColor" | "highlightColor">;

export const EVD_COLORS: Colors = { primaryColor: "#96a1dd", highlightColor: "#e0833c" };

/** The dashboard's lightest surface, `--popover`. What stands out from it stands out from the others too. */
const SURFACE = "#202333";
const DARK_INK = "#0e101a";
const LIGHT_INK = "#ffffff";
/** What WCAG asks of buttons, lines and icons. */
const MIN_CONTRAST = 3;

/** Takes "#rrggbb" with or without the #, in any case. Null if it's anything else. */
export function parseHex(text: string): string | null {
  const [, digits] = /^#?([0-9a-f]{6})$/i.exec(text.trim()) ?? [];
  return digits ? `#${digits.toLowerCase()}` : null;
}

const channels = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = channels(hex).map((value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [light = 0, dark = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
}

const toHex = (rgb: number[]) => `#${rgb.map((value) => Math.round(value).toString(16).padStart(2, "0")).join("")}`;

/** The color itself, or just enough lighter to stand out on the dark dashboard: first as bright as its hue gets, then towards white. */
function visible(hex: string): string {
  const own = channels(hex);
  const bright = own.map((value) => (value * 255) / Math.max(...own, 1));
  for (const [from, to] of [[own, bright], [bright, own.map(() => 255)]] as const) {
    for (let step = 0; step <= 20; step++) {
      const lighter = toHex(from.map((value, i) => value + (((to[i] ?? value) - value) * step) / 20));
      if (contrast(lighter, SURFACE) >= MIN_CONTRAST) return lighter;
    }
  }
  return LIGHT_INK;
}

const inkOn = (hex: string) => (contrast(hex, DARK_INK) >= contrast(hex, LIGHT_INK) ? DARK_INK : LIGHT_INK);

export const isTooDark = (hex: string) => visible(hex) !== hex;

/** Gives an element and everything in it the event's colors. */
export function themeOf({ primaryColor, highlightColor }: Colors): CSSProperties {
  const [primary, highlight] = [visible(primaryColor), visible(highlightColor)];
  return {
    "--primary": primary,
    "--primary-foreground": inkOn(primary),
    "--ring": primary,
    "--highlight": highlight,
    "--highlight-foreground": inkOn(highlight),
  } as CSSProperties;
}

/** The logo is shown about 28 px high, so this stays sharp on any screen. */
const LOGO_BOX = { width: 512, height: 128 };

/** The logo as a PNG that fits its box, or null if the browser can't open it. */
export async function readLogo(file: File): Promise<Uint8Array | null> {
  if (file.type !== "image/png") return null;
  const image = await createImageBitmap(file).catch(() => null);
  if (!image) return null;
  const scale = Math.min(1, LOGO_BOX.width / image.width, LOGO_BOX.height / image.height);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(image.width * scale));
  canvas.height = Math.max(1, Math.round(image.height * scale));
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  const png = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  return png && new Uint8Array(await png.arrayBuffer());
}
