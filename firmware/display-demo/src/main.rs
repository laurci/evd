#![no_std]
#![no_main]

extern crate alloc;

use embassy_executor::Spawner;
use embassy_time::{Delay, Duration, Instant, Ticker};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::{FONT_9X18_BOLD, FONT_10X20};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::{Point, Primitive, RgbColor, Size};
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};
use embedded_graphics::{Drawable, draw_target::DrawTarget};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Event, Input, InputConfig, Level, Output, OutputConfig, Pull, WakeupConfig};
use esp_hal::rtc_cntl::sleep::{LowPower, RtcSleepConfig};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use guillotine::DisplayTarget;
use guillotine::buffered::BufferedTarget;
use log::info;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, Orientation, Rotation};

esp_bootloader_esp_idf::esp_app_desc!();

const WIDTH: u16 = 172;
const HEIGHT: u16 = 320;
const W: i32 = WIDTH as i32;
const H: i32 = HEIGHT as i32;
// The 172-px panel sits centred in the controller's 240-px GRAM.
const PANEL_OFFSET: u16 = 34;
const SPI_FREQ: Rate = Rate::from_mhz(80);
const FRAME: Duration = Duration::from_millis(33);

// Positions are in pixels, the ball's in sixteenths of a pixel so it can move at fractional speeds.
const SUB: i32 = 16;
const PADDLE_W: i32 = 44;
const PADDLE_H: i32 = 6;
const BALL: i32 = 6;
const CPU_Y: i32 = 4;
const PLAYER_Y: i32 = H - 4 - PADDLE_H;
const PLAYER_SPEED: i32 = 7;
// Slower than the ball's sideways top speed, so the CPU can be beaten.
const CPU_SPEED: i32 = 3;
const SERVE_SPEED: i32 = 4 * SUB;
const SPEED_UP: i32 = SUB / 4;
const TOP_SPEED: i32 = 9 * SUB;
const MAX_SPIN: i32 = 4 * SUB;
const WINNING_SCORE: u8 = 5;
const IDLE_SLEEP: Duration = Duration::from_secs(5 * 60);
const HOLD_TO_SLEEP: Duration = Duration::from_secs(5);
const DEBOUNCE_MS: u32 = 50;

const CANVAS: Rgb565 = Rgb565::new(2, 3, 6);
const ACCENT: Rgb565 = Rgb565::new(31, 20, 0);
const BLOCK: Rgb565 = Rgb565::new(28, 8, 20);
const MUTED: Rgb565 = Rgb565::new(10, 20, 12);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Player,
    Cpu,
}

impl Side {
    const fn other(self) -> Self {
        match self {
            Self::Player => Self::Cpu,
            Self::Cpu => Self::Player,
        }
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Serving { toward: Side },
    Playing,
    Won(Side),
}

#[derive(Clone, Copy, Default)]
struct Buttons {
    left: bool,
    right: bool,
}

impl Buttons {
    const fn any(self) -> bool {
        self.left || self.right
    }
}

struct Ball {
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
}

impl Ball {
    const fn centred() -> Self {
        Self { x: (W - BALL) / 2 * SUB, y: (H - BALL) / 2 * SUB, vx: 0, vy: 0 }
    }

    const fn left(&self) -> i32 {
        self.x / SUB
    }

    const fn top(&self) -> i32 {
        self.y / SUB
    }

    const fn overlaps(&self, paddle_x: i32) -> bool {
        self.left() + BALL > paddle_x && self.left() < paddle_x + PADDLE_W
    }

    fn bounce_off(&mut self, paddle_x: i32, toward: Side) {
        let speed = (self.vy.abs() + SPEED_UP).min(TOP_SPEED);
        self.vy = match toward {
            Side::Player => speed,
            Side::Cpu => -speed,
        };
        let from_centre = self.left() + BALL / 2 - (paddle_x + PADDLE_W / 2);
        self.vx = (from_centre * MAX_SPIN / (PADDLE_W / 2)).clamp(-MAX_SPIN, MAX_SPIN);
    }
}

struct Pong {
    phase: Phase,
    player_x: i32,
    cpu_x: i32,
    ball: Ball,
    player_score: u8,
    cpu_score: u8,
    serves: u32,
}

impl Pong {
    const fn new() -> Self {
        Self {
            phase: Phase::Serving { toward: Side::Cpu },
            player_x: (W - PADDLE_W) / 2,
            cpu_x: (W - PADDLE_W) / 2,
            ball: Ball::centred(),
            player_score: 0,
            cpu_score: 0,
            serves: 0,
        }
    }

