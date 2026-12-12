use core::convert::Infallible;
use core::fmt::Write as _;

use embassy_time::{Duration, Instant};
use embedded_graphics::Pixel;
use embedded_graphics::mono_font::iso_8859_2::{FONT_6X10, FONT_9X18_BOLD, FONT_10X20};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    Circle, CornerRadii, CornerRadiiBuilder, Ellipse, Polyline, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle,
    RoundedRectangle, StrokeAlignment, Triangle,
};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyle, TextStyleBuilder};
use evd_protocol::sync::{AVATAR_SIDE, Person, Profile, Rgb};
use evd_protocol::{BraceletId, MAX_PLACE_NAME, MAX_WEARER_NAME};
use heapless::String;
use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};

pub const WIDTH: u16 = 172;
pub const HEIGHT: u16 = 320;
const W: i32 = WIDTH as i32;
const H: i32 = HEIGHT as i32;
pub const BAND_ROWS: u32 = 40;

const QR_VERSION: Version = Version::new(3);
const QR_PIXELS: i32 = 5;
const QR_QUIET_MODULES: i32 = 2;
const QR_TOP: i32 = 40;
const MARGIN: i32 = 14;
const TITLE_COLUMNS: usize = 14;
const BODY_COLUMNS: usize = 23;
const AVATAR: i32 = AVATAR_SIDE as i32;

const NOTCH_DEPTH: f32 = 14.0;
const NOTCH_HALF_REST: f32 = 16.0;
const NOTCH_HALF_GROWTH: f32 = 20.0;
const NOTCH_PRESS: f32 = 0.3;
const ONE: i32 = 256;
const SUBROWS: usize = 4;
const NOTCH_RELEASE: f32 = 0.18;

pub const LOOK_FOR: Duration = Duration::from_secs(20);
const SPINNER_CENTRE: Point = Point::new(W / 2, 232);
const SPINNER_DOTS: i32 = 8;
const PROGRESS_TOP: i32 = 212;

const fn hex(rgb: u32) -> Rgb565 {
    Rgb565::new(((rgb >> 19) & 0x1F) as u8, ((rgb >> 10) & 0x3F) as u8, ((rgb >> 3) & 0x1F) as u8)
}

pub const BACKGROUND: Rgb565 = hex(0x0E101A);
const CARD: Rgb565 = hex(0x161825);
const RAISED: Rgb565 = hex(0x202333);
const TEXT: Rgb565 = hex(0xF0F1F7);
const MUTED: Rgb565 = hex(0xABB0C5);
const INK: Rgb565 = hex(0x0E101A);
const PRIMARY: Rgb565 = hex(0x96A1DD);
const HIGHLIGHT: Rgb565 = hex(0xE0833C);
const MAP: Rgb565 = hex(0x4FB3A0);
const MESSAGES: Rgb565 = hex(0xE6B34B);

