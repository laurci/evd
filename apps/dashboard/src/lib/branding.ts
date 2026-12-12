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
export function visible(hex: string): string {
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

const MAX_LOGO_BYTES = 1_000_000;
const LOGO_HEIGHT = { min: 64, max: 512 };
/** The header has room for a logo this many times as wide as it is high. */
const MAX_LOGO_RATIO = 5;

export const LOGO_RULES = `400\u00a0×\u00a080\u00a0px fits best. PNG only, up to 1\u00a0MB, ${LOGO_HEIGHT.min} to ${LOGO_HEIGHT.max}\u00a0px high, and square or up to ${MAX_LOGO_RATIO} times as wide.`;

function checkLogo({ width, height }: ImageBitmap): string | null {
  const size = `This logo is ${width} × ${height} px.`;
  if (height < LOGO_HEIGHT.min || height > LOGO_HEIGHT.max) {
    return `${size} It has to be ${LOGO_HEIGHT.min} to ${LOGO_HEIGHT.max} px high.`;
  }
  if (width < height) return `${size} It can't be higher than it is wide.`;
  return width > height * MAX_LOGO_RATIO ? `${size} It can be at most ${MAX_LOGO_RATIO} times as wide as it is high.` : null;
}

/** The header shows it 28 px high, so this is sharp on any screen. */
const STORED_LOGO_HEIGHT = 128;

/** The logo, no bigger than it has to be, or what's wrong with the file. */
export async function readLogo(file: File): Promise<{ logo: Uint8Array } | { problem: string }> {
  if (file.type !== "image/png") return { problem: "The logo has to be a PNG file." };
  if (file.size > MAX_LOGO_BYTES) {
    return { problem: `This logo is ${(file.size / 1_000_000).toFixed(1)} MB. It can be up to 1 MB.` };
  }
  const unreadable = { problem: "The browser can't open this logo. Export it as PNG again." };
  const image = await createImageBitmap(file).catch(() => null);
  if (!image) return unreadable;
  const problem = checkLogo(image);
  if (problem) return { problem };
  const scale = Math.min(1, STORED_LOGO_HEIGHT / image.height);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(image.width * scale);
  canvas.height = Math.round(image.height * scale);
  const context = canvas.getContext("2d");
  if (!context) return unreadable;
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  const png = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  return png ? { logo: new Uint8Array(await png.arrayBuffer()) } : unreadable;
}
