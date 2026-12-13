import { createClient, type Client, type Transport } from "@connectrpc/connect";
import { fromBinary } from "@bufbuild/protobuf";
import {
  Attendees,
  Bracelets,
  EventSchema,
  Festivals,
  Groups,
  Installation,
  Messaging,
  Payments,
  Places,
  Media,
  Schedule,
  type Event,
} from "./gen/evd/v1/evd_pb.js";

export * from "./gen/evd/v1/evd_pb.js";
export { create } from "@bufbuild/protobuf";
export { base64Encode } from "@bufbuild/protobuf/wire";
export { timestampDate, timestampFromDate } from "@bufbuild/protobuf/wkt";

export interface EvdClient {
  attendees: Client<typeof Attendees>;
  installation: Client<typeof Installation>;
  bracelets: Client<typeof Bracelets>;
  festivals: Client<typeof Festivals>;
  groups: Client<typeof Groups>;
  places: Client<typeof Places>;
  media: Client<typeof Media>;
  schedule: Client<typeof Schedule>;
  messaging: Client<typeof Messaging>;
  payments: Client<typeof Payments>;
}

export function createEvdClient(transport: Transport): EvdClient {
  return {
    attendees: createClient(Attendees, transport),
    installation: createClient(Installation, transport),
    bracelets: createClient(Bracelets, transport),
    festivals: createClient(Festivals, transport),
    groups: createClient(Groups, transport),
    places: createClient(Places, transport),
    media: createClient(Media, transport),
    schedule: createClient(Schedule, transport),
    messaging: createClient(Messaging, transport),
    payments: createClient(Payments, transport),
  };
}

export function decodeEvent(bytes: Uint8Array): Event {
  return fromBinary(EventSchema, bytes);
}

export interface EventFilter {
  festivalId: number;
  bracelets?: string[];
  groups?: number[];
}