#[derive(Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String<32>,
    pub body: String<96>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Pairing {
    Unpaired,
    Paired { wearer: String<MAX_WEARER_NAME> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum App {
    FindFriend,
    Lineup,
    Map,
    Messages,
}

impl App {
    const fn label(self) -> &'static str {
        match self {
            Self::FindFriend => "Find a friend",
            Self::Lineup => "Lineup",
            Self::Map => "Map",
            Self::Messages => "Messages",
        }
    }

    const fn colour(self, look: &Look) -> Rgb565 {
        match self {
            Self::FindFriend => look.highlight,
            Self::Lineup => look.primary,
            Self::Map => MAP,
            Self::Messages => MESSAGES,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Search {
    Choosing,
    Looking { since: Instant },
    Found { place: String<MAX_PLACE_NAME> },
    NotSeen,
    NoAnswer,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Screen {
    Home,
    Apps { index: usize },
    Friends { index: usize, search: Search },
    Soon(App),
    Message,
}

pub enum Answer {
    FriendAt(String<MAX_PLACE_NAME>),
    FriendNotSeen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

pub struct Ui {
    pub screen: Screen,
    pub note: Option<Note>,
    pub notches: [f32; 2],
    pub spin: u8,
}

pub struct Look {
    primary: Rgb565,
    highlight: Rgb565,
}

fn rgb565(Rgb(r, g, b): Rgb) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}

impl Look {
    fn of(profile: Option<&Profile<'_>>) -> Self {
        match profile {
            Some(profile) => Self { primary: rgb565(profile.primary), highlight: rgb565(profile.highlight) },
            None => Self { primary: PRIMARY, highlight: HIGHLIGHT },
        }
    }
}

pub struct View<'a> {
    pub id: BraceletId,
    pub qr: &'a Qr,
    pub pairing: &'a Pairing,
    pub profile: Option<&'a Profile<'a>>,
    pub syncing: Option<(usize, usize)>,
    pub balance: Option<i32>,
    pub ui: &'a Ui,
}

impl Ui {
    pub const fn new() -> Self {
        Self { screen: Screen::Home, note: None, notches: [0.0; 2], spin: 0 }
    }

    fn apps(&self) -> heapless::Vec<App, 4> {
        let mut apps = heapless::Vec::from_slice(&[App::FindFriend, App::Lineup, App::Map]).unwrap_or_default();
        if self.note.is_some() {
            let _room = apps.push(App::Messages);
        }
        apps
    }

    fn apps_at(&self, app: App) -> Screen {
        Screen::Apps { index: self.apps().iter().position(|listed| *listed == app).unwrap_or(0) }
    }

    pub fn go_home(&mut self) {
        self.screen = Screen::Home;
    }

    pub fn press_back(&mut self) {
        self.screen = match &self.screen {
            Screen::Home | Screen::Apps { .. } | Screen::Message => Screen::Home,
            Screen::Friends { .. } => self.apps_at(App::FindFriend),
            Screen::Soon(app) => self.apps_at(*app),
        };
    }

    pub fn press_next(&mut self, crew: usize) {
        self.screen = match &self.screen {
            Screen::Home => Screen::Apps { index: 0 },
            Screen::Apps { index } => Screen::Apps { index: (index + 1) % self.apps().len() },
            Screen::Friends { index, search: Search::Looking { since } } => {
                Screen::Friends { index: *index, search: Search::Looking { since: *since } }
            }
            Screen::Friends { index, .. } => {
                Screen::Friends { index: (index + 1) % crew.max(1), search: Search::Choosing }
            }
            Screen::Soon(app) => Screen::Soon(*app),
            Screen::Message => Screen::Message,
        };
    }

    pub fn press_select<'a>(&mut self, crew: &[Person<'a>], now: Instant) -> Option<Person<'a>> {
        let (screen, asked) = match &self.screen {
            Screen::Home => (Screen::Apps { index: 0 }, None),
            Screen::Apps { index } => match self.apps().get(*index) {
                Some(App::FindFriend) => (Screen::Friends { index: 0, search: Search::Choosing }, None),
                Some(App::Messages) => (Screen::Message, None),
                Some(app) => (Screen::Soon(*app), None),
                None => (Screen::Apps { index: 0 }, None),
            },
            Screen::Friends { index, search: Search::Looking { since } } => {
                (Screen::Friends { index: *index, search: Search::Looking { since: *since } }, None)
            }
            Screen::Friends { index, .. } => match crew.get(*index) {
                Some(friend) => {
                    (Screen::Friends { index: *index, search: Search::Looking { since: now } }, Some(*friend))
                }
                None => (self.apps_at(App::FindFriend), None),
            },
            Screen::Soon(app) => (self.apps_at(*app), None),
            Screen::Message => (Screen::Home, None),
        };
        self.screen = screen;
        asked
    }

    pub fn answer(&mut self, answer: Answer) -> bool {
        let Screen::Friends { index, search: Search::Looking { .. } } = self.screen else { return false };
        let search = match answer {
            Answer::FriendAt(place) => Search::Found { place },
            Answer::FriendNotSeen => Search::NotSeen,
        };
        self.screen = Screen::Friends { index, search };
        true
    }

    pub fn give_up(&mut self, now: Instant) -> bool {
        match self.screen {
            Screen::Friends { index, search: Search::Looking { since } } if now - since >= LOOK_FOR => {
                self.screen = Screen::Friends { index, search: Search::NoAnswer };
                true
            }
            _ => false,
        }
    }

    pub const fn is_looking(&self) -> bool {
        matches!(self.screen, Screen::Friends { search: Search::Looking { .. }, .. })
    }
}

pub fn ease(notch: f32, held: bool) -> f32 {
    let (target, rate) = if held { (1.0, NOTCH_PRESS) } else { (0.0, NOTCH_RELEASE) };
    let next = notch + (target - notch) * rate;
    if (target - next).abs() < 0.004 { target } else { next }
}

pub fn notch_area(side: Side) -> Rectangle {
    let width = NOTCH_DEPTH as i32 + 2;
    let height = 2 * (NOTCH_HALF_REST + NOTCH_HALF_GROWTH) as i32 + 4;
    let x = match side {
        Side::Left => 0,
        Side::Right => W - width,
    };
    Rectangle::new(Point::new(x, H / 2 - height / 2), Size::new(width as u32, height as u32))
}

fn mix(under: Rgb565, over: Rgb565, cover: i32) -> Rgb565 {
    let channel = |a: u8, b: u8| (i32::from(a) + (i32::from(b) - i32::from(a)) * cover / ONE) as u8;
    Rgb565::new(channel(under.r(), over.r()), channel(under.g(), over.g()), channel(under.b(), over.b()))
}

pub fn progress_area() -> Rectangle {
    Rectangle::new(Point::new(0, PROGRESS_TOP), Size::new(W as u32, 64))
}

pub fn spinner_area() -> Rectangle {
    Rectangle::with_center(SPINNER_CENTRE, Size::new(40, 40))
}

pub struct Band<'a> {
    pub area: Rectangle,
    pub pixels: &'a mut [Rgb565],
}

