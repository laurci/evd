# evd — event dynamics

A platform for building interactive crowd experiences at festivals. Every attendee gets a bracelet. Basestations around the grounds hear the bracelets, work out where people are (nearest point of interest), and push messages back to them. Organizers build experiences on top through the SDKs, and watch everything live on the dashboard.

The demo event is **Mountain Please**, the smallest trap festival in Europe.

evd is not multi-tenant. Every organizer runs their own installation (API, dashboard and databases) and configures it for their festival: see [API configuration](#api-configuration).

## How it fits together

```
 bracelet (ESP32-C3 + Waveshare display)
   │  beacon every ~1 s ──────────────┐            ┌── BLE ── attendee / merchant phone
   │  ◄── messages (target: id/group) │            │          (pairing, payments)
   ▼                                  ▼            │
 basestation  ┌──────────────┐ UART ┌──────────────┐  WiFi/TCP   ┌─────────────────────────┐
              │ radio C3     │◄────►│ uplink C3    │◄───────────►│ evd-api                 │
              │ ESP-NOW/BLE  │ COBS │ WiFi STA     │  :7070      │  gRPC + gRPC-web :8080  │
              └──────────────┘      └──────────────┘             │  /ws live events        │
                                                                 │  dashboard (static)     │
                                                                 │  SQLite   — app data    │
                                                                 │  ClickHouse — telemetry │
                                                                 └───────────┬─────────────┘
                                         ┌───────────────────────────────────┼───────────────┐
                                   Swift SDK (iOS app)            TypeScript SDK (servers)   dashboard
```

### Bracelets

- ESP32-C3 with a Waveshare display, one button, a buzzer/vibration motor.
- Each bracelet has a unique MAC starting with the vendor prefix **`E6:D0`**: a locally administered unicast range, which marks the bracelet as ours. The remaining 4 bytes are its serial number (`BraceletId` in `crates/evd-protocol`).
- It is paired to an attendee from the organizer's mobile app over BLE. The attendee's demographics come from the profile they fill in when they sign up in the app, and are used to filter analytics.

### Localization

Bracelets **advertise**, and basestations listen. Each basestation reports `(bracelet, rssi)` sightings, and the API picks the nearest basestation: the loudest one, with a margin so that radio noise doesn't make people flicker between places (`crates/evd-api/src/locate.rs`). The margin is a guess until it has been tried with real bracelets. Every basestation is anchored to a point of interest (stage, bar, entrance…).

Organizers set those places up on the dashboard's Map page: upload the festival map as an SVG (up to 4 MB, text as outlines, images embedded; `examples/festival-maps` has three to try), click it to add a place, and give the place its basestation's number, which is the `EVD_STATION_ID` the basestation was flashed with. Places store their position as a fraction of the map's width and height, so they stay where they are when the map is replaced.

Time spent at each place comes from the sightings in ClickHouse: for every minute, the place that heard the bracelet loudest on average (`crates/evd-api/src/history.rs`).

Beacons go out roughly once a second. To keep thousands of bracelets from colliding in lockstep, each bracelet uses one of 11 **pairwise-coprime intervals around 1 s** (967, 971, … 1031 ms; see `evd_protocol::beacon`), plus 0–10 ms of random jitter. Two bracelets that collide once only line up again after `lcm(a, b)` ms, about 16 minutes.

**Open decision: ESP-NOW or BLE advertising for the beacon and message path.** The protocol types don't depend on the transport. The firmware scaffold uses ESP-NOW (250-byte frames, RSSI on receive, cheap broadcast). BLE stays for phone ↔ bracelet.

### Basestations

Each basestation has two ESP32-C3s talking over UART:

- **radio**: talks to the bracelets (ESP-NOW/BLE) and turns air frames into gateway frames.
- **uplink**: WiFi station that keeps a TCP connection to the API gateway (`:7070`) and bridges UART ⇄ TCP.

The two chips exist because ESP-NOW has to share a channel with whatever AP the WiFi uplink is on. Splitting them frees the radio.

The same framing is used everywhere: **postcard + COBS** (`0x00`-delimited) over the air, over UART and over TCP. Types live in `crates/evd-protocol` (`air`, `gateway`).

### Messaging and groups

Messages can be sent to one bracelet, to a group, or to everyone. Groups are friends at the event together: they can find each other, and they get notified when someone in the crew does something interesting (pays at a bar, walks up to a stage). Bracelets learn their group membership through `JoinGroup` payloads, so a basestation can broadcast group messages and each bracelet filters for itself.

### Payments

A merchant app on a phone creates a charge, either a **fixed amount** or a **basket of items** from the merchant's inventory. It then runs the payment as a series of BLE transactions with the attendee's bracelet: write the request, the bracelet shows the amount, the attendee presses to approve or holds to decline, and the bracelet notifies the response. Finally the phone settles the charge with the API. The byte layouts are in `evd_protocol::ble`.

### Data

- **SQLite** (via sqlx) holds application data: attendee accounts and profiles, bracelets, groups, the festival map, places, merchants, items, charges. Migrations are in `crates/evd-api/migrations`.
- **ClickHouse** holds analytics and everything that comes from the devices: sightings and device events. The schema is in `clickhouse/schema.sql`. This data feeds the dashboard's heatmaps and flow maps, filtered by demographics.

### API

`evd-api` (axum + tonic + tokio) serves everything on one port:

| What | Where |
|---|---|
| gRPC (h2c) and gRPC-web, `evd.v1.*` services | `:8080/evd.v1.<Service>/<Method>` |
| Live events: binary WebSocket frames, each one a protobuf `evd.v1.Event` | `:8080/ws` |
| Auth: OIDC (Google, restricted to the org domain) | `:8080/auth/*` |
| Dashboard SPA (static files) | `:8080/` |
| Basestation gateway (TCP, postcard + COBS) | `:7070` |

The contract is `proto/evd/v1/evd.proto`, with seven services: Installation, Attendees, Bracelets, Groups, Places, Messaging, Payments.

## Repository layout

```
proto/evd/v1/          gRPC contract (source of truth for API, SDKs, dashboard)
crates/evd-protocol/   no_std wire types: ids, beacon timing, air/gateway frames, BLE layouts
crates/evd-proto/      generated tonic/prost code
crates/evd-api/        the API server
hardware/              CAD, enclosures, PCB and other hardware design files
firmware/              separate cargo workspace (riscv32imc, esp-hal + embassy)
  bracelet/
  basestation-radio/
  basestation-uplink/
sdk/typescript/        @evd/sdk: server-to-server (Node gRPC) + browser (gRPC-web, WebSocket)
sdk/swift/             Evd Swift package: gRPC client + CoreBluetooth bracelet link
apps/dashboard/        Vite + React + TS + Tailwind + shadcn SPA
apps/mountainplease-ios/  demo iOS app (SwiftUI, sh.deadlock.mountainplease)
clickhouse/            ClickHouse schema
```

## Getting started

Prerequisites: Rust (the toolchain is pinned by `rust-toolchain.toml`; rustup installs it), `protoc`, Node 22+ with pnpm, Docker, and Xcode 26 with `xcodegen` for iOS. For firmware you also need `espflash`.

```sh
docker compose up -d clickhouse     # analytics store, schema applied on first start
pnpm install && pnpm -r build       # SDK + dashboard (dashboard lands in apps/dashboard/dist)
cargo run -p evd-api                # http://localhost:8080
```

To see the dashboard with mock data, start the API in demo mode. It fills an in-memory database with made-up attendees, bracelets, groups, payments and places on a map, and simulates a crowd moving between them. You can edit that map too, and the crowd follows. Nothing is saved, and your real database isn't touched:

```sh
EVD_DATABASE_URL=demo cargo run -p evd-api
```

Dashboard dev server, with the API proxied:

```sh
pnpm dev:dashboard                   # http://localhost:5173
```

iOS app: run `xcodegen generate` in `apps/mountainplease-ios` and open the project. Each developer signs with their own Apple team through `Config/Local.xcconfig` (copy `Local.xcconfig.example`). Sign in with Apple needs a team in the paid Apple Developer Program. If you change `MP_BUNDLE_ID`, add your bundle ID, plus the same with `.dev` for debug builds, to `EVD_APPLE_CLIENT_IDS` on the API, or it rejects your sign-ins.

Firmware: see `firmware/README.md`.

### API configuration

| Variable | Default |
|---|---|
| `EVD_FESTIVAL_NAME` | `Mountain Please`: the name shown on the dashboard |
| `EVD_HTTP_ADDR` | `0.0.0.0:8080` |
| `EVD_GATEWAY_ADDR` | `0.0.0.0:7070` |
| `EVD_DATABASE_URL` | `sqlite://evd.db`, or `demo` for mock data |
| `EVD_DASHBOARD_DIR` | `apps/dashboard/dist` |
| `EVD_CLICKHOUSE_URL` / `_USER` / `_PASSWORD` / `_DATABASE` | `http://localhost:8123` / `evd` / `evd` / `evd` |
| `EVD_APPLE_CLIENT_IDS` | `sh.deadlock.mountainplease,sh.deadlock.mountainplease.dev`: the app bundle IDs whose Apple sign-ins are accepted |
| `EVD_OIDC_ISSUER`, `EVD_OIDC_CLIENT_ID`, `EVD_OIDC_CLIENT_SECRET`, `EVD_OIDC_ALLOWED_DOMAIN` | unset = dev mode, everyone is `dev@localhost` |

## Status

This is a hackathon scaffold. Working end to end today:

- protocol types (with tests)
- the gateway ingesting basestation frames into ClickHouse and the live event bus
- gRPC and gRPC-web serving `Installation.Settings`, `Attendees`, `Places`, `Bracelets.List`, `Bracelets.Visits`, `Groups.List`, `Payments.ListMerchants`, `Payments.ListCharges` and `Messaging.Subscribe`
- attendee accounts: Sign in with Apple in the iOS app, then a profile (name, birth year, gender, country)
- nearest-place computation: sightings become `Moved` events and each bracelet's current place
- the dashboard's Overview, Map (live heatmap and map editor), Audience, Bracelets and Groups pages, and a profile for everyone with a bracelet: visits, time at each place, personal heatmap and payments
- the `/ws` live stream and the static dashboard

Every other RPC returns `UNIMPLEMENTED`.

Next up:

- OIDC login flow and API keys. Until then only the attendee's own RPCs check who is calling: the dashboard, its live feed and `Attendees.Audience` are open to anyone who can reach the API. That includes each person's name, demographics, live location, movement history and payments, and anyone who can reach the API can also edit the map and its places. Don't expose a real festival's API publicly before this is done
- creating groups from the app
- the downlink from the API to basestations for `Messaging.Send`
- pairing and payments end to end
- TestFlight signing in GitHub Actions
