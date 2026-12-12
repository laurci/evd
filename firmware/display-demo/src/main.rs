#![no_std]
#![no_main]

extern crate alloc;

use core::fmt::Write as _;

use embassy_executor::Spawner;
use embassy_time::{Delay, Duration, Instant, Ticker};
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_9X18_BOLD};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::{RgbColor, Size};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use guillotine::buffered::BufferedTarget;
use guillotine::style::{AlignItems, JustifyContent};
use guillotine::*;
use log::info;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, Orientation, Rotation};

esp_bootloader_esp_idf::esp_app_desc!();

const WIDTH: u32 = 320;
const HEIGHT: u32 = 172;
// The 172-px panel sits centred in the controller's 240-px GRAM.
const PANEL_OFFSET: u16 = 34;
const SPI_FREQ: Rate = Rate::from_mhz(80);
const FRAME: Duration = Duration::from_millis(33);
const BOUNCE_HEIGHT: u32 = 64;
const BOUNCE_PERIOD_MS: u64 = 1200;

const CANVAS: Rgb565 = Rgb565::new(2, 3, 6);
const PANEL: Rgb565 = Rgb565::new(5, 10, 12);
const ACCENT: Rgb565 = Rgb565::new(31, 20, 0);
const BLOCK: Rgb565 = Rgb565::new(28, 8, 20);
const MUTED: Rgb565 = Rgb565::new(18, 40, 22);

struct Demo<'a> {
    block_top: u32,
    fps: &'a str,
}

impl Render for Demo<'_> {
    fn render(&self, cx: &Context<'_>) -> impl ElementBuilder {
        cx.column()
            .size(Size::new(WIDTH, HEIGHT))
            .padding(10)
            .gap(8)
            .background(CANVAS)
            .child(
                cx.row()
                    .align_items(AlignItems::Center)
                    .child(cx.text("MOUNTAIN PLEASE").flex_grow(1).font(Font::mono(&FONT_9X18_BOLD)))
                    .child(
                        cx.text("LIVE")
                            .padding((3, 6))
                            .background(ACCENT)
                            .text_color(Rgb565::BLACK)
                            .font(Font::mono(&FONT_6X10)),
                    ),
            )
            .child(
                cx.row()
                    .flex_grow(1)
                    .gap(10)
                    .child(
                        cx.column()
                            .width(72)
                            .align_items(AlignItems::Center)
                            .child(cx.div().size(Size::new(40, 40)).margin((self.block_top, 0, 0, 0)).background(BLOCK)),
                    )
                    .child(
                        cx.column()
                            .flex(1)
                            .padding(8)
                            .gap(6)
                            .background(PANEL)
                            .justify_content(JustifyContent::Center)
                            .child(cx.text("evd bracelet").font(Font::mono(&FONT_9X18_BOLD)))
                            .child(cx.text("smallest trap festival").font(Font::mono(&FONT_6X10)).text_color(MUTED))
                            .child(cx.text("in europe").font(Font::mono(&FONT_6X10)).text_color(MUTED))
                            .child(cx.text(self.fps).font(Font::mono(&FONT_6X10))),
                    ),
            )
    }
}

fn bounce(elapsed: Duration) -> u32 {
    let period = BOUNCE_PERIOD_MS;
    let t = elapsed.as_millis() % period;
    let height_above_floor = u64::from(BOUNCE_HEIGHT) * 4 * t * (period - t) / (period * period);
    BOUNCE_HEIGHT - u32::try_from(height_above_floor).unwrap_or(BOUNCE_HEIGHT)
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size: 128 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let spi = Spi::new(peripherals.SPI2, SpiConfig::default().with_frequency(SPI_FREQ).with_mode(Mode::_0))
        .expect("spi config is valid")
        .with_sck(peripherals.GPIO8)
        .with_mosi(peripherals.GPIO10);
    let cs = Output::new(peripherals.GPIO21, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO7, Level::High, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO6, Level::High, OutputConfig::default());
    let _backlight = Output::new(peripherals.GPIO5, Level::High, OutputConfig::default());

    let spi = ExclusiveDevice::new(spi, cs, Delay).expect("cs pin is infallible");
    let spi_buffer = alloc::vec![0u8; 4096].leak();
    let mut display = mipidsi::Builder::new(ST7789, SpiInterface::new(spi, dc, spi_buffer))
        .display_size(HEIGHT as u16, WIDTH as u16)
        .display_offset(PANEL_OFFSET, 0)
        .orientation(Orientation::new().rotate(Rotation::Deg90))
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(rst)
        .init(&mut Delay)
        .expect("display init");

    let framebuffer = alloc::vec![CANVAS; (WIDTH * HEIGHT) as usize].leak();
    let mut ui = Ui::new(BufferedTarget::new(&mut display, framebuffer), FrameStorage::<Rgb565, 32, 128>::default())
        .with_background(CANVAS)
        .with_foreground(Rgb565::WHITE);

    info!("display up: {WIDTH}x{HEIGHT} st7789 @ {SPI_FREQ}");

    let start = Instant::now();
    let mut ticker = Ticker::every(FRAME);
    let mut fps = heapless::String::<16>::new();
    let mut frames = 0u32;
    let mut window_start = start;
    loop {
        let demo = Demo { block_top: bounce(start.elapsed()), fps: &fps };
        if let Err(err) = ui.render(&demo) {
            log::warn!("render failed: {err:?}");
        }

        frames += 1;
        let window = window_start.elapsed();
        if window >= Duration::from_secs(1) {
            let rate = u64::from(frames) * 1000 / window.as_millis().max(1);
            fps.clear();
            let _ = write!(fps, "{rate} fps");
            info!("{rate} fps");
            frames = 0;
            window_start = Instant::now();
        }

        ticker.next().await;
    }
}