impl Band<'_> {
    fn index(&self, point: Point) -> Option<usize> {
        let x = usize::try_from(point.x - self.area.top_left.x).ok()?;
        let y = usize::try_from(point.y - self.area.top_left.y).ok()?;
        let width = self.area.size.width as usize;
        (x < width && y < self.area.size.height as usize).then_some(y * width + x)
    }
}

impl Band<'_> {
    fn notch(&mut self, side: Side, amount: f32, color: Rgb565) {
        let shape = amount * amount * (3.0 - 2.0 * amount);
        let depth = (NOTCH_DEPTH * shape * ONE as f32) as i32;
        let half = ((NOTCH_HALF_REST + NOTCH_HALF_GROWTH * amount) * ONE as f32) as i32;
        let area = notch_area(side).intersection(&self.area);
        let (true, Some(bottom_right)) = (depth > 0, area.bottom_right()) else { return };
        for y in area.top_left.y..=bottom_right.y {
            let reach = core::array::from_fn::<i32, SUBROWS, _>(|k| {
                let across = y * ONE + (2 * k as i32 + 1) * ONE / (2 * SUBROWS as i32) - H * ONE / 2;
                match half * half - across * across {
                    left if left > 0 => depth * (left as u32).isqrt() as i32 / half,
                    _ => 0,
                }
            });
            for x in area.top_left.x..=bottom_right.x {
                let from_edge = match side {
                    Side::Left => x * ONE,
                    Side::Right => (W - 1 - x) * ONE,
                };
                let cover = reach.iter().map(|reach| (reach - from_edge).clamp(0, ONE)).sum::<i32>() / SUBROWS as i32;
                if let (true, Some(i)) = (cover > 0, self.index(Point::new(x, y))) {
                    self.pixels[i] = mix(self.pixels[i], color, cover);
                }
            }
        }
    }
}

impl Dimensions for Band<'_> {
    fn bounding_box(&self) -> Rectangle {
        self.area
    }
}

impl DrawTarget for Band<'_> {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(point, color) in pixels {
            if let Some(i) = self.index(point) {
                self.pixels[i] = color;
            }
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Rgb565) -> Result<(), Infallible> {
        let clipped = area.intersection(&self.area);
        let Some(bottom_right) = clipped.bottom_right() else { return Ok(()) };
        for y in clipped.top_left.y..=bottom_right.y {
            let (Some(start), Some(end)) =
                (self.index(Point::new(clipped.top_left.x, y)), self.index(Point::new(bottom_right.x, y)))
            else {
                continue;
            };
            self.pixels[start..=end].fill(color);
        }
        Ok(())
    }
}

pub fn present<D: DrawTarget<Color = Rgb565>>(
    display: &mut D,
    band: &mut [Rgb565],
    area: Rectangle,
    view: &View<'_>,
) -> Result<(), D::Error> {
    let width = area.size.width;
    let rows_per_band = (band.len() as u32 / width).max(1);
    let mut row = 0;
    while row < area.size.height {
        let rows = rows_per_band.min(area.size.height - row);
        let part = Rectangle::new(area.top_left + Point::new(0, row as i32), Size::new(width, rows));
        let pixels = &mut band[..(width * rows) as usize];
        pixels.fill(BACKGROUND);
        let mut target = Band { area: part, pixels };
        let Ok(()) = draw(&mut target, view);
        let look = Look::of(view.profile);
        target.notch(Side::Left, view.ui.notches[0], look.highlight);
        target.notch(Side::Right, view.ui.notches[1], look.highlight);
        display.fill_contiguous(&part, target.pixels.iter().copied())?;
        row += rows;
    }
    Ok(())
}

