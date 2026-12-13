# evd — event dynamics

## Why

A festival is for the music and the people, yet everyone spends it on their phone: to check the schedule, find their friends, and pay. evd replaces the static festival bracelet with a dynamic one, on custom hardware we built for it (CAD in `hardware/`), so those things happen on the wrist and the phone can stay in the pocket.

evd is not a standalone app for attendees. Organizers build it into their own festival app with the SDKs, and in return get data on how their festival is used: where people are, near which points of interest, and when.

For attendees:

- **Pay** at bars and stands with the bracelet, from a refillable credit balance. Built: merchants charge a basket to a nearby bracelet after checking the wearer's name, and people see their balance, what they spent and every payment in the app, where they top up with [Stripe](#top-ups-with-stripe). Not built yet: refunds.
- **Find friends** and organize meetups. Built: groups in the app, with where everyone was last, and a bracelet asking where a friend is. Not built yet: meetups.
- **Get notified** on the wrist when they need to be somewhere. Built: people pick artists on the schedule in the app, and their bracelet reminds them before the start. Not built yet: messages from the organizer (`Messaging.Send`).
- **Interactions** specific to the venue or event: light shows, games, rewards. Not built yet.

For organizers:

- **Location and behavior data**: heatmaps and flow maps tied to the timing of what happens at the event and to demographics. For example, when someone buys something, what they buy, and where they go next. Built: live and historical heatmaps and flow maps filtered by age, gender and country, and each attendee's visits and payments. Not built yet: tying purchases to where people go next.
- **Advertising** on the bracelet's screen, which attendees already watch. Not built yet.
- **A personal recap** of each attendee's day and festival, like Instagram stories: where they were, with footage from the festival's film crews and photos from their own gallery. Not built yet.
- **Analytics** after the event, and capacity planning during it. Built: how many people are at each place, live and at any past minute, and the time they spend there.
- **Data for partner merchants** selling at the festival. Built: each merchant's sales history. Not built yet: sharing or reselling the data.

## Overview

A platform for building interactive crowd experiences at festivals. Every attendee gets a bracelet. Basestations around the grounds hear the bracelets, work out where people are (nearest point of interest), and push messages back to them. Organizers build experiences on top through the SDKs, and watch everything live on the dashboard.

The demo event is **Mountain Please**, the smallest trap festival in Europe.

