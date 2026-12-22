//! Ambient atmosphere for the native shell: local time of day (dawn, day,
//! dusk, night with sun/moon/stars) and selectable weather moods (clear,
//! rain, snow, cloudy, mist). Everything is painted procedurally with egui
//! shapes — no network, no location access, no external assets.
//!
//! The effects are deterministic functions of `(index, seed, time)`, so
//! animation is smooth (continuous modulo motion with fades at the edges)
//! and stateless. Alpha values stay low so text on glass panels and the page
//! card always keeps strong contrast.

use aura_aui::theme::RegionStyle;
use aura_aui_render::theme::{mix, with_alpha};
use aura_aui_render::{paint_soft_glow, ChromeTheme};
use chrono::Timelike;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Auto,
    Clear,
    Rain,
    Snow,
    Cloudy,
    Mist,
}

impl Weather {
    pub fn parse(s: &str) -> Self {
        match s {
            "clear" => Weather::Clear,
            "rain" => Weather::Rain,
            "snow" => Weather::Snow,
            "cloudy" => Weather::Cloudy,
            "mist" => Weather::Mist,
            _ => Weather::Auto,
        }
    }

    /// `Auto` follows the local clock as a clear sky; explicit moods stay.
    fn resolved(self) -> Weather {
        match self {
            Weather::Auto => Weather::Clear,
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ambient {
    pub enabled: bool,
    pub weather: Weather,
    pub hour: f32,
    pub time: f64,
}

struct Mood {
    night: f32,
    dawn: f32,
    day: f32,
    dusk: f32,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let d = b - a;
    if d.abs() < 1e-6 {
        return if x >= b { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / d).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash01(i: u32, seed: u32) -> f32 {
    let mut x = i
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(seed.wrapping_mul(0x85EB_CA77));
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn clamp_alpha(v: f32) -> u8 {
    if v.is_finite() {
        v.clamp(0.0, 255.0) as u8
    } else {
        0
    }
}

fn weighted_color(parts: &[(f32, Color32)]) -> Color32 {
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let mut a = 0.0f32;
    let mut total = 0.0f32;
    for (w, c) in parts {
        let w = w.max(0.0);
        if w <= 0.0 {
            continue;
        }
        let [cr, cg, cb, ca] = c.to_srgba_unmultiplied();
        r += cr as f32 * w;
        g += cg as f32 * w;
        b += cb as f32 * w;
        a += ca as f32 * w;
        total += w;
    }
    if total <= 0.0 {
        return Color32::TRANSPARENT;
    }
    Color32::from_rgba_unmultiplied(
        (r / total).clamp(0.0, 255.0) as u8,
        (g / total).clamp(0.0, 255.0) as u8,
        (b / total).clamp(0.0, 255.0) as u8,
        (a / total).clamp(0.0, 255.0) as u8,
    )
}

impl Mood {
    fn at(hour: f32) -> Self {
        let h = hour.rem_euclid(24.0);
        let night = ((1.0 - smoothstep(5.0, 7.0, h)) + smoothstep(19.5, 21.5, h)).clamp(0.0, 1.0);
        let dawn = smoothstep(4.5, 6.0, h) * (1.0 - smoothstep(7.5, 9.5, h));
        let day = smoothstep(6.5, 8.0, h) * (1.0 - smoothstep(17.0, 19.0, h));
        let dusk = smoothstep(16.5, 18.5, h) * (1.0 - smoothstep(19.5, 21.5, h));
        let total = (night + dawn + day + dusk).max(0.001);
        Mood {
            night: night / total,
            dawn: dawn / total,
            day: day / total,
            dusk: dusk / total,
        }
    }
}

impl Ambient {
    pub fn new(enabled: bool, weather: &str, time: f64) -> Self {
        let now = chrono::Local::now();
        let hour = now.hour() as f32 + now.minute() as f32 / 60.0 + now.second() as f32 / 3600.0;
        Self::at_hour(enabled, weather, time, hour)
    }

    pub fn at_hour(enabled: bool, weather: &str, time: f64, hour: f32) -> Self {
        Ambient {
            enabled,
            weather: Weather::parse(weather),
            hour: hour.rem_euclid(24.0),
            time: if time.is_finite() { time.max(0.0) } else { 0.0 },
        }
    }

    pub fn repaint_after(&self) -> Option<Duration> {
        if !self.enabled {
            return None;
        }
        let ms = match self.weather.resolved() {
            Weather::Rain | Weather::Snow => 33,
            Weather::Cloudy | Weather::Mist => 55,
            Weather::Clear | Weather::Auto => {
                if Mood::at(self.hour).night > 0.15 {
                    110
                } else {
                    240
                }
            }
        };
        Some(Duration::from_millis(ms))
    }

    /// Paint the ambient sky/weather behind all chrome and page cards.
    pub fn paint_canvas(&self, painter: &Painter, full: Rect, theme: &ChromeTheme) {
        if !self.enabled || !full.is_positive() {
            return;
        }
        let p = painter.with_clip_rect(painter.clip_rect().intersect(full));
        let mood = Mood::at(self.hour);
        let weather = self.weather.resolved();

        // A gentle sky tint: regional colours stay dominant; time and
        // weather add a quiet wash of light.
        let tint = self.sky_tint(theme, &mood);
        p.rect_filled(full, 0.0, tint);

        self.paint_celestial(&p, full, theme, &mood);

        match weather {
            Weather::Rain => {
                let clouds = if theme.is_glass() { 6 } else { 4 };
                self.paint_clouds(&p, full, theme, clouds, 1.25, 0x51A1);
                self.paint_rain(&p, full, theme, 1.0, 0x7A11);
            }
            Weather::Snow => {
                self.paint_clouds(
                    &p,
                    full,
                    theme,
                    if theme.is_glass() { 4 } else { 3 },
                    0.9,
                    0x5A0F,
                );
                self.paint_snow(&p, full, theme, 1.0, 0x5F0A);
            }
            Weather::Cloudy => {
                self.paint_clouds(
                    &p,
                    full,
                    theme,
                    if theme.is_glass() { 7 } else { 5 },
                    1.0,
                    0x77C1,
                );
            }
            Weather::Mist => {
                self.paint_clouds(&p, full, theme, 3, 0.65, 0x3311);
                self.paint_mist(&p, full, theme, 1.0, 0x991D);
                self.paint_dew(&p, full, theme, 0.55, 0xD3E5);
            }
            Weather::Clear | Weather::Auto => {}
        }

        if theme.is_vintage() {
            // Archive dust / gold embers drifting on the dark desk.
            self.paint_dust(&p, full, theme, if theme.dark { 26 } else { 22 }, 0x1999);
            if self.weather.resolved() == Weather::Clear || self.weather.resolved() == Weather::Auto
            {
                // Slow, barely-there sweep of warm lamp light across the desk.
                let sweep = ((self.time as f32 * 0.035).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                paint_soft_glow(
                    &p,
                    Pos2::new(
                        full.left() + full.width() * (0.10 + 0.80 * sweep),
                        full.top() + 18.0,
                    ),
                    300.0,
                    if theme.dark {
                        theme.warm
                    } else {
                        Color32::from_rgb(0xE6, 0xC9, 0x8C)
                    },
                    20.0 + 14.0 * sweep,
                );
            }
        }

        // The Japanese sakura palette gets a few drifting petals in gentle
        // weather; kept very light so they never distract from content.
        if theme.region == RegionStyle::Japanese
            && !theme.is_vintage()
            && !matches!(weather, Weather::Rain | Weather::Snow)
        {
            let count = if theme.is_glass() { 14 } else { 9 };
            self.paint_petals(&p, full, theme, count, 0x5A4B);
        }
    }

    /// Drops, flakes or mist painted directly on the sidebar glass pane so
    /// precipitation is legible even when the canvas behind is mostly
    /// covered by the panel.
    pub fn paint_sidebar(&self, painter: &Painter, rect: Rect, theme: &ChromeTheme) {
        if !self.enabled || !rect.is_positive() {
            return;
        }
        let inset = if theme.is_glass() { 10.0 } else { 0.0 };
        let panel = rect.shrink(inset);
        if !panel.is_positive() {
            return;
        }
        let p = painter.with_clip_rect(painter.clip_rect().intersect(panel));
        let mood = Mood::at(self.hour);
        match self.weather.resolved() {
            Weather::Rain => {
                self.paint_rain(&p, panel, theme, 0.52, 0xBEEF);
            }
            Weather::Snow => {
                self.paint_snow(&p, panel, theme, 0.28, 0xC0DE);
            }
            Weather::Cloudy => {
                self.paint_clouds(&p, panel, theme, 2, 0.55, 0x22CC);
            }
            Weather::Mist => {
                self.paint_mist(&p, panel, theme, 0.55, 0x33DD);
                self.paint_dew(&p, panel, theme, 0.35, 0x44EE);
            }
            Weather::Clear | Weather::Auto => {
                if mood.night > 0.12 {
                    paint_soft_glow(
                        &p,
                        Pos2::new(panel.right() - 54.0, panel.top() + 78.0),
                        118.0,
                        mix(theme.sky, Color32::WHITE, 0.45),
                        54.0 * mood.night,
                    );
                    self.paint_stars(&p, panel, theme, mood.night, 0x0A11, 18);
                } else {
                    let sun_w = (mood.day + mood.dawn * 0.9 + mood.dusk * 0.9).clamp(0.0, 1.0);
                    if sun_w > 0.08 {
                        paint_soft_glow(
                            &p,
                            Pos2::new(panel.right() - 42.0, panel.top() + 54.0),
                            150.0,
                            mix(theme.warm, Color32::WHITE, 0.45),
                            48.0 * sun_w,
                        );
                    }
                }
            }
        }
        if theme.is_vintage() {
            self.paint_dust(&p, panel, theme, 9, 0x71A9);
        } else if theme.region == RegionStyle::Japanese
            && matches!(
                self.weather.resolved(),
                Weather::Clear | Weather::Auto | Weather::Cloudy | Weather::Mist
            )
        {
            self.paint_petals(&p, panel, theme, 4, 0x9B7);
        }
    }

    /// A whisper of condensation on the outer frame of a glass page card.
    /// Kept within the page padding so it never touches body copy.
    pub fn paint_card_edge(&self, painter: &Painter, card: Rect, radius: f32, theme: &ChromeTheme) {
        if !self.enabled || card.width() < 240.0 || card.height() < 200.0 {
            return;
        }
        if theme.is_vintage() {
            // A restrained drift of archive dust and one soft light wash over
            // the folio page; kept faint enough to never touch readability.
            let clip = painter.clip_rect().intersect(card);
            if clip.is_positive() {
                let p = painter.with_clip_rect(clip);
                let sweep = ((self.time as f32 * 0.05).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let warm = if theme.dark {
                    mix(theme.warm, Color32::WHITE, 0.15)
                } else {
                    mix(theme.warm, Color32::WHITE, 0.55)
                };
                paint_soft_glow(
                    &p,
                    Pos2::new(
                        card.left() + card.width() * (0.78 - 0.10 * sweep),
                        card.top() + 28.0,
                    ),
                    230.0,
                    warm,
                    if theme.dark { 26.0 } else { 20.0 },
                );
                if matches!(self.weather.resolved(), Weather::Rain | Weather::Mist) {
                    // Cool verdigris mist along the outer paper edge.
                    self.paint_mist(&p, card, theme, 0.14, 0x5A1E);
                }
                // Sparse golden/ember dust, deliberately tiny so headline and
                // body copy stay completely clear.
                self.paint_dust(&p, card, theme, 12, 0xCA4D);
            }
            return;
        }
        if !theme.is_glass() {
            return;
        }
        let weather = self.weather.resolved();
        if !matches!(weather, Weather::Rain | Weather::Mist) {
            return;
        }
        let band = card.shrink(radius + 4.0);
        if band.width() < 120.0 || band.height() < 80.0 {
            return;
        }
        let p = painter.with_clip_rect(painter.clip_rect().intersect(card));
        let density = if weather == Weather::Rain { 0.35 } else { 0.22 };
        self.paint_dew(&p, band, theme, density, 0xCA2D);
        if weather == Weather::Rain {
            // Two tiny rivulets hugging the outer glass edge.
            for i in 0..2u32 {
                let x = card.left()
                    + radius
                    + 14.0
                    + i as f32 * (card.width() - 2.0 * radius - 28.0) * 0.63;
                let h = card.height() - 2.0 * (radius + 10.0);
                let speed = 10.0 + i as f32 * 6.0;
                let len = 34.0 + i as f32 * 18.0;
                let y = card.top()
                    + radius
                    + 10.0
                    + ((self.time as f32 * speed + i as f32 * 180.0) % (h + len));
                if y - len < card.top() + radius {
                    continue;
                }
                let col = if theme.dark {
                    Color32::from_rgb(205, 228, 248)
                } else {
                    Color32::WHITE
                };
                let fade = smoothstep(card.top() + radius, card.top() + radius + 40.0, y)
                    * (1.0 - smoothstep(card.bottom() - radius - 40.0, card.bottom() - radius, y));
                if fade <= 0.01 {
                    continue;
                }
                for k in 0..3 {
                    let y0 = y - len * (k as f32 / 3.0);
                    let y1 = y - len * ((k as f32 + 1.0) / 3.0);
                    let alpha = (70.0 * fade * (1.0 - k as f32 * 0.28)) as u8;
                    p.line_segment(
                        [Pos2::new(x, y0), Pos2::new(x, y1)],
                        Stroke::new(1.4_f32, with_alpha(col, alpha)),
                    );
                }
                p.circle_filled(Pos2::new(x, y), 2.2, with_alpha(col, (150.0 * fade) as u8));
            }
        }
    }

    fn sky_tint(&self, theme: &ChromeTheme, mood: &Mood) -> Color32 {
        // The Vintage light theme also has a dark ink-green desk under the
        // pages, so time-of-day and weather tints use the dark treatment.
        let dark = theme.dark || theme.is_vintage();
        let clear_tint = weighted_color(&[
            (
                mood.day,
                with_alpha(
                    if dark {
                        mix(theme.warm, theme.canvas, 0.45)
                    } else {
                        mix(theme.warm, Color32::WHITE, 0.55)
                    },
                    if dark { 20 } else { 24 },
                ),
            ),
            (
                mood.dawn,
                with_alpha(
                    mix(theme.warm, Color32::from_rgb(255, 150, 165), 0.45),
                    if dark { 66 } else { 46 },
                ),
            ),
            (
                mood.dusk,
                with_alpha(
                    mix(theme.warm, theme.danger, 0.35),
                    if dark { 64 } else { 46 },
                ),
            ),
            (
                mood.night,
                with_alpha(
                    mix(
                        theme.sky,
                        if dark {
                            Color32::from_rgb(14, 22, 56)
                        } else {
                            Color32::from_rgb(72, 92, 148)
                        },
                        if dark { 0.78 } else { 0.55 },
                    ),
                    if dark { 120 } else { 82 },
                ),
            ),
        ]);
        let weather = self.weather.resolved();
        let weather_tint = match weather {
            Weather::Rain => with_alpha(
                if dark {
                    mix(theme.sky, Color32::from_rgb(8, 18, 32), 0.65)
                } else {
                    mix(theme.sky, Color32::from_rgb(96, 118, 140), 0.50)
                },
                if dark { 110 } else { 68 },
            ),
            Weather::Snow => with_alpha(
                if dark {
                    mix(theme.surface, Color32::from_rgb(170, 190, 215), 0.40)
                } else {
                    mix(Color32::WHITE, theme.sky, 0.45)
                },
                if dark { 86 } else { 86 },
            ),
            Weather::Cloudy => with_alpha(
                if dark {
                    mix(theme.surface, Color32::from_rgb(110, 122, 136), 0.35)
                } else {
                    mix(theme.muted, Color32::WHITE, 0.55)
                },
                if dark { 82 } else { 58 },
            ),
            Weather::Mist => with_alpha(
                if dark {
                    mix(theme.surface, Color32::from_rgb(160, 172, 184), 0.35)
                } else {
                    mix(Color32::WHITE, theme.sky, 0.35)
                },
                if dark { 84 } else { 82 },
            ),
            Weather::Clear | Weather::Auto => clear_tint,
        };
        if matches!(weather, Weather::Clear | Weather::Auto) {
            return clear_tint;
        }
        // Even an overcast rainy night stays recognisably night-time.
        if mood.night > 0.02 {
            let night_overlay = with_alpha(
                mix(
                    theme.sky,
                    Color32::from_rgb(16, 28, 70),
                    if dark { 0.70 } else { 0.42 },
                ),
                if dark { 96 } else { 58 },
            );
            mix(weather_tint, night_overlay, mood.night * 0.62)
        } else {
            weather_tint
        }
    }

    fn paint_celestial(&self, p: &Painter, full: Rect, theme: &ChromeTheme, mood: &Mood) {
        let weather = self.weather.resolved();
        if matches!(weather, Weather::Rain | Weather::Mist) {
            return;
        }
        let cloudy = weather == Weather::Cloudy;
        let snow = weather == Weather::Snow;

        // Sun arc from 06:00 to 19:00.
        let sun_w = (mood.day + mood.dawn * 0.95 + mood.dusk * 0.95).clamp(0.0, 1.0);
        if sun_w > 0.03 {
            let prog = ((self.hour - 6.0) / 13.0).clamp(0.0, 1.0);
            let x = full.left() + full.width() * (0.08 + 0.84 * prog);
            let arc = (prog * PI).sin();
            let y = full.top() + 112.0 + 180.0 * (1.0 - arc);
            let center = Pos2::new(x, y);
            let strength = sun_w
                * if cloudy {
                    0.55
                } else if snow {
                    0.5
                } else {
                    1.0
                };
            let warm = mix(theme.warm, Color32::from_rgb(255, 236, 200), 0.55);
            paint_soft_glow(
                p,
                center,
                240.0,
                warm,
                (if theme.dark { 78.0 } else { 72.0 }) * strength,
            );
            if !cloudy && !snow {
                if theme.is_vintage() {
                    // An engraved orbit ring and cardinal ticks around a
                    // brass-gold sun disc.
                    let ring = with_alpha(theme.warm, clamp_alpha(95.0 * strength));
                    p.circle_stroke(center, 74.0, Stroke::new(0.9_f32, ring));
                    p.circle_stroke(
                        center,
                        84.0,
                        Stroke::new(
                            0.7_f32,
                            with_alpha(theme.warm, clamp_alpha(48.0 * strength)),
                        ),
                    );
                    for k in 0..12 {
                        let ang = k as f32 * TAU / 12.0;
                        let (sr, cr) = (ang.sin(), ang.cos());
                        let inner = if k % 3 == 0 { 66.0 } else { 70.0 };
                        p.line_segment(
                            [
                                Pos2::new(center.x + inner * cr, center.y + inner * sr),
                                Pos2::new(center.x + 80.0 * cr, center.y + 80.0 * sr),
                            ],
                            Stroke::new(
                                if k % 3 == 0 { 1.1_f32 } else { 0.7_f32 },
                                with_alpha(theme.warm, clamp_alpha(90.0 * strength)),
                            ),
                        );
                    }
                }
                paint_soft_glow(
                    p,
                    center,
                    86.0,
                    mix(warm, Color32::WHITE, 0.6),
                    120.0 * strength,
                );
                let disc = if theme.is_vintage() {
                    mix(Color32::from_rgb(0xE8, 0xC0, 0x74), theme.warm, 0.35)
                } else {
                    mix(theme.warm, Color32::WHITE, 0.62)
                };
                p.circle_filled(
                    center,
                    27.0,
                    with_alpha(disc, clamp_alpha(235.0 * strength)),
                );
                if theme.is_vintage() {
                    p.circle_stroke(
                        center,
                        27.0,
                        Stroke::new(
                            1.2_f32,
                            with_alpha(
                                Color32::from_rgb(0xFB, 0xEF, 0xCF),
                                clamp_alpha(150.0 * strength),
                            ),
                        ),
                    );
                }
            }
        }

        // Moon arc from 19:00 to 06:00.
        if mood.night > 0.08 {
            let prog = ((self.hour - 19.0).rem_euclid(24.0) / 11.0).clamp(0.0, 1.0);
            let x = full.left() + full.width() * (0.12 + 0.76 * prog);
            let arc = (prog * PI).sin();
            let y = full.top() + 100.0 + 170.0 * (1.0 - arc);
            let center = Pos2::new(x, y);
            let strength = mood.night
                * if cloudy {
                    0.4
                } else if snow {
                    0.6
                } else {
                    1.0
                };
            let moon = mix(Color32::from_rgb(255, 247, 225), theme.warm, 0.15);
            paint_soft_glow(
                p,
                center,
                190.0,
                mix(Color32::from_rgb(195, 214, 245), theme.sky, 0.3),
                (if theme.dark { 72.0 } else { 46.0 }) * strength,
            );
            if !cloudy && !snow {
                if theme.is_vintage() {
                    let ring = with_alpha(theme.warm, clamp_alpha(86.0 * strength));
                    p.circle_stroke(center, 62.0, Stroke::new(0.9_f32, ring));
                    p.circle_stroke(
                        center,
                        70.0,
                        Stroke::new(
                            0.7_f32,
                            with_alpha(theme.warm, clamp_alpha(46.0 * strength)),
                        ),
                    );
                    for k in 0..8 {
                        let ang = k as f32 * TAU / 8.0;
                        let (sr, cr) = (ang.sin(), ang.cos());
                        p.line_segment(
                            [
                                Pos2::new(center.x + 55.0 * cr, center.y + 55.0 * sr),
                                Pos2::new(center.x + 64.0 * cr, center.y + 64.0 * sr),
                            ],
                            Stroke::new(
                                0.9_f32,
                                with_alpha(theme.warm, clamp_alpha(80.0 * strength)),
                            ),
                        );
                    }
                }
                p.circle_filled(
                    center,
                    23.0,
                    with_alpha(moon, clamp_alpha(232.0 * strength)),
                );
                p.circle_filled(
                    Pos2::new(x - 6.0, y - 4.0),
                    4.2,
                    with_alpha(theme.muted, clamp_alpha(46.0 * strength)),
                );
                p.circle_filled(
                    Pos2::new(x + 6.5, y + 5.0),
                    2.8,
                    with_alpha(theme.muted, clamp_alpha(40.0 * strength)),
                );
                p.circle_filled(
                    Pos2::new(x - 2.0, y + 8.0),
                    1.8,
                    with_alpha(theme.muted, clamp_alpha(34.0 * strength)),
                );
            }
        }

        let star_strength = mood.night
            * match weather {
                Weather::Cloudy => 0.25,
                Weather::Snow => 0.45,
                Weather::Clear | Weather::Auto => 1.0,
                Weather::Rain | Weather::Mist => 0.0,
            };
        if star_strength > 0.04 {
            self.paint_stars(p, full, theme, star_strength, 0x5712, 46);
        }
    }

    fn paint_dust(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, count: u32, seed: u32) {
        if rect.width() < 24.0 || rect.height() < 24.0 {
            return;
        }
        let t = self.time as f32;
        let h = rect.height() + 40.0;
        let w = rect.width();
        let gold = if theme.dark {
            Color32::from_rgb(0xE8, 0xCB, 0x8C)
        } else {
            Color32::from_rgb(0xF0, 0xD7, 0x9E)
        };
        let ember = theme.accent;
        for i in 0..count {
            let speed = 6.0 + hash01(i, seed + 1) * 12.0;
            let sway = 8.0 + hash01(i, seed + 2) * 20.0;
            let phase = hash01(i, seed + 3) * TAU;
            // Motes drift upward slowly and wrap at the top.
            let y = rect.bottom() + 20.0 - (hash01(i, seed + 4) * h + t * speed).rem_euclid(h);
            let x = rect.left()
                + 8.0
                + hash01(i, seed + 5) * (w - 16.0).max(1.0)
                + (t * 0.30 + phase).sin() * sway
                + (t * 0.17 + phase * 1.7).sin() * sway * 0.3;
            let fade = smoothstep(rect.top() - 20.0, rect.top() + 36.0, y)
                * (1.0 - smoothstep(rect.bottom() - 26.0, rect.bottom() + 20.0, y));
            if fade <= 0.01 {
                continue;
            }
            let hh = hash01(i, seed + 6);
            let r = 0.65 + hh * 1.55;
            let twinkle = 0.70 + 0.30 * (t * (0.5 + hash01(i, seed + 7)) + phase).sin();
            let base_a = if theme.dark { 110.0 } else { 92.0 };
            let alpha = clamp_alpha(base_a * fade * twinkle * (0.45 + 0.5 * hash01(i, seed + 8)));
            if alpha == 0 {
                continue;
            }
            let col = if i % 5 == 0 { ember } else { gold };
            if i % 7 == 0 && r > 1.25 {
                // A tiny four-point sparkle for the occasional brighter mote.
                let c = Pos2::new(x, y);
                paint_soft_glow(p, c, r * 4.5, col, alpha as f32 * 0.22);
                let arm = r * 2.6;
                p.line_segment(
                    [Pos2::new(c.x - arm, y), Pos2::new(c.x + arm, y)],
                    Stroke::new(0.8_f32, with_alpha(col, alpha)),
                );
                p.line_segment(
                    [Pos2::new(x, c.y - arm), Pos2::new(x, c.y + arm)],
                    Stroke::new(0.8_f32, with_alpha(col, alpha)),
                );
            } else {
                p.circle_filled(Pos2::new(x, y), r, with_alpha(col, alpha));
            }
        }
    }

    fn paint_petals(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, count: u32, seed: u32) {
        if rect.width() < 24.0 || rect.height() < 24.0 {
            return;
        }
        let t = self.time as f32;
        let dark = theme.dark;
        let base = mix(theme.warm, theme.accent, 0.32);
        let h = rect.height() + 60.0;
        let w = rect.width();
        for i in 0..count {
            let speed = 11.0 + hash01(i, seed + 1) * 16.0;
            let sway = 12.0 + hash01(i, seed + 2) * 22.0;
            let phase = hash01(i, seed + 3) * TAU;
            let y = rect.top() - 30.0 + (hash01(i, seed + 4) * h + t * speed).rem_euclid(h);
            let x = rect.left()
                + 12.0
                + hash01(i, seed + 5) * (w - 24.0).max(1.0)
                + (t * 0.42 + phase).sin() * sway
                + (t * 0.23 + phase * 1.7).sin() * sway * 0.35;
            let fade = smoothstep(rect.top() - 30.0, rect.top() + 30.0, y)
                * (1.0 - smoothstep(rect.bottom() - 30.0, rect.bottom() + 30.0, y));
            if fade <= 0.01 {
                continue;
            }
            let rot = phase + t * (0.30 + hash01(i, seed + 6) * 0.45);
            let size = 3.6 + hash01(i, seed + 7) * 3.8;
            let alpha = clamp_alpha(
                (if dark { 105.0 } else { 130.0 }) * fade * (0.55 + 0.35 * hash01(i, seed + 8)),
            );
            if alpha == 0 {
                continue;
            }
            let dir = Vec2::new(rot.cos(), rot.sin());
            let perp = Vec2::new(-rot.sin(), rot.cos());
            let origin = Pos2::new(x, y);
            let mut pts = Vec::with_capacity(8);
            for k in 0..8 {
                let a = k as f32 / 8.0 * TAU;
                let along = a.cos() * size;
                let across = a.sin() * size * 0.52;
                pts.push(origin + dir * along + perp * across);
            }
            p.add(Shape::convex_polygon(
                pts,
                with_alpha(base, alpha),
                Stroke::NONE,
            ));
        }
    }

    fn paint_stars(
        &self,
        p: &Painter,
        rect: Rect,
        theme: &ChromeTheme,
        strength: f32,
        seed: u32,
        count: u32,
    ) {
        let color = mix(Color32::from_rgb(255, 252, 242), theme.warm, 0.25);
        let scale = if theme.dark { 235.0 } else { 200.0 };
        for i in 0..count {
            let x = rect.left() + 10.0 + hash01(i, seed + 1) * (rect.width() - 20.0).max(1.0);
            let y = rect.top() + 8.0 + hash01(i, seed + 2) * (rect.height() * 0.82).max(1.0);
            let base = 0.35 + hash01(i, seed + 3) * 0.65;
            let phase = hash01(i, seed + 4) * TAU;
            let speed = 0.55 + hash01(i, seed + 5) * 1.45;
            let twinkle = 0.62 + 0.38 * ((self.time as f32) * speed + phase).sin();
            let a = clamp_alpha(strength * base * twinkle * scale);
            if a == 0 {
                continue;
            }
            let r = 0.8 + hash01(i, seed + 6) * 1.45;
            p.circle_filled(Pos2::new(x, y), r, with_alpha(color, a));
            if r > 1.75 && strength > 0.5 && i % 3 == 0 {
                paint_soft_glow(p, Pos2::new(x, y), r * 5.0, color, a as f32 * 0.35);
            }
        }
    }

    fn paint_clouds(
        &self,
        p: &Painter,
        rect: Rect,
        theme: &ChromeTheme,
        count: u32,
        alpha_scale: f32,
        seed: u32,
    ) {
        let col = if theme.dark {
            mix(theme.surface, Color32::from_rgb(175, 190, 210), 0.45)
        } else {
            mix(theme.surface, Color32::WHITE, 0.65)
        };
        let base_a = (if theme.dark { 36.0 } else { 62.0 }) * alpha_scale;
        let span = rect.width() + 520.0;
        let t = self.time as f32;
        for i in 0..count {
            let speed = 4.0 + hash01(i, seed + 1) * 7.0;
            let x0 =
                rect.left() - 260.0 + (hash01(i, seed + 2) * span + t * speed).rem_euclid(span);
            let y0 = rect.top() + rect.height() * (0.07 + hash01(i, seed + 3) * 0.42);
            let sc = 0.7 + hash01(i, seed + 4) * 0.8;
            for j in 0..4u32 {
                let off = (j as f32 - 1.5) * 54.0 * sc;
                let rr = (70.0 + hash01(i * 7 + j, seed + 5) * 55.0) * sc;
                let yy = y0 + (hash01(i * 5 + j, seed + 6) - 0.5) * 30.0 * sc;
                let a = base_a * (0.65 + 0.35 * hash01(i * 3 + j, seed + 7));
                paint_soft_glow(p, Pos2::new(x0 + off, yy), rr, col, a);
            }
        }
    }

    fn paint_mist(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, density: f32, seed: u32) {
        let col = if theme.dark {
            mix(theme.surface, Color32::from_rgb(190, 200, 214), 0.5)
        } else {
            mix(Color32::WHITE, theme.sky, 0.4)
        };
        let base = (if theme.dark { 32.0 } else { 58.0 }) * density;
        let span = rect.width() + 460.0;
        let t = self.time as f32;
        for i in 0..8u32 {
            let speed = 7.0 + hash01(i, seed + 1) * 10.0;
            let x = rect.left() - 230.0 + (hash01(i, seed + 2) * span + t * speed).rem_euclid(span);
            let y = rect.top()
                + rect.height() * (0.15 + hash01(i, seed + 3) * 0.7)
                + (t * 0.22 + i as f32 * 1.7).sin() * 10.0;
            let rr = 150.0 + hash01(i, seed + 4) * 120.0;
            let a = base * (0.7 + 0.3 * hash01(i, seed + 5));
            paint_soft_glow(p, Pos2::new(x, y), rr, col, a);
        }
    }

    fn paint_dew(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, density: f32, seed: u32) {
        let count = (54.0 * density).round().max(0.0) as u32;
        let hi = if theme.dark {
            Color32::from_rgb(225, 240, 255)
        } else {
            Color32::from_rgb(255, 255, 255)
        };
        let lo = Color32::from_rgb(18, 30, 42);
        let t = self.time as f32;
        for i in 0..count {
            let x = rect.left() + 4.0 + hash01(i, seed + 1) * (rect.width() - 8.0).max(1.0);
            let y = rect.top() + 4.0 + hash01(i, seed + 2) * (rect.height() - 8.0).max(1.0);
            let h = hash01(i, seed + 3);
            let r = 1.1 + h * h * 3.2;
            let shimmer = 0.82 + 0.18 * (t * (0.6 + hash01(i, seed + 4)) + i as f32).sin();
            let a = (if theme.dark { 46.0 } else { 58.0 }) * (0.55 + h * 0.45) * shimmer;
            p.circle_filled(
                Pos2::new(x + r * 0.28, y + r * 0.34),
                r * 1.05,
                with_alpha(lo, clamp_alpha(a * 0.45)),
            );
            p.circle_filled(
                Pos2::new(x, y),
                r,
                with_alpha(mix(theme.sky, Color32::WHITE, 0.55), clamp_alpha(a * 0.62)),
            );
            p.circle_filled(
                Pos2::new(x - r * 0.30, y - r * 0.34),
                r * 0.34,
                with_alpha(hi, clamp_alpha(a * 1.9)),
            );
        }
    }

    fn paint_rain(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, density: f32, seed: u32) {
        if rect.width() < 20.0 || rect.height() < 20.0 {
            return;
        }
        let t = self.time as f32;
        let w = rect.width();
        let h = rect.height();
        let dark = theme.dark;

        // 1. Fine falling rain streaks, slightly slanted and soft.
        let streak_n = (48.0 * density).round().max(0.0) as u32;
        let streak_col = if dark {
            Color32::from_rgb(185, 212, 238)
        } else {
            Color32::from_rgb(92, 114, 138)
        };
        for i in 0..streak_n {
            let speed = 520.0 + hash01(i, seed + 1) * 420.0;
            let len = 18.0 + hash01(i, seed + 2) * 34.0;
            let travel = h + 140.0;
            let y =
                rect.top() - 70.0 + (hash01(i, seed + 3) * travel + t * speed).rem_euclid(travel);
            let x = rect.left()
                + -30.0
                + (hash01(i, seed + 4) * (w + 60.0) + y * 0.10).rem_euclid(w + 60.0);
            let fade = smoothstep(rect.top() - 70.0, rect.top() + 30.0, y)
                * (1.0 - smoothstep(rect.bottom() - 60.0, rect.bottom() + 70.0, y));
            if fade <= 0.01 {
                continue;
            }
            let alpha = clamp_alpha(
                (if dark { 52.0 } else { 34.0 }) * (0.45 + 0.55 * hash01(i, seed + 5)) * fade,
            );
            p.line_segment(
                [Pos2::new(x, y), Pos2::new(x - len * 0.16, y + len)],
                Stroke::new(1.0_f32, with_alpha(streak_col, alpha)),
            );
        }

        // 2. Tiny condensation beads clinging to the glass.
        self.paint_dew(p, rect, theme, density, seed + 0xD3);

        // 3. Slow rivulets sliding down with a wobble, soft trail and glossy head.
        let drop_n = (if theme.is_glass() { 16.0 } else { 11.0 } * density)
            .round()
            .max(1.0) as u32;
        let light = if dark {
            Color32::from_rgb(208, 230, 250)
        } else {
            Color32::from_rgb(255, 255, 255)
        };
        let shadow = Color32::from_rgb(16, 28, 42);
        for i in 0..drop_n {
            let speed = 24.0 + hash01(i, seed + 20) * 54.0;
            let phase = hash01(i, seed + 21);
            let len = 34.0 + hash01(i, seed + 22) * 92.0;
            let rad = 2.1 + hash01(i, seed + 23) * 2.2;
            let travel = h + len + 90.0;
            let cyc = ((t * speed / travel) + phase).rem_euclid(1.0);
            let y = rect.top() - len - 40.0 + cyc * travel;
            let fade = smoothstep(0.0, 0.07, cyc) * (1.0 - smoothstep(0.90, 1.0, cyc));
            if fade <= 0.01 {
                continue;
            }
            let base_x = rect.left() + (0.05 + 0.90 * hash01(i, seed + 24)) * w;
            let wob_amp = 1.8 + hash01(i, seed + 25) * 4.5;
            let wob_freq = 0.010 + hash01(i, seed + 26) * 0.010;
            let wob_phase = hash01(i, seed + 27) * TAU;
            let x_at = |yy: f32| -> f32 {
                base_x + (((yy - rect.top()) * wob_freq + wob_phase + i as f32).sin()) * wob_amp
            };
            let mut pts = Vec::with_capacity(6);
            for k in 0..=5 {
                let yy = y - len * (k as f32 / 5.0);
                pts.push(Pos2::new(x_at(yy), yy));
            }
            // Soft shadow side of the trail, then the bright body.
            let shadow_pts: Vec<Pos2> = pts
                .iter()
                .map(|q| Pos2::new(q.x + rad * 0.45, q.y + 0.8))
                .collect();
            p.add(Shape::line(
                shadow_pts,
                Stroke::new(
                    rad * 1.25,
                    with_alpha(shadow, clamp_alpha(30.0 * fade * density)),
                ),
            ));
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(
                    rad * 0.72,
                    with_alpha(
                        light,
                        clamp_alpha((if dark { 120.0 } else { 150.0 }) * fade * density),
                    ),
                ),
            ));
            // Head of the drop: a tiny bead with shadow + specular highlight.
            let hx = x_at(y);
            p.circle_filled(
                Pos2::new(hx + rad * 0.32, y + rad * 0.36),
                rad * 1.30,
                with_alpha(shadow, clamp_alpha(40.0 * fade * density)),
            );
            p.circle_filled(
                Pos2::new(hx, y),
                rad * 1.22,
                with_alpha(
                    if dark {
                        Color32::from_rgb(172, 206, 236)
                    } else {
                        light
                    },
                    clamp_alpha((if dark { 170.0 } else { 155.0 }) * fade * density),
                ),
            );
            p.circle_filled(
                Pos2::new(hx - rad * 0.32, y - rad * 0.36),
                rad * 0.44,
                with_alpha(Color32::WHITE, clamp_alpha(190.0 * fade)),
            );
        }
    }

    fn paint_snow(&self, p: &Painter, rect: Rect, theme: &ChromeTheme, density: f32, seed: u32) {
        if rect.width() < 20.0 || rect.height() < 20.0 {
            return;
        }
        let t = self.time as f32;
        let dark = theme.dark;
        let w = rect.width();
        let h = rect.height();
        let flake = mix(Color32::WHITE, theme.sky, if dark { 0.16 } else { 0.10 });
        let count = (72.0 * density).round().max(0.0) as u32;
        for i in 0..count {
            let speed = 14.0 + hash01(i, seed + 1) * 34.0;
            let drift = 10.0 + hash01(i, seed + 2) * 30.0;
            let phase = hash01(i, seed + 3) * TAU;
            let hh = hash01(i, seed + 4);
            let r = 1.2 + hh * hh * 3.8;
            let travel = h + 44.0;
            let raw_y = (hash01(i, seed + 5) * travel + t * speed).rem_euclid(travel);
            let y = rect.top() - 22.0 + raw_y;
            let sway =
                ((t * 0.42 + phase).sin()) * drift + ((t * 0.17 + phase * 2.0).sin()) * drift * 0.4;
            let x = rect.left() + 12.0 + hash01(i, seed + 6) * (w - 24.0).max(1.0) + sway;
            let fade = smoothstep(rect.top() - 22.0, rect.top() + 18.0, y)
                * (1.0 - smoothstep(rect.bottom() - 24.0, rect.bottom() + 22.0, y));
            if fade <= 0.01 {
                continue;
            }
            let alpha = clamp_alpha(
                (if dark { 205.0 } else { 230.0 }) * fade * (0.55 + 0.35 * hash01(i, seed + 7)),
            );
            if theme.is_glass() && r > 2.8 && i % 2 == 0 {
                paint_soft_glow(p, Pos2::new(x, y), r * 4.2, flake, alpha as f32 * 0.30);
            }
            p.circle_filled(Pos2::new(x, y), r, with_alpha(flake, alpha));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_parsing_is_strict_and_round_trips() {
        for (name, w) in [
            ("auto", Weather::Auto),
            ("clear", Weather::Clear),
            ("rain", Weather::Rain),
            ("snow", Weather::Snow),
            ("cloudy", Weather::Cloudy),
            ("mist", Weather::Mist),
        ] {
            assert_eq!(Weather::parse(name), w);
        }
        assert_eq!(Weather::parse("lava"), Weather::Auto);
        assert_eq!(Weather::parse(""), Weather::Auto);
    }

    #[test]
    fn time_of_day_weights_always_sum_to_one() {
        for step in 0..=96 {
            let hour = step as f32 * 0.25;
            let m = Mood::at(hour);
            let sum = m.night + m.dawn + m.day + m.dusk;
            assert!((sum - 1.0).abs() < 0.001, "hour {hour}: sum {sum}");
            assert!(m.night >= 0.0 && m.dawn >= 0.0 && m.day >= 0.0 && m.dusk >= 0.0);
        }
        assert!(Mood::at(12.0).day > 0.95);
        assert!(Mood::at(0.0).night > 0.95);
        assert!(Mood::at(6.0).dawn > 0.3);
        assert!(Mood::at(18.0).dusk > 0.2);
    }

    #[test]
    fn ambient_respects_enabled_and_repaint_schedule() {
        let off = Ambient::at_hour(false, "rain", 0.0, 12.0);
        assert!(off.repaint_after().is_none());
        let rain = Ambient::at_hour(true, "rain", 0.0, 12.0);
        assert_eq!(rain.repaint_after().unwrap().as_millis(), 33);
        let snow = Ambient::at_hour(true, "snow", 0.0, 12.0);
        assert_eq!(snow.repaint_after().unwrap().as_millis(), 33);
        let cloudy = Ambient::at_hour(true, "cloudy", 0.0, 12.0);
        assert_eq!(cloudy.repaint_after().unwrap().as_millis(), 55);
        let clear_day = Ambient::at_hour(true, "auto", 0.0, 12.0);
        assert_eq!(clear_day.repaint_after().unwrap().as_millis(), 240);
        let clear_night = Ambient::at_hour(true, "auto", 0.0, 23.0);
        assert_eq!(clear_night.repaint_after().unwrap().as_millis(), 110);
        assert!((Ambient::at_hour(true, "auto", 0.0, 25.5).hour - 1.5).abs() < 0.001);
        assert!(Ambient::at_hour(true, "auto", f64::NAN, 12.0).time == 0.0);
        assert!(hash01(7, 0x1234).is_finite());
        assert!((0.0..=1.0).contains(&hash01(99, 0xABCD)));
    }
}