pub fn whole_screen() -> Rectangle {
    Rectangle::new(Point::zero(), Size::new(u32::from(WIDTH), u32::from(HEIGHT)))
}

fn readable<const N: usize>(text: &str) -> String<N> {
    let mut out = String::new();
    for c in text.chars() {
        let c = match c {
            'ș' => 'ş',
            'Ș' => 'Ş',
            'ț' => 'ţ',
            'Ț' => 'Ţ',
            other => other,
        };
        if out.push(c).is_err() {
            break;
        }
    }
    out
}

fn centred() -> TextStyle {
    TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Top).build()
}

fn text_centred<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    text: &str,
    y: i32,
    font: &MonoFont<'_>,
    color: Rgb565,
) -> Result<(), D::Error> {
    let line: String<48> = readable(text);
    Text::with_text_style(&line, Point::new(W / 2, y), MonoTextStyle::new(font, color), centred()).draw(target)?;
    Ok(())
}

fn wrapped(text: &str, columns: usize) -> impl Iterator<Item = &str> {
    let mut rest = text.trim();
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let line = match rest.char_indices().nth(columns) {
            None => rest,
            Some((cut, _)) => match rest[..cut].rfind(' ') {
                Some(space) if space > 0 => &rest[..space],
                _ => &rest[..cut],
            },
        };
        rest = rest[line.len()..].trim_start();
        Some(line)
    })
}

fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

fn avatar<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    centre: Point,
    person: Option<&Person<'_>>,
    fallback: &str,
    ring: Rgb565,
) -> Result<(), D::Error> {
    let reach = Rectangle::with_center(centre, Size::new_equal((AVATAR + 16) as u32));
    if target.bounding_box().intersection(&reach).is_zero_sized() {
        return Ok(());
    }
    let top_left = centre - Point::new(AVATAR / 2, AVATAR / 2);
    Circle::new(top_left - Point::new(5, 5), (AVATAR + 10) as u32)
        .into_styled(PrimitiveStyle::with_stroke(ring, 3))
        .draw(target)?;
    match person.and_then(|person| person.avatar) {
        Some(pixels) => {
            let inside = |x: i32, y: i32| {
                let (dx, dy) = (2 * x + 1 - AVATAR, 2 * y + 1 - AVATAR);
                dx * dx + dy * dy <= AVATAR * AVATAR
            };
            target.draw_iter(pixels.as_chunks::<2>().0.iter().zip(0..).filter_map(|(bytes, i)| {
                let (x, y) = (i % AVATAR, i / AVATAR);
                inside(x, y).then(|| {
                    let raw = RawU16::new(u16::from_be_bytes([bytes[0], bytes[1]]));
                    Pixel(top_left + Point::new(x, y), Rgb565::from(raw))
                })
            }))?;
        }
        None => {
            Circle::new(top_left, AVATAR as u32).into_styled(PrimitiveStyle::with_fill(RAISED)).draw(target)?;
            let name = person.map_or(fallback, |person| person.name);
            let mut initial = String::<4>::new();
            if let Some(c) = name.chars().next() {
                let _fits = initial.push(c.to_uppercase().next().unwrap_or(c));
            }
            let style = MonoTextStyle::new(&FONT_10X20, TEXT);
            let middle = TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Middle).build();
            Text::with_text_style(&readable::<4>(&initial), centre, style, middle).draw(target)?;
        }
    }
    Ok(())
}

fn hints<D: DrawTarget<Color = Rgb565>>(target: &mut D, left: &str, right: &str) -> Result<(), D::Error> {
    let style = MonoTextStyle::new(&FONT_6X10, MUTED);
    let y = H - 22;
    if !left.is_empty() {
        Text::with_baseline(left, Point::new(MARGIN, y), style, Baseline::Top).draw(target)?;
    }
    let end = TextStyleBuilder::new().alignment(Alignment::Right).baseline(Baseline::Top).build();
    Text::with_text_style(right, Point::new(W - MARGIN, y), style, end).draw(target)?;
    Ok(())
}

