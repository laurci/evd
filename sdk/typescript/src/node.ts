import { create } from "@bufbuild/protobuf";
import type { Interceptor } from "@connectrpc/connect";
import { createGrpcTransport } from "@connectrpc/connect-node";
import { createEvdClient, type EventFilter, type EvdClient } from "./index.js";
import { SubscribeRequestSchema, type Event } from "./gen/evd/v1/evd_pb.js";

export interface NodeClientOptions {
  baseUrl: string;
  apiKey: string;
}

function bearer(apiKey: string): Interceptor {
  return (next) => (req) => {
    req.header.set("authorization", `Bearer ${apiKey}`);
    return next(req);
  };
}

export function createNodeClient({ baseUrl, apiKey }: NodeClientOptions): EvdClient {
  return createEvdClient(createGrpcTransport({ baseUrl, interceptors: [bearer(apiKey)] }));
}

export function subscribe(
  client: EvdClient,
  filter: EventFilter = {},
  signal?: AbortSignal,
): AsyncIterable<Event> {
  return client.messaging.subscribe(
    create(SubscribeRequestSchema, { bracelets: filter.bracelets ?? [], groups: filter.groups ?? [] }),
    { signal },
  );
}

export { createEvdClient };
