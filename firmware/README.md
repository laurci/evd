# evd firmware

Separate cargo workspace (target `riscv32imc-unknown-none-elf`, ESP32-C3, Rust 1.100) on
`esp-hal` 1.2 + `esp-rtos` 0.4 (embassy executor) + `esp-radio` 1.0.0-beta.1.
Wire types come from `../crates/evd-protocol`; every link carries postcard frames with COBS
framing (`0x00` delimiter).

| crate | role |
|---|---|
| `bracelet` | The display bracelet (XIAO ESP32-C3 + 1.47" ST7789, pins below). Advertises over BLE from `E6:D0` + the low four bytes of its efuse MAC and takes messages from basestation adverts, like `ble-beacon`. Until it knows its wearer it shows a QR code of `EVD:<bracelet id>` for the app to scan, and every 10 s sends `AppEvent::WhoAmI`; the API answers a paired bracelet with `Payload::Paired { wearer }`, and the screen switches to "Hi <name>" and the latest notification. It keeps nothing across restarts, so after a reboot it asks again. When both buttons are held for 5 s, it turns the display off (backlight held low, panel in sleep mode) and deep-sleeps. The right button wakes it, which restarts it. Only the right button can: the C3 wakes from deep sleep only on GPIO0–5. |
| `basestation` | Single chip on USB. Passively scans BLE and, every second, writes `AirFrame::Backhaul { station, up: StationUp::Report { seen } }` to USB serial: every advertiser whose address starts with `E6:D0`, with its RSSI smoothed by an exponential moving average (each advert weighs 50%), kept for 5 s after it goes quiet. Forwards events found in bracelet adverts (`StationUp::Event`) and their acks (`StationUp::Delivered`), and advertises what the API sends down (`StationDown::Deliver`/`Receipt`) for up to 10 s or until acked. Sends a `Hello` at boot. No logging, the USB link carries only frames. Station id from `EVD_STATION_ID` at build time. |
| `ble-beacon` | Headless test bracelet: advertises (non-connectable, ~1 s) from the static random address `E6:D0` + the low four bytes of its efuse MAC. Every 20 s it sends a `FindFriend` event, repeated in its adverts until the server's receipt arrives, and logs each message addressed to it once (repeats are counted and ignored). |
| `link-test` | (Legacy, from the two-chip basestation.) Bench test for a UART between two boards. Flash the same image on both: each sends a ping (its MAC + seq) every 500 ms and logs `sent/received/gaps/garbled` every 5 s. Feature `swap-pins` flips TX/RX. |
| `display-demo` | Bracelet display and buttons bring-up: Pong on the Waveshare 1.47" ST7789V3 (172x320 portrait, `mipidsi` at 80 MHz SPI, drawn into a full-frame buffer at 30 fps). Hold the left or right button to move your paddle along the bottom against a CPU paddle at the top; press either to serve. First to 5 wins. Sleeps like the bracelet: after 5 idle minutes or a 5 s hold of both buttons, until the right button is pressed. |

A basestation is one C3 on a USB cable to the laptop running `evd-bridge` (`cargo run -p evd-bridge -- /dev/cu.usbmodemA /dev/cu.usbmodemB ...`), which opens one API gateway session per station. The 2.4 GHz band at the venue was too noisy for a radio backhaul, so basestations are cabled.

## Pins

The basestation needs no pins: USB carries power and data.

Bracelet display (XIAO ESP32-C3 → Waveshare 1.47" LCD):

| LCD | GPIO |
|---|---|
| BL | 4 (D2) |
| RST | 6 |
| DC | 7 |
| CS | 21 |
| CLK | 8 |
| DIN | 10 |

Bracelet buttons, each to ground (internal pull-up, active low):

| Button | XIAO pin | GPIO |
|---|---|---|
| Left | D9 | 9 |
| Right | D3 | 5 |

GPIO9 is the chip's boot pin, so holding the left button while the board resets puts it in download mode.

## Build and flash

```sh
cargo install espflash
cd firmware
cargo run --release -p bracelet
EVD_STATION_ID=1 cargo run --release -p basestation
```

`cargo run` flashes and opens the monitor (`espflash flash --monitor --chip esp32c3`).
Log level: `ESP_LOG` in `.cargo/config.toml`.

Compile-time env:

| var | crate | meaning |
|---|---|---|
| `EVD_STATION_ID` | `basestation` | `u16`; it is also the place id in the API |
| `EVD_WIFI_SSID`, `EVD_WIFI_PASSWORD`, `EVD_TEST_HOST` | `wifi-test` | WPA2 network (2.4 GHz only) and an IPv4 HTTP server on :8000 |

`cargo build` for the whole workspace needs these set (dummy values work).

## Messaging over adverts

Nothing connects: both directions ride in BLE advertisements as manufacturer data (company id `0xFFFF`, postcard payload, at most 27 bytes, see `evd_protocol::advert`).

- Bracelet advert: `BraceletAdvert { id, event, got }`. `id` comes first, so its 6 bytes sit right after the company id where a phone can read them (iOS hides BLE addresses); the merchant app lists bracelets it hears at -40 dBm or stronger with their owner's name, and the merchant confirms the name with the person before charging. Pairing uses the QR code on the bracelet's screen instead, so a nearby stranger's bracelet can't be paired by accident. `event` is the pending application event with a sequence number, repeated until a `Receipt` for it arrives; `got` acknowledges the last message received.
- Basestation advert: `StationAdvert::Deliver { to, msg, payload }` or `StationAdvert::Receipt { to, seq }`, rotated through its outbox.
- Duplicates are dropped at every hop: the bracelet remembers the last 16 message ids, each basestation forwards an event again only after 3 s, and the API handles each `(bracelet, seq)` event and each delivered message id once.