fn pill<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    area: Rectangle,
    fill: Rgb565,
    label: &str,
    font: &MonoFont<'_>,
    color: Rgb565,
) -> Result<(), D::Error> {
    let radius = Size::new(area.size.height / 2, area.size.height / 2);
    RoundedRectangle::new(area, CornerRadii::new(radius)).into_styled(PrimitiveStyle::with_fill(fill)).draw(target)?;
    let middle = TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Middle).build();
    let label: String<32> = readable(label);
    Text::with_text_style(&label, area.center(), MonoTextStyle::new(font, color), middle).draw(target)?;
    Ok(())
}

pub struct Qr {
    size: i32,
    rows: [u32; 32],
}

impl Qr {
    pub fn of(id: BraceletId) -> Self {
        let mut text = String::<24>::new();
        let _fits = write!(text, "EVD:{id}");
        let mut temp = [0u8; QR_VERSION.buffer_len()];
        let mut out = [0u8; QR_VERSION.buffer_len()];
        let mut rows = [0u32; 32];
        let Ok(qr) =
            QrCode::encode_text(&text, &mut temp, &mut out, QrCodeEcc::Medium, Version::MIN, QR_VERSION, None, true)
        else {
            return Self { size: 0, rows };
        };
        for (y, row) in (0..qr.size()).zip(rows.iter_mut()) {
            *row = (0..qr.size()).filter(|x| qr.get_module(*x, y)).fold(0, |row, x| row | 1 << x);
        }
        Self { size: qr.size(), rows }
    }
}

fn unpaired<D: DrawTarget<Color = Rgb565>>(target: &mut D, id: BraceletId, qr: &Qr) -> Result<(), D::Error> {
    let side = (qr.size + 2 * QR_QUIET_MODULES) * QR_PIXELS;
    let origin = Point::new((W - side) / 2, QR_TOP);
    let square = Size::new(side as u32, side as u32);
    RoundedRectangle::with_equal_corners(Rectangle::new(origin, square), Size::new(8, 8))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::WHITE))
        .draw(target)?;
    let module = Size::new(QR_PIXELS as u32, QR_PIXELS as u32);
    for (y, row) in (0..qr.size).zip(qr.rows) {
        for x in (0..qr.size).filter(|x| row & 1 << x != 0) {
            let at = origin + Point::new(x + QR_QUIET_MODULES, y + QR_QUIET_MODULES) * QR_PIXELS;
            target.fill_solid(&Rectangle::new(at, module), Rgb565::BLACK)?;
        }
    }
    let below = QR_TOP + side + 22;
    text_centred(target, "Scan to pair", below, &FONT_10X20, TEXT)?;
    let mut short = String::<12>::new();
    let [_, _, a, b, c, d] = id.mac();
    let _fits = write!(short, "{a:02X}{b:02X}{c:02X}{d:02X}");
    text_centred(target, &short, below + 30, &FONT_6X10, MUTED)
}

fn money(cents: i32, currency: &str) -> String<24> {
    let mut text = String::new();
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let _fits = write!(text, "{sign}{}.{:02}", cents / 100, cents % 100);
    if !currency.is_empty() {
        let _fits = write!(text, " {currency}");
    }
    text
}

fn balance<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    cents: i32,
    currency: &str,
    look: &Look,
) -> Result<(), D::Error> {
    let text = money(cents, currency);
    let width = text.len() as i32 * 9 + 44;
    let area = Rectangle::with_center(Point::new(W / 2, 30), Size::new(width as u32, 30));
    RoundedRectangle::with_equal_corners(area, Size::new(15, 15))
        .into_styled(PrimitiveStyle::with_fill(CARD))
        .draw(target)?;
    let coin = Point::new(area.top_left.x + 17, 30);
    Circle::with_center(coin, 14).into_styled(PrimitiveStyle::with_fill(look.highlight)).draw(target)?;
    Circle::with_center(coin, 7).into_styled(PrimitiveStyle::with_stroke(INK, 2)).draw(target)?;
    let style = MonoTextStyle::new(&FONT_9X18_BOLD, TEXT);
    let middle = TextStyleBuilder::new().alignment(Alignment::Left).baseline(Baseline::Middle).build();
    Text::with_text_style(&text, Point::new(area.top_left.x + 31, 30), style, middle).draw(target)?;
    Ok(())
}

