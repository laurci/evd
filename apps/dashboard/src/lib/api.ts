import { createWebClient } from "@evd/sdk/web";

export const api = createWebClient(window.location.origin);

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