    fn step(&mut self, held: Buttons, pressed: bool) {
        match self.phase {
            Phase::Serving { toward } => {
                self.move_player(held);
                if pressed {
                    self.serve(toward);
                }
            }
            Phase::Playing => {
                self.move_player(held);
                self.move_cpu();
                self.move_ball();
            }
            Phase::Won(_) => {
                if pressed {
                    *self = Self { serves: self.serves, ..Self::new() };
                }
            }
        }
    }

    fn serve(&mut self, toward: Side) {
        self.serves += 1;
        let drift = if self.serves.is_multiple_of(2) { SUB } else { -SUB };
        self.ball = Ball {
            vx: drift,
            vy: match toward {
                Side::Player => SERVE_SPEED,
                Side::Cpu => -SERVE_SPEED,
            },
            ..Ball::centred()
        };
        self.phase = Phase::Playing;
    }

    fn move_player(&mut self, held: Buttons) {
        let dx = match (held.left, held.right) {
            (true, false) => -PLAYER_SPEED,
            (false, true) => PLAYER_SPEED,
            _ => 0,
        };
        self.player_x = (self.player_x + dx).clamp(0, W - PADDLE_W);
    }

    fn move_cpu(&mut self) {
        let target = if self.ball.vy < 0 { self.ball.left() + BALL / 2 - PADDLE_W / 2 } else { (W - PADDLE_W) / 2 };
        let dx = (target - self.cpu_x).clamp(-CPU_SPEED, CPU_SPEED);
        self.cpu_x = (self.cpu_x + dx).clamp(0, W - PADDLE_W);
    }

    fn move_ball(&mut self) {
        let ball = &mut self.ball;
        ball.x += ball.vx;
        ball.y += ball.vy;

        let right_wall = (W - BALL) * SUB;
        if ball.x < 0 {
            ball.x = -ball.x;
            ball.vx = -ball.vx;
        } else if ball.x > right_wall {
            ball.x = 2 * right_wall - ball.x;
            ball.vx = -ball.vx;
        }

        if ball.vy > 0
            && ball.top() + BALL >= PLAYER_Y
            && ball.top() < PLAYER_Y + PADDLE_H
            && ball.overlaps(self.player_x)
        {
            ball.y = (PLAYER_Y - BALL) * SUB;
            ball.bounce_off(self.player_x, Side::Cpu);
        } else if ball.vy < 0
            && ball.top() <= CPU_Y + PADDLE_H
            && ball.top() + BALL > CPU_Y
            && ball.overlaps(self.cpu_x)
        {
            ball.y = (CPU_Y + PADDLE_H) * SUB;
            ball.bounce_off(self.cpu_x, Side::Player);
        }

        if ball.top() > H {
            self.point(Side::Cpu);
        } else if ball.top() + BALL < 0 {
            self.point(Side::Player);
        }
    }

    fn point(&mut self, scorer: Side) {
        let score = match scorer {
            Side::Player => &mut self.player_score,
            Side::Cpu => &mut self.cpu_score,
        };
        *score += 1;
        let won = *score == WINNING_SCORE;
        info!("point: you {} cpu {}", self.player_score, self.cpu_score);
        self.ball = Ball::centred();
        self.phase = if won { Phase::Won(scorer) } else { Phase::Serving { toward: scorer.other() } };
    }