fn home<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    view: &View<'_>,
    wearer: &str,
    look: &Look,
) -> Result<(), D::Error> {
    if let Some(cents) = view.balance {
        let currency = view.profile.and_then(|profile| profile.balance).map_or("", |money| money.currency);
        balance(target, cents, currency, look)?;
    }
    let me = view.profile.map(|profile| &profile.me);
    avatar(target, Point::new(W / 2, 116), me, wearer, look.primary)?;
    let mut hello = String::<32>::new();
    let _fits = write!(hello, "Hi {}", me.map_or(wearer, |me| first_name(me.name)));
    text_centred(target, &hello, 162, &FONT_10X20, TEXT)?;
    if let Some(profile) = view.profile {
        text_centred(target, profile.festival, 188, &FONT_6X10, MUTED)?;
    }
    text_centred(target, "Press for apps", H - 34, &FONT_6X10, MUTED)
}

fn tile<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    centre: Point,
    side: u32,
    app: App,
    look: &Look,
    dim: bool,
) -> Result<(), D::Error> {
    let reach = Rectangle::with_center(centre, Size::new_equal(side));
    if target.bounding_box().intersection(&reach).is_zero_sized() {
        return Ok(());
    }
    let fill = if dim { mix(BACKGROUND, app.colour(look), 70) } else { app.colour(look) };
    RoundedRectangle::with_equal_corners(reach, Size::new_equal(side * 2 / 7))
        .into_styled(PrimitiveStyle::with_fill(fill))
        .draw(target)?;
    match dim {
        true => Ok(()),
        false => icon(target, centre, app, fill, INK),
    }
}

fn icon<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    c: Point,
    app: App,
    tile: Rgb565,
    ink: Rgb565,
) -> Result<(), D::Error> {
    let filled = PrimitiveStyle::with_fill(ink);
    match app {
        App::FindFriend => {
            let cut = PrimitiveStyleBuilder::new()
                .fill_color(ink)
                .stroke_color(tile)
                .stroke_width(3)
                .stroke_alignment(StrokeAlignment::Outside)
                .build();
            let shoulders =
                |top| CornerRadiiBuilder::new().top(Size::new_equal(top)).bottom(Size::new_equal(3)).build();
            Circle::with_center(c + Point::new(10, -13), 14).into_styled(filled).draw(target)?;
            RoundedRectangle::new(Rectangle::new(c + Point::new(-1, -3), Size::new(23, 16)), shoulders(11))
                .into_styled(filled)
                .draw(target)?;
            RoundedRectangle::new(Rectangle::new(c + Point::new(-22, 3), Size::new(32, 19)), shoulders(15))
                .into_styled(cut)
                .draw(target)?;
            Circle::with_center(c + Point::new(-6, -9), 18).into_styled(cut).draw(target)?;
        }
        App::Lineup => {
            Ellipse::with_center(c + Point::new(-11, 14), Size::new(16, 12)).into_styled(filled).draw(target)?;
            Ellipse::with_center(c + Point::new(13, 10), Size::new(16, 12)).into_styled(filled).draw(target)?;
            Rectangle::new(c + Point::new(-6, -14), Size::new(4, 28)).into_styled(filled).draw(target)?;
            Rectangle::new(c + Point::new(18, -18), Size::new(4, 28)).into_styled(filled).draw(target)?;
            let [a, b, d, e] = [Point::new(-6, -16), Point::new(22, -21), Point::new(22, -12), Point::new(-6, -7)];
            Triangle::new(c + a, c + b, c + d).into_styled(filled).draw(target)?;
            Triangle::new(c + a, c + d, c + e).into_styled(filled).draw(target)?;
        }
        App::Map => {
            Circle::with_center(c + Point::new(0, -8), 33).into_styled(filled).draw(target)?;
            Triangle::new(c + Point::new(-14, 0), c + Point::new(14, 0), c + Point::new(0, 24))
                .into_styled(filled)
                .draw(target)?;
            Circle::with_center(c + Point::new(0, -8), 13).into_styled(PrimitiveStyle::with_fill(tile)).draw(target)?;
        }
        App::Messages => {
            RoundedRectangle::with_equal_corners(Rectangle::with_center(c, Size::new(44, 32)), Size::new(5, 5))
                .into_styled(filled)
                .draw(target)?;
            Polyline::new(&[c + Point::new(-19, -12), c + Point::new(0, 4), c + Point::new(19, -12)])
                .into_styled(PrimitiveStyle::with_stroke(tile, 3))
                .draw(target)?;
        }
    }
    Ok(())
}