evd is not multi-tenant. Every organizer runs their own installation (API, dashboard and databases) and configures it themselves: see [API configuration](#api-configuration). One installation can hold several events, which organizers create and switch between in the dashboard's header, and edit or delete on its Settings page. Each event (`Festival` in the API, where an `Event` is a live update) has its own name, dates, two colors, logo, app, map and places. The dashboard takes on the colors and logo of the event it shows, except for the heatmap and flow map. A basestation is at one event at a time: to reuse it at another, delete its place first.

Events share no data. Organizers make an app for each event with the SDK, and enter its bundle ID under **App** on the event's Settings page. Apple signs that ID into every login, so whoever signs in with the app becomes an attendee of that event, and the bracelet they pair, their groups and their payments stay there. Someone who goes to two events has an account at each, and one bracelet can be worn by different people at different events. What a basestation hears belongs to the event whose map it is on at that moment, and to no event while it is on none. Deleting an event deletes its people, merchants and payments too.

## How it fits together

```
 bracelet (ESP32-C3 + Waveshare display)
   │  beacon every ~1 s ──────────────┐            ┌── BLE ── attendee / merchant phone
   │  ◄── messages (target: id/group) │            │          (pairing, payments)
   ▼                                  ▼            │
 basestation  ┌──────────────┐  USB  ┌──────────────┐   TCP    ┌─────────────────────────┐
              │ ESP32-C3     │──────►│ laptop       │─────────►│ evd-api                 │
              │ BLE scan     │ COBS  │ evd-bridge   │  :7070   │  gRPC + gRPC-web :8080  │
              └──────────────┘       └──────────────┘          │  /ws live events        │
                                                               │  dashboard (static)     │
                                                               │  SQLite   — app data    │
                                                               │  ClickHouse — telemetry │
                                                               └─────────────┬───────────┘
                                         ┌───────────────────────────────────┼───────────────┐
                                   Swift SDK (iOS app)            TypeScript SDK (servers)   dashboard
```

### Bracelets

- ESP32-C3 with a Waveshare display, one button, a buzzer/vibration motor.
- Each bracelet has a unique MAC starting with the vendor prefix **`E6:D0`**: a locally administered unicast range, which marks the bracelet as ours. The remaining 4 bytes are its serial number (`BraceletId` in `crates/evd-protocol`).
- It is paired to an attendee by scanning the QR code on its screen with the attendee app. The attendee's demographics come from the profile they fill in when they sign up in the app, and are used to filter analytics.

### Localization

Bracelets **advertise**, and basestations listen. Each basestation reports `(bracelet, rssi)` sightings, and the API picks the nearest basestation: the loudest one, with a margin so that radio noise doesn't make people flicker between places (`crates/evd-api/src/locate.rs`). The margin is a guess until it has been tried with real bracelets. Every basestation is anchored to a point of interest (stage, bar, entrance…).

Organizers set those places up under **Map** on the dashboard's Settings page: upload the festival map as an SVG, PNG, JPEG or WebP (`examples/festival-maps` has some to try), click it to add a place, pick its icon ([Lucide](https://lucide.dev/icons)), and give the place its basestation's number, which is the `EVD_STATION_ID` the basestation was flashed with. Places store their position as a fraction of the map's width and height, so they stay where they are when the map is replaced. An SVG can be up to 4 MB and needs its text as outlines and its images embedded. Bigger photos are shrunk in the browser before they are uploaded.

The dashboard turns an SVG into a 3D model (`apps/dashboard/src/lib/map-model.ts`): it reads each shape's form, size and color to tell trees, tents, buildings, stages, gates, water and paths apart. Buildings and trees then block the heat, nobody stands in water, and the flow map follows the paths. Where a drawing is read wrong, name the shape, group or layer after what it is: `tree`, `tent`, `building`, `stage`, `gate`, `water` or `path`, or `flat` to leave it lying on the ground. Photos stay flat.

How the crowd spreads around a basestation, and the way people take between two of them, are estimates: the API only knows which basestation heard them.

Time spent at each place comes from the sightings in ClickHouse: for every minute, the place that heard the bracelet loudest on average (`crates/evd-api/src/history.rs`). The flow map comes from the same data: the places each bracelet went through, in order.

Beacons go out roughly once a second. To keep thousands of bracelets from colliding in lockstep, each bracelet uses one of 11 **pairwise-coprime intervals around 1 s** (967, 971, … 1031 ms; see `evd_protocol::beacon`), plus 0–10 ms of random jitter. Two bracelets that collide once only line up again after `lcm(a, b)` ms, about 16 minutes.

Bracelets advertise over BLE, and basestations scan BLE only. The `bracelet` firmware (the one with a screen) and the headless `ble-beacon` firmware both do.

### Basestations

Each basestation is one ESP32-C3 on a USB cable to a laptop. It listens for BLE adverts from addresses that start with `E6:D0` and reports every bracelet it hears, with a smoothed RSSI, once a second. `evd-bridge` on the laptop reads the basestations' serial ports and opens one connection to the API gateway (`:7070`) for each of them:

```sh
EVD_GATEWAY_ADDR=127.0.0.1:7070 cargo run -p evd-bridge -- /dev/ttyACM0 /dev/ttyACM1   # /dev/cu.usbmodem… on a Mac
```

They are cabled because the 2.4 GHz band at the venue was too noisy to carry the reports by radio.

To try two of them, make an event with the map `examples/festival-maps/two-basestations.svg`. It has a stage and a shop next to it, and a ring in front of each for its place. A basestation can only be at one event, so delete its place at any other event first. Put the two a few meters apart: a bracelet only moves to the other place once that basestation hears it 8 dB louder. The heatmap follows right away, but the flow map counts whole minutes, so stay a minute or two at each.

The same framing is used everywhere: **postcard + COBS** (`0x00`-delimited) over USB and over TCP. Types live in `crates/evd-protocol` (`air`, `gateway`).

### Messaging and groups

Messages can be sent to one bracelet, to a group, or to everyone. Groups are friends at the event together, made in the app: they can find each other, and they get notified when someone in the crew does something interesting (pays at a bar, walks up to a stage). Bracelets learn their group membership through `JoinGroup` payloads, so a basestation can broadcast group messages and each bracelet filters for itself.

Whoever creates a group is its admin. Admins add people, remove them, and make others admins. There are two ways in:

- a QR code that people show in the app, for an admin to scan. It works for 10 minutes.
- an invite link, `/join/<bundle ID>/<code>` on the API's address, which the app sends as a text message to someone in the phone's contacts or through any other app. It works for 7 days, or until someone is removed from the group. The page behind it opens the app with `<bundle ID>://join/<code>`, so the app has to register its bundle ID as a URL scheme.

People in a group see each other's name, picture and the last place their bracelet was heard, with the time. The app keeps that on the phone, to show it without a connection. Other attendees don't, only the organizers on the dashboard, where pictures come from `/photos/<ID>` and need the dashboard's login. It ends for whoever leaves. When the last admin leaves, whoever has been in the group the longest becomes one. A group ends with its last member.

### The app's home screen

It shows the 12 hours before and after the moment the app was opened as a calendar, with a button for only the favourites, and leads to the full schedule at the end. Until the first artist plays, it shows the first day of the event instead: a countdown in the hour before the first show, and then who plays. The row of stories above the calendar is empty: it keeps the space for videos and photos that people will be offered. Their picture in one corner opens the settings, and the balance in the other one the wallet: top-ups, what they spent so far, and the history of both. Payments belong to whoever made them, so they stay there after the bracelet is unpaired.

While the app is open it stays connected to the API (`Attendees.Watch`), so it shows right away when an organizer unpairs the bracelet on the dashboard, or when it is paired on another phone. If the connection breaks, it connects again and catches up.

### Schedule and reminders

Organizers put artists on the dashboard's Schedule page, each on a stage from the event's map, by clicking on the timeline or by importing a file. Attendees see the schedule in the app and mark who they're interested in. Their bracelet reminds them 30 minutes before the start, or anything from 1 minute to 24 hours if they change it.

The easiest file is a CSV with a line for everyone who plays. It can be separated by commas, semicolons or tabs, and has to be saved as UTF-8:

```csv
artist,stage,day,start,end
Irina Rimes,Main stage,2026-12-31,20:00,21:30
Khidja,Forest stage,2026-12-31,23:30,01:00
```

YAML and JSON work too, as a list of the same five fields or grouped under days or stages. An end that isn't after the start is on the next day, and times are in the time zone of the browser that imports them. A new file replaces the schedule, and artists who stay on it keep the people who are interested in them.

A reminder goes out through the basestation nearest to the bracelet, every 10 seconds until the bracelet confirms it, and no later than the start. Bracelets that no basestation hears in that time miss it. One message holds 13 characters, so a long artist name is cut short: `Subcarpati` and `30m`.

### Payments

The organiser adds merchants on the dashboard's Payments page, which shows each one's **link code**. The merchant app (the `MountainPleaseMerchant` target) trades that code for a terminal token once, then the merchant edits their stand name and items, taps items into a basket, and charges the total. The phone then lists the bracelets it hears at -40 dBm or stronger with their wearers' names (`Terminal.LookUpBracelets`, one call for the whole crowd at the stand). The merchant taps who's paying, checks the name with them, and confirms, which settles the charge with that bracelet. What was in the basket is kept with the charge, so the dashboard knows who buys what. The History tab shows today's takings and past sales (`Terminal.History`). The API approves a charge when the bracelet is paired at the merchant's event and its wearer's balance covers it, and publishes the result on the live event stream. The merchant sees whether a bracelet was declined or its balance was too low.

A balance is what someone topped up without what they paid from it (the `balances` view in SQLite). To top up, they pick an amount in the app, which opens Stripe's native sheet, so card details never reach evd. The API asks Stripe whether a top-up was paid when the app opens the wallet, and again before it turns a bracelet down for a low balance, so there is no webhook to set up and money can't get lost when someone closes the app early. A top-up that wasn't paid is canceled when they start another one, or after an hour.

Without a Stripe key there are no balances: any bracelet paired at the event pays, and those payments take nothing from a balance later.

### Data

- **SQLite** (via sqlx) holds application data: attendee accounts, profiles and pictures, bracelets, groups, the festival map, places, merchants, items, charges. Migrations are in `crates/evd-api/migrations`.
- **ClickHouse** holds analytics and everything that comes from the devices: sightings and device events. The schema is in `clickhouse/schema.sql`. This data feeds the dashboard's heatmaps and flow maps, filtered by demographics.

### API

`evd-api` (axum + tonic + tokio) serves everything on one port:

| What | Where |
|---|---|
| gRPC (h2c) and gRPC-web, `evd.v1.*` services | `:8080/evd.v1.<Service>/<Method>` |
| Live events: binary WebSocket frames, each one a protobuf `evd.v1.Event`. The first says where everyone is, then come the changes | `:8080/ws?festival=<id>` |
| Dashboard login with Google or another OIDC provider: see [Dashboard login](#dashboard-login) | `:8080/auth/*` |
| The page behind a group's invite link, see [Messaging and groups](#messaging-and-groups) | `:8080/join/<bundle ID>/<code>` |
| Dashboard SPA (static files) | `:8080/` |
| Basestation gateway (TCP, postcard + COBS) | `:7070` |

The contract is `proto/evd/v1/evd.proto`, with eleven services: Installation, Festivals, Attendees, AttendeeGroups, Bracelets, Groups, Places, Schedule, Messaging, Payments, Terminal.

## Production cost

The bracelets in this repo are prototypes built from dev boards. [`boms/`](boms/) estimates what a production bracelet would cost at a run of 10,000, in two versions that differ in their display:

| At 10,000 bracelets | TFT ([BOM](boms/bracelet_tft_bom_10000.csv)) | AMOLED ([BOM](boms/bracelet_amoled_bom_10000.csv)) |
| --- | --- | --- |
| Display | 1.47" IPS TFT, 172 × 320, ST7789 (the prototype's panel) | 1.47" AMOLED, 194 × 368, SH8501B |
| Electronics, per bracelet | $5.44 | $8.96 |
| Assembly, enclosure, strap, cover glass, charging cable and packaging, per bracelet | $2.30 | $2.45 |
| **Finished bracelet** | **$7.74** | **$11.41** |
| **The whole run** | **$77,400** | **$114,100** |

The AMOLED version costs $3.67 more per bracelet: $3.00 more for the panel, $0.52 more for its power supplies, level shifting and connector than the TFT needs for its backlight driver and connector, and $0.15 more to assemble. Both share the rest of the design:

- a Nordic nRF52810 for Bluetooth ($1.80), the largest cost after the display
- a protected 100 mAh LiPo ($0.60), budgeted for five days on a charge, which is still to be measured
- an accelerometer, a vibration motor, one button, a 4-layer PCB of about 18 × 35 mm, and magnetic charging contacts
- no heart rate sensor, Wi-Fi or touch screen

Most prices are targets, not supplier quotes: the BOMs say which. The totals leave out tooling such as the injection molds, engineering, certification, freight, taxes and parts lost to failed units.

The production design moves from the prototype's ESP32-C3 to the nRF52810, which has 24 KB of RAM and 192 KB of flash. The bracelet firmware needs more than that today, for the profile with its avatars and for drawing the screen, so a production bracelet needs either a slimmer firmware or a chip with more memory. There is no BOM for the basestations yet.

## Repository layout

```
proto/evd/v1/          gRPC contract (source of truth for API, SDKs, dashboard)
crates/evd-protocol/   no_std wire types: ids, beacon timing, air/gateway frames, BLE layouts
crates/evd-proto/      generated tonic/prost code
crates/evd-api/        the API server
crates/evd-bridge/     runs on the laptop: USB basestations to the API gateway
hardware/              CAD, enclosures, PCB and other hardware design files
boms/                  bills of materials for a production run of the bracelet
firmware/              separate cargo workspace (riscv32imc, esp-hal + embassy)
  bracelet/
  basestation/
  ble-beacon/          test bracelet that advertises over BLE
sdk/typescript/        @evd/sdk: server-to-server (Node gRPC) + browser (gRPC-web, WebSocket)
sdk/swift/             Evd Swift package: gRPC client + CoreBluetooth bracelet link
apps/dashboard/        Vite + React + TS + Tailwind + shadcn SPA
apps/mountainplease-ios/  demo iOS apps (SwiftUI): attendee (sh.deadlock.mountainplease) and merchant terminal (.merchant)
clickhouse/            ClickHouse schema
```

## Getting started

Prerequisites: Rust (the toolchain is pinned by `rust-toolchain.toml`; rustup installs it), `protoc`, Node 22+ with pnpm, Docker, and Xcode 26 with `xcodegen` for iOS. For firmware you also need `espflash`.

```sh
docker compose up -d clickhouse     # analytics store, schema applied on first start
pnpm install && pnpm -r build       # SDK + dashboard (dashboard lands in apps/dashboard/dist)
cargo run -p evd-api                # http://localhost:8080
```

To see the dashboard with mock data, start the API in demo mode. It fills an in-memory database with made-up attendees, bracelets, groups, payments and places on a map, and simulates a crowd moving between them. People of the same age, gender or country share made-up tastes, so there is something to find on the Insights page. You can edit that map too, and the crowd follows. Nothing is saved, and your real database isn't touched:

```sh
EVD_DATABASE_URL=demo cargo run -p evd-api
```

To show made-up crowds next to a real one, list the events that should get one, by their number in the `festivals` table. Everything else stays real. The crowds live in memory, use the places each event has on its map, and are served under `/demo/<event>`, where only the dashboard looks, so the apps never see them. An event needs at least one place when the API starts:

```sh
EVD_DEMO_EVENTS=1,3 cargo run -p evd-api
```

Dashboard dev server, with the API proxied:

```sh
pnpm dev:dashboard                   # http://localhost:5173
```

iOS app: run `xcodegen generate` in `apps/mountainplease-ios` and open the project. Each developer signs with their own Apple team through `Config/Local.xcconfig` (copy `Local.xcconfig.example`), which also sets the API both apps are built against (`MP_API_HOST`, `MP_API_PORT`, `MP_API_SECURE`; plain gRPC, so a raw TCP port rather than an HTTPS address). The default is `localhost:8080`. Sign in with Apple needs a team in the paid Apple Developer Program. It belongs to the first event. If you change `MP_BUNDLE_ID`, add your bundle ID, plus the same with `.dev` for debug builds, under **App** on the event's Settings page, or the API rejects your sign-ins. The merchant app (`MountainPleaseMerchant` scheme, bundle ID `$(MP_BUNDLE_ID).merchant`) doesn't use Sign in with Apple; it links with a code from the dashboard.

"Share on Instagram" needs the ID of a Facebook app that you create on [developers.facebook.com](https://developers.facebook.com/apps). Set it as `MP_FACEBOOK_APP_ID` in `Local.xcconfig`. Without it, stories are shared through the phone's own share sheet.

Firmware: see `firmware/README.md`.

### API configuration

| Variable | Default |
|---|---|
| `EVD_FESTIVAL_NAME` | `Mountain Please`: the name of the first event, until someone edits it on the dashboard |
| `EVD_HTTP_ADDR` | `0.0.0.0:8080` |
| `EVD_GATEWAY_ADDR` | `0.0.0.0:7070` |
| `EVD_DATABASE_URL` | `sqlite://evd.db`, or `demo` for mock data |
| `EVD_DEMO_EVENTS` | none: the numbers of the events that get a made-up crowd, such as `1,3` |
| `EVD_DASHBOARD_DIR` | `apps/dashboard/dist` |
| `EVD_MEDIA_DIR` | `media`: where the photos and videos that organizers upload are kept |
| `EVD_CLICKHOUSE_URL` / `_USER` / `_PASSWORD` / `_DATABASE` | `http://localhost:8123` / `evd` / `evd` / `evd` |
| `EVD_STRIPE_SECRET_KEY`, `EVD_STRIPE_PUBLISHABLE_KEY`, `EVD_CURRENCY` | unset = no top-ups or balances, `RON`: see [Top-ups with Stripe](#top-ups-with-stripe) |
| `EVD_OIDC_ISSUER`, `EVD_OIDC_CLIENT_ID`, `EVD_OIDC_CLIENT_SECRET`, `EVD_OIDC_ALLOWED`, `EVD_PUBLIC_URL` | unset = no login, everyone is `dev@localhost`: see [Dashboard login](#dashboard-login) |

### Dashboard login

Without a login, anyone who can reach the API can open the dashboard and change everything on it. To ask organizers to sign in with Google:

1. In the [Google Cloud console](https://console.cloud.google.com/auth/clients), create an OAuth client of the type "Web application", with the authorized redirect URI `<EVD_PUBLIC_URL>/auth/callback`.
2. Start the API with:

```sh
EVD_PUBLIC_URL=https://dashboard.example.com        # where people open the dashboard
EVD_OIDC_ISSUER=https://accounts.google.com
EVD_OIDC_CLIENT_ID=…
EVD_OIDC_CLIENT_SECRET=…
EVD_OIDC_ALLOWED=ana@example.com,example.org        # email addresses, and Google Workspace domains
```

Any other OIDC provider works too, if it signs with RS256 and says that an email address is verified. It needs email addresses in `EVD_OIDC_ALLOWED`, because only Google says which Workspace someone belongs to. A login lasts 7 days. Taking someone off the list and restarting the API ends theirs right away.

The login covers every call except the ones that attendee and merchant apps make, which check their own tokens, and `Places.List`. Basestations don't sign in.

### Top-ups with Stripe

1. In Stripe, open a sandbox (its test mode), then **Developers** → **API keys**, and copy both keys: the secret one starts with `sk_test_`, the publishable one with `pk_test_`. A restricted key works in place of the secret one, if it can write PaymentIntents.
2. Start the API with:

```sh
EVD_STRIPE_SECRET_KEY=sk_test_…
EVD_STRIPE_PUBLISHABLE_KEY=pk_test_…                # the API hands it to the app
EVD_CURRENCY=RON                                    # any currency with two decimals
```

3. Top up in the app with the test card `4242 4242 4242 4242`, any date in the future and any CVC. `4000 0000 0000 0002` is declined.

Test money is as good as real money at the bars. Before switching to live keys (`sk_live_…`, `pk_live_…`), start with a new database or empty the `top_ups` table.

Apple Pay is in the sheet for people with a card in Apple Wallet. It needs a [merchant ID](https://developer.apple.com/account/resources/identifiers/add/merchant) in the Apple team that signs the app, `merchant.$(MP_BUNDLE_ID)` unless you set `MP_MERCHANT_ID` in `Local.xcconfig`. Without it, signing fails. Stripe needs a certificate for it: download the request file under [iOS certificates](https://dashboard.stripe.com/settings/ios_certificates), use it to create an Apple Pay Payment Processing Certificate for the merchant ID at Apple, and upload that to Stripe.

## Status

This is a hackathon scaffold. Working end to end today:

- protocol types (with tests)
- the gateway ingesting basestation frames into ClickHouse and the live event bus
- gRPC and gRPC-web serving `Installation.Settings`, `Festivals`, `Attendees`, `AttendeeGroups`, `Places`, `Schedule`, `Bracelets.Pair`, `Bracelets.List`, `Bracelets.Visits`, `Bracelets.Paths`, `Bracelets.History`, `Bracelets.HistoryTimes`, `Groups.List`, `Payments.ListMerchants`, `Payments.CreateMerchant`, `Payments.ListCharges`, `Terminal` and `Messaging.Subscribe`
- attendee accounts: Sign in with Apple in the iOS app, then a profile (name, an optional picture, birth year, gender, country)
- the wallet in the iOS app: the balance, top-ups with Stripe, what they spent, and the history
- groups in the iOS app: creating them, adding people by QR code or invite link, admins, and where everyone was last
- nearest-place computation: sightings become `Moved` events and each bracelet's current place
- the schedule, and reminders on the bracelet for the artists someone is interested in
- USB basestations reporting through `evd-bridge`. Bracelets nobody has paired yet show up on the dashboard too, in a tab of their own under Users
- the dashboard's Overview (live heatmap and flow map, filtered by age, gender and country), History (the same two maps at any minute of a past day), Audience, Insights, Users, Groups, Schedule, Payments and Settings pages
- Insights: what people do, like and buy, for everyone or for any mix of age, gender, country, guest type, company, spending, places and products, compared with everyone else or with another audience. The dashboard works it all out from stays and payments, with the statistics in `apps/dashboard/src/lib/insights.ts` and `findings.ts`
- a page for every place, behind its pin on any map: who is there now, when it's busy, who likes it, what they buy there, where they come from and go next, and which act drew the biggest crowd
- a profile for everyone who signed up in the app, who also stays there without a bracelet (visits, time at each place, personal heatmap, a day as a timeline, what they buy and how they compare with people like them), for every group, and for every merchant (its products, and who is the keenest to buy each)
- the dashboard login with an OIDC provider, for the people on the organizer's list
- the `/ws` live stream and the static dashboard

Every other RPC returns `UNIMPLEMENTED`.

Next up:

- API keys, so that an organizer's own backend can use the SDK while the [dashboard login](#dashboard-login) is on. Without the login, everything but the apps' own calls is open to anyone who can reach the API: each person's name, demographics, live location, movement history and payments, and changing events, maps, places and merchants. Don't expose a real festival's API publicly without it
- the downlink from the API to basestations for `Messaging.Send`
- pairing and payments end to end on real phones, and refunds of what is left on a balance
- TestFlight signing in GitHub Actions
