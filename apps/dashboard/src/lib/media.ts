import type { MediaItem } from "@evd/sdk";
import { api, type Crowd } from "@/lib/api";
import { dayAfter } from "@/lib/history";
import { atClock } from "@/lib/period";
import { festivalDay, type Act } from "@/lib/schedule";

const WIDTH = 1080;
const HEIGHT = 1920;
const MIN_WIDTH = 720;
const COVER_WIDTH = 360;
export const MAX_SECONDS = 15;
const MAX_VIDEO_MB = 64;

export const MEDIA_FILES = "image/*,video/mp4,video/quicktime,.mp4,.mov";

/** What files need, for people who prepare them. */
export const MEDIA_RULES = [
  `Portrait, 9:16, ${WIDTH} × ${HEIGHT} at best and at least ${MIN_WIDTH} wide`,
  "Photos as JPEG or PNG",
  `Videos as MP4 or MOV, up to ${MAX_SECONDS} seconds and ${MAX_VIDEO_MB} MB`,
  "Crop and cut them before you upload them",
];

/** Newest first. */
export const loadMedia = ({ festivalId }: Crowd): Promise<MediaItem[]> => api.media.list({ festivalId }).then(({ items }) => items);

/** When stories about a show reach the app. */
export const storiesFrom = ({ from }: Pick<Act, "from">) => atClock(dayAfter(festivalDay(from)), "09:00");

/** Its message says what's wrong with a file, after its name. */
class UnusableFile extends Error {}

export const whyNot = (error: unknown) =>
  error instanceof UnusableFile ? error.message : "couldn't be uploaded. Check your connection and try again.";

function checkSize(width: number, height: number) {
  const isPortrait = Math.abs(width / height - WIDTH / HEIGHT) < 0.01;
  if (!isPortrait) throw new UnusableFile(`is ${width} × ${height}. It has to be 9:16, such as ${WIDTH} × ${HEIGHT}.`);
  if (width < MIN_WIDTH) throw new UnusableFile(`is only ${width} × ${height}. It would look blurry, so use at least ${MIN_WIDTH} × ${(MIN_WIDTH / WIDTH) * HEIGHT}.`);
}

async function toJpeg(image: CanvasImageSource, width: number, quality: number): Promise<Uint8Array<ArrayBuffer>> {
  const canvas = new OffscreenCanvas(width, Math.round((width / WIDTH) * HEIGHT));
  canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
  const jpeg = await canvas.convertToBlob({ type: "image/jpeg", quality });
  return new Uint8Array(await jpeg.arrayBuffer());
}

async function readPhoto(file: File) {
  const image = await createImageBitmap(file).catch(() => {
    throw new UnusableFile("can't be opened here. Save it as a JPEG first.");
  });
  checkSize(image.width, image.height);
  const photo = await toJpeg(image, Math.min(WIDTH, image.width), 0.88);
  return { file: { case: "photo" as const, value: photo }, cover: await toJpeg(image, COVER_WIDTH, 0.8) };
}

const once = (video: HTMLVideoElement, event: "loadeddata" | "seeked") =>
  new Promise<void>((resolve, reject) => {
    video.addEventListener(event, () => resolve(), { once: true });
    video.addEventListener("error", () => reject(new UnusableFile("can't be played here. Export it as an MP4 with H.264.")), { once: true });
  });

async function readVideo(file: File) {
  if (file.size > MAX_VIDEO_MB * 1024 * 1024) throw new UnusableFile(`is ${Math.round(file.size / 1024 / 1024)} MB. Videos can be up to ${MAX_VIDEO_MB} MB.`);
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (new TextDecoder().decode(bytes.subarray(4, 8)) !== "ftyp") throw new UnusableFile("isn't an MP4 or MOV video.");

  const url = URL.createObjectURL(file);
  const video = Object.assign(document.createElement("video"), { muted: true, preload: "auto", src: url });
  try {
    await once(video, "loadeddata");
    if (video.videoWidth === 0) throw new UnusableFile("can't be played here. Export it as an MP4 with H.264.");
    checkSize(video.videoWidth, video.videoHeight);
    if (video.duration > MAX_SECONDS + 0.5) throw new UnusableFile(`is ${Math.round(video.duration)} seconds long. Videos can be up to ${MAX_SECONDS} seconds.`);
    video.currentTime = Math.min(0.5, video.duration / 2);
    await once(video, "seeked");
    return { file: { case: "video" as const, value: bytes }, cover: await toJpeg(video, COVER_WIDTH, 0.8) };
  } finally {
    video.removeAttribute("src");
    URL.revokeObjectURL(url);
  }
}

export async function uploadMedia(performanceId: number, file: File) {
  const isVideo = file.type.startsWith("video/") || /\.(mp4|mov)$/i.test(file.name);
  await api.media.upload({ performanceId, ...(await (isVideo ? readVideo(file) : readPhoto(file))) });
}