fn dots<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    count: usize,
    current: usize,
    y: i32,
    look: &Look,
) -> Result<(), D::Error> {
    let count = i32::try_from(count).unwrap_or(1);
    let first = W / 2 - (count - 1) * 7;
    for (i, at) in (0..count).map(|i| (i, Point::new(first + i * 14, y))) {
        let (diameter, color) = if i as usize == current { (8, look.primary) } else { (6, RAISED) };
        Circle::with_center(at, diameter).into_styled(PrimitiveStyle::with_fill(color)).draw(target)?;
    }
    Ok(())
}

fn apps<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    view: &View<'_>,
    index: usize,
    look: &Look,
) -> Result<(), D::Error> {
    let apps = view.ui.apps();
    let count = apps.len();
    let Some(app) = apps.get(index) else { return Ok(()) };
    text_centred(target, "APPS", 18, &FONT_6X10, MUTED)?;
    let middle = Point::new(W / 2, 124);
    tile(target, middle - Point::new(104, 0), 80, apps[(index + count - 1) % count], look, true)?;
    tile(target, middle + Point::new(104, 0), 80, apps[(index + 1) % count], look, true)?;
    tile(target, middle, 104, *app, look, false)?;
    text_centred(target, app.label(), 192, &FONT_10X20, TEXT)?;
    dots(target, count, index, 230, look)?;
    hints(target, "< next", "open >")
}

fn soon<D: DrawTarget<Color = Rgb565>>(target: &mut D, app: App, look: &Look) -> Result<(), D::Error> {
    tile(target, Point::new(W / 2, 110), 88, app, look, false)?;
    text_centred(target, app.label(), 172, &FONT_10X20, TEXT)?;
    text_centred(target, "Coming soon", 204, &FONT_9X18_BOLD, MUTED)?;
    hints(target, "", "back >")
}

fn no_crew<D: DrawTarget<Color = Rgb565>>(target: &mut D, look: &Look) -> Result<(), D::Error> {
    tile(target, Point::new(W / 2, 110), 88, App::FindFriend, look, false)?;
    text_centred(target, App::FindFriend.label(), 172, &FONT_10X20, TEXT)?;
    text_centred(target, "Join a crew in the app", 204, &FONT_6X10, MUTED)?;
    text_centred(target, "to find your friends", 218, &FONT_6X10, MUTED)?;
    hints(target, "", "back >")
}

fn friends<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    view: &View<'_>,
    index: usize,
    search: &Search,
    look: &Look,
) -> Result<(), D::Error> {
    let crew = view.profile.map_or(&[][..], |profile| &profile.crew[..]);
    let Some(friend) = crew.get(index) else { return no_crew(target, look) };
    text_centred(target, "FIND A FRIEND", 18, &FONT_6X10, MUTED)?;
    avatar(target, Point::new(W / 2, 84), Some(friend), friend.name, look.highlight)?;
    text_centred(target, first_name(friend.name), 130, &FONT_10X20, TEXT)?;
    dots(target, crew.len(), index, 166, look)?;
    match search {
        Search::Choosing => {
            text_centred(target, "Where are they?", 214, &FONT_6X10, MUTED)?;
            hints(target, if crew.len() > 1 { "< next" } else { "" }, "look >")
        }
        Search::Looking { .. } => {
            spinner(target, view.ui.spin, look)?;
            text_centred(target, "Asking around", 262, &FONT_6X10, MUTED)?;
            hints(target, "", "")
        }
        Search::Found { place } => {
            text_centred(target, "is at", 196, &FONT_6X10, MUTED)?;
            let area = Rectangle::new(Point::new(MARGIN, 214), Size::new((W - 2 * MARGIN) as u32, 40));
            pill(target, area, look.highlight, place, &FONT_10X20, INK)?;
            hints(target, if crew.len() > 1 { "< next" } else { "" }, "again >")
        }
        Search::NotSeen => {
            text_centred(target, "Not seen lately", 214, &FONT_9X18_BOLD, TEXT)?;
            text_centred(target, "No basestation heard them", 240, &FONT_6X10, MUTED)?;
            hints(target, if crew.len() > 1 { "< next" } else { "" }, "again >")
        }
        Search::NoAnswer => {
            text_centred(target, "No answer", 214, &FONT_9X18_BOLD, TEXT)?;
            text_centred(target, "Walk to a stage and retry", 240, &FONT_6X10, MUTED)?;
            hints(target, if crew.len() > 1 { "< next" } else { "" }, "again >")
        }
    }
}

