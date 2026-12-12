import type { EvdClient } from "@evd/sdk";
import { createWebClient } from "@evd/sdk/web";

/** For events, and their maps and places. For who is there, use the `Crowd` of the current event. */
export const api = createWebClient(window.location.origin);

/** Answers for the attendees, bracelets, groups and payments at an event. */
export interface Crowd {
  api: EvdClient;
  url: string;
  /** Whether they're made up. */
  demo: boolean;
}

const everyone: Crowd = { api, url: window.location.origin, demo: false };

export function crowdOf(festivalId: number, demoFestivals: number[]): Crowd {
  if (!demoFestivals.includes(festivalId)) return everyone;
  const url = `${window.location.origin}/demo/${festivalId}`;
  return { api: createWebClient(url), url, demo: true };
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

export function login() {
  const returnTo = encodeURIComponent(window.location.pathname + window.location.search);
  window.location.href = `/auth/login?return_to=${returnTo}`;
}

export async function logout() {
  await fetch("/auth/logout", { method: "POST", credentials: "include" });
  window.location.href = "/";
}