    fn draw<D: DrawTarget<Color = Rgb565>>(&self, target: &mut D) -> Result<(), D::Error> {
        let fill = |color| PrimitiveStyle::with_fill(color);
        for x in (0..W).step_by(16) {
            Rectangle::new(Point::new(x + 4, H / 2 - 1), Size::new(8, 2)).into_styled(fill(MUTED)).draw(target)?;
        }

        let score_font = MonoTextStyle::new(&FONT_10X20, MUTED);
        let mut digits = itoa_u8(self.cpu_score);
        Text::with_baseline(digits.as_str(), Point::new(8, H / 2 - 6), score_font, Baseline::Bottom).draw(target)?;
        digits = itoa_u8(self.player_score);
        Text::with_baseline(digits.as_str(), Point::new(8, H / 2 + 6), score_font, Baseline::Top).draw(target)?;

        Rectangle::new(Point::new(self.cpu_x, CPU_Y), Size::new(PADDLE_W as u32, PADDLE_H as u32))
            .into_styled(fill(BLOCK))
            .draw(target)?;
        Rectangle::new(Point::new(self.player_x, PLAYER_Y), Size::new(PADDLE_W as u32, PADDLE_H as u32))
            .into_styled(fill(ACCENT))
            .draw(target)?;

        let message = match self.phase {
            Phase::Serving { .. } => Some("PRESS TO SERVE"),
            Phase::Playing => None,
            Phase::Won(Side::Player) => Some("YOU WIN! PRESS"),
            Phase::Won(Side::Cpu) => Some("CPU WINS. PRESS"),
        };
        if !matches!(self.phase, Phase::Won(_)) {
            Rectangle::new(Point::new(self.ball.left(), self.ball.top()), Size::new(BALL as u32, BALL as u32))
                .into_styled(fill(Rgb565::WHITE))
                .draw(target)?;
        }
        if let Some(message) = message {
            let style = MonoTextStyle::new(&FONT_9X18_BOLD, Rgb565::WHITE);
            let centred = TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Middle).build();
            Text::with_text_style(message, Point::new(W / 2, H / 2 + 24), style, centred).draw(target)?;
        }
        Ok(())
    }
}

fn itoa_u8(n: u8) -> heapless::String<3> {
    let mut digits = heapless::String::new();
    let _ = core::fmt::Write::write_fmt(&mut digits, format_args!("{n}"));
    digits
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
    let mut backlight = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    backlight.set_pad_hold(false);

    let pulled_up = InputConfig::default().with_pull(Pull::Up);
    let left = Input::new(peripherals.GPIO9, pulled_up);
    let mut right = Input::new(peripherals.GPIO5, pulled_up);
    let mut low_power = LowPower::new(peripherals.LPWR);

    let spi = ExclusiveDevice::new(spi, cs, Delay).expect("cs pin is infallible");
    let spi_buffer = alloc::vec![0u8; 4096].leak();
    let mut display = mipidsi::Builder::new(ST7789, SpiInterface::new(spi, dc, spi_buffer))
        .display_size(WIDTH, HEIGHT)
        .display_offset(PANEL_OFFSET, 0)
        .orientation(Orientation::new().rotate(Rotation::Deg0))
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(rst)
        .init(&mut Delay)
        .expect("display init");

    let framebuffer = alloc::vec![CANVAS; usize::from(WIDTH) * usize::from(HEIGHT)].leak();
    let whole = Rectangle::new(Point::zero(), Size::new(u32::from(WIDTH), u32::from(HEIGHT)));

    info!("pong: left GPIO9, right GPIO5");

    let mut pong = Pong::new();
    let mut was_held = Buttons { left: left.is_low(), right: right.is_low() };
    let mut last_input = Instant::now();
    let mut both_since = None;
    let mut ticker = Ticker::every(FRAME);
    loop {
        let held = Buttons { left: left.is_low(), right: right.is_low() };
        let now = Instant::now();
        if held.any() {
            last_input = now;
        }
        both_since = match (held.left && held.right, both_since) {
            (true, None) => Some(now),
            (true, since) => since,
            (false, _) => None,
        };
        if now - last_input >= IDLE_SLEEP || both_since.is_some_and(|since| now - since >= HOLD_TO_SLEEP) {
            info!("going to sleep, the right button wakes it");
            backlight.set_low();
            if let Err(err) = display.sleep(&mut Delay) {
                log::warn!("display sleep failed: {err:?}");
            }
            let delay = esp_hal::delay::Delay::new();
            while left.is_low() || right.is_low() {
                delay.delay_millis(DEBOUNCE_MS);
            }
            delay.delay_millis(DEBOUNCE_MS);
            backlight.set_pad_hold(true);
            right
                .apply_wakeup_config(&WakeupConfig::default().with_low_power_path(true))
                .expect("GPIO5 can wake the C3 from deep sleep");
            right.listen(Event::LowLevel);
            low_power.sleep_deep(RtcSleepConfig::deep());
        }
        pong.step(held, held.any() && !was_held.any());
        was_held = held;

        let mut screen = BufferedTarget::new(&mut display, framebuffer);
        if screen.try_begin(whole, CANVAS) {
            if let Err(err) = pong.draw(&mut screen) {
                log::warn!("draw failed: {err:?}");
            }
            if let Err(err) = screen.flush() {
                log::warn!("flush failed: {err:?}");
            }
        }

        ticker.next().await;
    }
}
