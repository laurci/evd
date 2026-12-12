import type { EvdClient } from "@evd/sdk";
import { createWebClient } from "@evd/sdk/web";

/** For events, and their maps and places. For who is there, use the `Crowd` of the current event. */
export const api = createWebClient(window.location.origin);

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
  return { festivalId, api: createWebClient(url), url, demo: true };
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