fn waiting<D: DrawTarget<Color = Rgb565>>(target: &mut D, view: &View<'_>, look: &Look) -> Result<(), D::Error> {
    text_centred(target, "Syncing your", 150, &FONT_10X20, TEXT)?;
    text_centred(target, "profile", 172, &FONT_10X20, TEXT)?;
    match view.syncing {
        Some((got, of)) => {
            let track = Rectangle::new(Point::new(MARGIN + 6, 228), Size::new((W - 2 * MARGIN - 12) as u32, 8));
            let rounded = Size::new(4, 4);
            RoundedRectangle::with_equal_corners(track, rounded)
                .into_styled(PrimitiveStyle::with_fill(RAISED))
                .draw(target)?;
            let filled = (track.size.width as usize * got / of.max(1)) as u32;
            if filled > 0 {
                RoundedRectangle::with_equal_corners(
                    Rectangle::new(track.top_left, Size::new(filled.max(8), 8)),
                    rounded,
                )
                .into_styled(PrimitiveStyle::with_fill(look.highlight))
                .draw(target)?;
            }
            Ok(())
        }
        None => spinner(target, view.ui.spin, look),
    }
}

fn spinner<D: DrawTarget<Color = Rgb565>>(target: &mut D, spin: u8, look: &Look) -> Result<(), D::Error> {
    const RING: [(i32, i32); 8] = [(0, -14), (10, -10), (14, 0), (10, 10), (0, 14), (-10, 10), (-14, 0), (-10, -10)];
    for (i, (dx, dy)) in (0..SPINNER_DOTS).zip(RING) {
        let behind = (i32::from(spin) - i).rem_euclid(SPINNER_DOTS);
        let (diameter, color) = match behind {
            0 => (8, look.highlight),
            1 => (7, look.primary),
            2 => (6, MUTED),
            _ => (5, RAISED),
        };
        Circle::with_center(SPINNER_CENTRE + Point::new(dx, dy), diameter)
            .into_styled(PrimitiveStyle::with_fill(color))
            .draw(target)?;
    }
    Ok(())
}

fn message<D: DrawTarget<Color = Rgb565>>(target: &mut D, note: &Note, look: &Look) -> Result<(), D::Error> {
    let area = Rectangle::with_center(Point::new(W / 2, 30), Size::new(84, 22));
    pill(target, area, look.highlight, "MESSAGE", &FONT_6X10, INK)?;
    let mut y = 62;
    for line in wrapped(&note.title, TITLE_COLUMNS) {
        let line: String<32> = readable(line);
        Text::with_baseline(&line, Point::new(MARGIN, y), MonoTextStyle::new(&FONT_10X20, TEXT), Baseline::Top)
            .draw(target)?;
        y += 22;
    }
    y += 10;
    for line in wrapped(&note.body, BODY_COLUMNS) {
        let line: String<32> = readable(line);
        Text::with_baseline(&line, Point::new(MARGIN, y), MonoTextStyle::new(&FONT_6X10, MUTED), Baseline::Top)
            .draw(target)?;
        y += 14;
    }
    hints(target, "", "ok >")
}

fn draw<D: DrawTarget<Color = Rgb565>>(target: &mut D, view: &View<'_>) -> Result<(), D::Error> {
    let look = Look::of(view.profile);
    match (view.pairing, &view.ui.screen) {
        (Pairing::Unpaired, _) => unpaired(target, view.id, view.qr)?,
        (Pairing::Paired { .. }, _) if view.profile.is_none() => waiting(target, view, &look)?,
        (Pairing::Paired { wearer }, Screen::Home) => home(target, view, wearer, &look)?,
        (Pairing::Paired { .. }, Screen::Apps { index }) => apps(target, view, *index, &look)?,
        (Pairing::Paired { .. }, Screen::Soon(app)) => soon(target, *app, &look)?,
        (Pairing::Paired { .. }, Screen::Friends { index, search }) => friends(target, view, *index, search, &look)?,
        (Pairing::Paired { .. }, Screen::Message) => {
            if let Some(note) = &view.ui.note {
                message(target, note, &look)?;
            }
        }
    }
    Ok(())
}
