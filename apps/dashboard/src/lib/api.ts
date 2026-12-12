import type { EvdClient } from "@evd/sdk";
import { createWebClient } from "@evd/sdk/web";

let signedOut = () => {};

/** `then` is called when the API says that nobody is signed in any more. */
export function onSignedOut(then: () => void) {
  signedOut = then;
}

const connect = (url: string) => createWebClient(url, () => signedOut());

/** For events, and their maps and places. For who is there, use the `Crowd` of the current event. */
export const api = connect(window.location.origin);

/** The attendees, bracelets, groups and payments at one event. */
export interface Crowd {
  festivalId: number;
  /** Answers for them. */
  api: EvdClient;
  url: string;
  /** Whether they're made up. */
  demo: boolean;
}

export function crowdOf(festivalId: number, demoFestivals: number[]): Crowd {
  if (!demoFestivals.includes(festivalId)) return { festivalId, api, url: window.location.origin, demo: false };
  const url = `${window.location.origin}/demo/${festivalId}`;
  return { festivalId, api: connect(url), url, demo: true };
}

export interface Me {
  email: string;
  name: string;
}

export async function fetchMe(): Promise<Me | null> {
  const res = await fetch("/auth/me", { credentials: "include" });
  if (res.status === 401) return null;
  if (!res.ok) throw new Error(`auth/me failed: ${res.status}`);
  return (await res.json()) as Me;
}

/** Brings people back to the page they're on. */
export const loginUrl = () => `/auth/login?return_to=${encodeURIComponent(window.location.pathname)}`;

export async function logout() {
  await fetch("/auth/logout", { method: "POST", credentials: "include" });
  window.location.href = "/";
}
