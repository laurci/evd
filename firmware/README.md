# evd firmware

Separate cargo workspace (target `riscv32imc-unknown-none-elf`, ESP32-C3, Rust 1.100) on
`esp-hal` 1.2 + `esp-rtos` 0.4 (embassy executor) + `esp-radio` 1.0.0-beta.1.
Wire types come from `../crates/evd-protocol`; every link carries postcard frames with COBS
framing (`0x00` delimiter).

| crate | role |
|---|---|
| `bracelet` | ESP-NOW beacon (`BraceletFrame::Beacon`) every `beacon::interval_ms(id)` + 0..10 ms jitter; receives `StationFrame::Deliver` and acks it. Radio MAC is overridden to the bracelet id (`E6:D0` + low 4 bytes of the efuse MAC). |
| `basestation-radio` | ESP-NOW ⇄ UART. Bracelet frames become `gateway::StationUp` (sightings carry rx RSSI); `StationDown::Deliver` from UART is broadcast over ESP-NOW. |
| `basestation-uplink` | WiFi STA + embassy-net. TCP to the API gateway (default port 7070), sends `StationUp::Hello`, then pipes bytes UART ⇄ TCP. Reconnects after 2 s. |

A basestation is two C3 boards: radio and uplink, cross-wired over UART1.

## Pins

| signal | GPIO |
|---|---|
| UART1 TX (both boards) | 21 |
| UART1 RX (both boards) | 20 |
| GND | GND (shared) |

Wire radio TX 21 → uplink RX 20, and uplink TX 21 → radio RX 20. The link runs at 921600 baud.

## Build and flash

```sh
cargo install espflash
cd firmware
cargo run --release -p bracelet
cargo run --release -p basestation-radio

EVD_WIFI_SSID=festival EVD_WIFI_PASSWORD=secret \
EVD_API_HOST=192.168.1.10 EVD_STATION_ID=3 \
  cargo run --release -p basestation-uplink
```

`cargo run` flashes and opens the monitor (`espflash flash --monitor --chip esp32c3`).
Log level: `ESP_LOG` in `.cargo/config.toml`.

Uplink compile-time env:

| var | required | meaning |
|---|---|---|
| `EVD_WIFI_SSID` | yes | WPA2 network |
| `EVD_WIFI_PASSWORD` | yes | |
| `EVD_API_HOST` | yes | API IPv4 address (no DNS yet) |
| `EVD_GATEWAY_PORT` | no | defaults to 7070 |
| `EVD_STATION_ID` | yes | `u16`; it is also the place id in the API |

`cargo build` for the whole workspace needs the uplink vars set too (dummy values work).

## Not done yet

- BLE GATT (identity + payment characteristics from `evd_protocol::ble`) on the bracelet
- group membership (`JoinGroup`/`LeaveGroup`): group-targeted deliveries are dropped for now
- button input, display driver (Waveshare board TBD), battery reading (beacons report 100%)
