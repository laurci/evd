import { createGrpcWebTransport } from "@connectrpc/connect-web";
import { createEvdClient, decodeEvent, type EventFilter, type EvdClient } from "./index.js";
import type { Event } from "./gen/evd/v1/evd_pb.js";

export function createWebClient(baseUrl: string = globalThis.location?.origin ?? ""): EvdClient {
  return createEvdClient(createGrpcWebTransport({ baseUrl, fetch: (input, init) => fetch(input, { ...init, credentials: "include" }) }));
}

export type ConnectionState = "connecting" | "open" | "closed";

export interface EventConnection {
  /** Nothing is called back after this. */
  close(): void;
}

export function eventsUrl(base: string, filter: EventFilter): string {
  const url = new URL(`${base.replace(/\/$/, "")}/ws`);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.searchParams.set("festival", String(filter.festivalId));
  for (const b of filter.bracelets ?? []) url.searchParams.append("bracelet", b);
  for (const g of filter.groups ?? []) url.searchParams.append("group", String(g));
  return url.toString();
}

export function connectEvents(
  base: string,
  filter: EventFilter,
  onEvent: (event: Event) => void,
  onState?: (state: ConnectionState) => void,
): EventConnection {
  let socket: WebSocket | undefined;
  let closed = false;
  let backoff = 500;

  const open = () => {
    onState?.("connecting");
    socket = new WebSocket(eventsUrl(base, filter));
    socket.binaryType = "arraybuffer";
    socket.onopen = () => {
      backoff = 500;
      onState?.("open");
    };
    socket.onmessage = (msg) => {
      if (msg.data instanceof ArrayBuffer) onEvent(decodeEvent(new Uint8Array(msg.data)));
    };
    socket.onclose = () => {
      if (closed) return;
      onState?.("closed");
      setTimeout(open, backoff);
      backoff = Math.min(backoff * 2, 10_000);
    };
  };

  open();
  return {
    close() {
      closed = true;
      socket?.close();
    },
  };
}

export { createEvdClient };
