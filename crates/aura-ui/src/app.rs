//! The Arc-inspired browser shell: animated-feeling but calm gradient
//! sidebar, spaces, tab list, floating address pill, command palette-free
//! keyboard flow, error/loading screens, suggestions and toasts.

use crate::ambient::Ambient;
use aura_aui::theme::{RegionStyle, UiStyle};
use aura_aui::CallbackArg;
use aura_aui_render::fonts::{
    install as install_fonts, CAPS, CAPS_BOLD, MONO, SANS_400, SANS_500, SANS_600, SANS_700,
    SANS_800, SERIF, SERIF_BRITISH, SERIF_BRITISH_BOLD, SERIF_BRITISH_ITALIC, SERIF_ITALIC,
    SERIF_VINTAGE, SERIF_VINTAGE_BOLD, SERIF_VINTAGE_ITALIC,
};
use aura_aui_render::icons::paint_icon;
use aura_aui_render::motifs::{
    paint_archive_frame, paint_glass_rim, paint_paper_grain, paint_rounded_gradient,
    paint_soft_glow, paint_watermark,
};
use aura_aui_render::page::{
    build_page_cache, draw_page, find_widgets, keyboard_scroll, mask_rounded_corners_solid,
    paint_linear_gradient, paint_soft_shadow, reveal_widget, PageCache, PageState,
};
use aura_aui_render::theme::{mix, with_alpha, ChromeTheme};
use aura_aui_render::{AuiHost, HostImage, ImageInfo, RenderImage};
use aura_browser::{
    fallback_title, host_label, is_newtab_url, is_valid_tab_url, resolve_user_input,
    sanitize_title, Browser, ImageEntry, InputTarget, PageError, PageErrorKind, TabStatus,
    SPACE_COLORS,
};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, CentralPanel, Color32, Context, CornerRadius, CursorIcon, FontFamily, FontId,
    Frame, Galley, Id, Key, Margin, Order, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    TextEdit, TextStyle, Ui, Vec2,
};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use url::Url;

const SIDEBAR_W: f32 = 286.0;
const RAIL_W: f32 = 64.0;
const TOOLBAR_H: f32 = 44.0;
const CARD_RADIUS: f32 = 16.0;
const ADDRESS_ID: &str = "aura-address-input";

fn addr_id() -> Id {
    Id::new(ADDRESS_ID)
}

fn find_id() -> Id {
    Id::new("aura-find-input")
}

fn parse_color(hex: &str) -> Color32 {
    aura_aui_render::theme::hex(hex)
}

/// Serif family for the active regional aesthetic (Liberation Serif for the
/// British region, Instrument Serif elsewhere).
fn serif_for(theme: &ChromeTheme, weight: u16, italic: bool) -> FontFamily {
    if theme.is_vintage() {
        let name = if italic {
            SERIF_VINTAGE_ITALIC
        } else if weight >= 700 {
            SERIF_VINTAGE_BOLD
        } else {
            SERIF_VINTAGE
        };
        return FontFamily::Name(name.into());
    }
    match theme.region {
        RegionStyle::British => {
            let name = if italic {
                SERIF_BRITISH_ITALIC
            } else if weight >= 600 {
                SERIF_BRITISH_BOLD
            } else {
                SERIF_BRITISH
            };
            FontFamily::Name(name.into())
        }
        _ => FontFamily::Name(if italic { SERIF_ITALIC } else { SERIF }.into()),
    }
}

fn brand_font(theme: &ChromeTheme) -> FontFamily {
    if theme.is_vintage() {
        return FontFamily::Name(SERIF_VINTAGE_BOLD.into());
    }
    match theme.region {
        RegionStyle::Classic => sans(700),
        _ => serif_for(theme, 600, false),
    }
}

/// Inscriptional capitals for archive labels, or the usual sans in the
/// legacy Material / Glass styles.
fn caps_font(theme: &ChromeTheme, weight: u16) -> FontFamily {
    if theme.is_vintage() {
        FontFamily::Name(if weight >= 700 { CAPS_BOLD } else { CAPS }.into())
    } else {
        sans(weight)
    }
}

fn mono_font() -> FontFamily {
    FontFamily::Name(MONO.into())
}

fn region_tag(theme: &ChromeTheme) -> Option<&'static str> {
    match theme.region {
        RegionStyle::Classic => None,
        RegionStyle::Chinese => Some("新中式"),
        RegionStyle::Japanese => Some("和風"),
        RegionStyle::British => Some("BRITISH"),
    }
}

fn style_shadow(p: &egui::Painter, rect: Rect, radius: f32, strength: f32, theme: &ChromeTheme) {
    let mult = if theme.is_glass() {
        1.25
    } else if theme.is_vintage() {
        if theme.dark {
            1.15
        } else {
            0.95
        }
    } else {
        0.5
    };
    paint_soft_shadow(p, rect, radius, strength * mult, theme.dark);
}

/// A style-aware floating panel: soft shadow, rounded fill, hairline border
/// and (for Liquid Glass) a specular rim.
fn paint_panel(
    p: &egui::Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    border: Color32,
    shadow: f32,
    theme: &ChromeTheme,
) {
    if shadow > 0.0 {
        style_shadow(p, rect, radius, shadow, theme);
    }
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    if theme.is_vintage() {
        let top = with_alpha(
            mix(fill, Color32::WHITE, if theme.dark { 0.045 } else { 0.13 }),
            fill.a(),
        );
        let bottom = with_alpha(
            mix(fill, theme.warm, if theme.dark { 0.06 } else { 0.035 }),
            fill.a(),
        );
        paint_rounded_gradient(p, rect, radius, top, bottom);
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(1.15_f32, mix(border, theme.text, 0.18)),
            StrokeKind::Inside,
        );
        if rect.height() >= 38.0 && rect.width() >= 56.0 {
            paint_archive_frame(p, rect, radius, theme, 0.92);
        }
        return;
    }
    if theme.is_glass() {
        let top = with_alpha(
            mix(fill, Color32::WHITE, if theme.dark { 0.12 } else { 0.24 }),
            fill.a(),
        );
        paint_rounded_gradient(p, rect, radius, top, fill);
    } else {
        p.rect_filled(rect, cr, fill);
    }
    p.rect_stroke(rect, cr, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    if theme.is_glass() {
        paint_glass_rim(p, rect, radius, theme, 0.9);
    }
}

fn paint_page_shadow(p: &egui::Painter, rect: Rect, radius: f32, theme: &ChromeTheme) {
    if theme.is_glass() {
        style_shadow(p, rect, radius, 1.45, theme);
    } else if theme.is_vintage() {
        style_shadow(p, rect, radius, if theme.dark { 1.5 } else { 1.12 }, theme);
    } else {
        style_shadow(p, rect, radius, 0.42, theme);
    }
}

fn paint_page_border(p: &egui::Painter, rect: Rect, radius: f32, theme: &ChromeTheme) {
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    if theme.is_vintage() {
        let ink = mix(theme.border, theme.text, 0.35);
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(
                1.35_f32,
                with_alpha(ink, if theme.dark { 210 } else { 225 }),
            ),
            StrokeKind::Inside,
        );
        paint_archive_frame(p, rect, radius, theme, 1.15);
    } else if theme.is_glass() {
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(1.1_f32, with_alpha(theme.highlight, 178)),
            StrokeKind::Inside,
        );
        paint_glass_rim(p, rect, radius, theme, 0.78);
    } else {
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(
                1.0_f32,
                with_alpha(theme.border, if theme.dark { 160 } else { 210 }),
            ),
            StrokeKind::Inside,
        );
    }
}

fn blank_page_fill(theme: &ChromeTheme) -> Color32 {
    if theme.is_glass() {
        with_alpha(
            mix(theme.bg, theme.surface, 0.35),
            if theme.dark { 246 } else { 242 },
        )
    } else {
        theme.bg
    }
}

/// For the light Vintage theme the surrounding chrome (sidebar, ledger
/// column) is a deep ink-green panel holding parchment pages. Rather than
/// duplicating every colour decision in the sidebar, we hand its drawing
/// code a dark-surface palette clone; the page itself keeps the light
/// archive tokens.
fn sidebar_theme(theme: &ChromeTheme) -> ChromeTheme {
    if !theme.is_vintage() || theme.dark {
        return theme.clone();
    }
    let mut t = theme.clone();
    t.dark = true;
    t.sidebar_top = Color32::from_rgb(0x1E, 0x2D, 0x28);
    t.sidebar_bottom = Color32::from_rgb(0x13, 0x1F, 0x1C);
    t.bg = Color32::from_rgb(0x16, 0x22, 0x1F);
    t.surface = Color32::from_rgb(0x1E, 0x2D, 0x28);
    t.surface2 = Color32::from_rgb(0x28, 0x3A, 0x33);
    t.text = Color32::from_rgb(0xF1, 0xE6, 0xD0);
    t.muted = Color32::from_rgb(0xB4, 0xA7, 0x8A);
    t.border = Color32::from_rgb(0x5E, 0x63, 0x4F);
    t.accent = Color32::from_rgb(0xCE, 0xA6, 0x5E);
    t.accent_soft = Color32::from_rgb(0x2D, 0x43, 0x3A);
    t.accent_ink = Color32::from_rgb(0xF4, 0xE6, 0xC5);
    t.warm = Color32::from_rgb(0xD6, 0x63, 0x47);
    t.danger = Color32::from_rgb(0xE0, 0x72, 0x58);
    t.on_accent = Color32::from_rgb(0x1A, 0x13, 0x0D);
    t.sky = Color32::from_rgb(0x6F, 0x95, 0x8D);
    t.tab_active = Color32::from_rgb(0x2C, 0x42, 0x3A);
    t.tab_hover = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
    t.glass = Color32::from_rgb(0x20, 0x30, 0x2B);
    t.highlight = with_alpha(Color32::from_rgb(0xEF, 0xDA, 0xAD), 150);
    t.shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
    t
}

fn decorative_page_card(p: &egui::Painter, card: Rect, radius: f32, theme: &ChromeTheme) {
    paint_page_shadow(p, card, radius, theme);
    let cr = CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8);
    let base = blank_page_fill(theme);
    if theme.is_vintage() {
        let top = mix(base, theme.surface, if theme.dark { 0.35 } else { 0.55 });
        let bottom = mix(base, theme.warm, if theme.dark { 0.07 } else { 0.055 });
        paint_rounded_gradient(p, card, radius, top, bottom);
        let clip_p = p.with_clip_rect(p.clip_rect().intersect(card));
        paint_paper_grain(&clip_p, card.shrink(8.0), theme.dark, 0.9);
    } else if theme.is_glass() {
        let top = with_alpha(
            mix(base, Color32::WHITE, if theme.dark { 0.12 } else { 0.22 }),
            base.a(),
        );
        let bottom = with_alpha(
            mix(base, theme.sky, if theme.dark { 0.12 } else { 0.14 }),
            base.a(),
        );
        paint_rounded_gradient(p, card, radius, top, bottom);
    } else {
        p.rect_filled(card, cr, base);
    }
    if theme.is_vintage() || theme.region != RegionStyle::Classic {
        paint_watermark(p, card, theme, 0.9);
    }
    paint_page_border(p, card, radius, theme);
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn make_galley(
    ctx: &Context,
    text: &str,
    size: f32,
    family: FontFamily,
    color: Color32,
    max_width: f32,
    max_rows: usize,
    halign: Align,
    letter_spacing: f32,
    line_height: Option<f32>,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(
        text.to_string(),
        FontId::new(size, family),
        color,
        max_width,
    );
    job.wrap.max_rows = max_rows;
    job.wrap.break_anywhere = max_rows == 1;
    job.wrap.overflow_character = Some('…');
    job.halign = halign;
    if let Some(sec) = job.sections.first_mut() {
        sec.format.extra_letter_spacing = letter_spacing;
        sec.format.line_height = line_height;
    }
    ctx.fonts(|f| f.layout_job(job))
}

fn sans(weight: u16) -> FontFamily {
    let name = match weight {
        800 => SANS_800,
        700 => SANS_700,
        600 => SANS_600,
        500 => SANS_500,
        _ => SANS_400,
    };
    FontFamily::Name(name.into())
}

fn paint_centered_galley(
    painter: &egui::Painter,
    cx: f32,
    top: f32,
    galley: &Arc<Galley>,
    color: Color32,
) -> f32 {
    // `galley` was laid out with Align::Center, so x = 0 is its centre line.
    let size = galley.size();
    painter.galley(Pos2::new(cx, top), galley.clone(), color);
    top + size.y
}

fn truncate_galley(
    ctx: &Context,
    text: &str,
    size: f32,
    family: FontFamily,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    make_galley(
        ctx,
        text,
        size,
        family,
        color,
        max_width.max(8.0),
        1,
        Align::LEFT,
        0.0,
        None,
    )
}

// ---------------------------------------------------------------------------
// Chrome widgets
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn chrome_icon_btn(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    icon: &str,
    tooltip: &str,
    enabled: bool,
    active: bool,
    theme: &ChromeTheme,
    icon_size: f32,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, id, sense);
    let hovered = resp.hovered() && enabled;
    let t = ui.ctx().animate_bool_with_time(id.with("hv"), hovered, 0.1);
    let p = ui.painter();
    let glass = theme.is_glass();
    let radius_f = if theme.is_vintage() {
        5.0
    } else {
        (rect.width().min(rect.height()) * 0.5)
            .floor()
            .clamp(6.0, 24.0)
    };
    let radius = radius_f as u8;
    let cr = CornerRadius::same(radius);
    if active {
        let fill = if glass {
            with_alpha(mix(theme.surface, theme.accent_soft, 0.55), 218)
        } else {
            theme.accent_soft
        };
        p.rect_filled(rect, cr, fill);
        if glass {
            paint_glass_rim(p, rect, radius_f, theme, 0.72);
        }
    } else if t > 0.01 {
        let bg = if glass {
            Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                ((if theme.dark { 30.0 } else { 90.0 }) * t) as u8,
            )
        } else if theme.is_material() {
            with_alpha(theme.text, (18.0 * t) as u8)
        } else if theme.dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, (26.0 * t) as u8)
        } else {
            Color32::from_rgba_unmultiplied(28, 44, 36, (20.0 * t) as u8)
        };
        p.rect_filled(rect, cr, bg);
        if glass {
            paint_glass_rim(p, rect, radius_f, theme, 0.4 * t);
        }
    }
    let color = if !enabled {
        with_alpha(theme.muted, 95)
    } else if active {
        theme.accent_ink
    } else {
        theme.text
    };
    if !icon.is_empty() {
        let sq = Rect::from_center_size(rect.center(), Vec2::splat(icon_size));
        paint_icon(p, sq, icon, color);
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let resp = if resp.hovered() && !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    };
    resp.clicked() && enabled
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PillKind {
    Primary,
    Secondary,
    Ghost,
}

fn chrome_pill_btn(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    label: &str,
    icon: Option<&str>,
    kind: PillKind,
    theme: &ChromeTheme,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let t = ui.ctx().animate_bool_with_time(id.with("hv"), hovered, 0.1);
    let p = ui.painter();
    let glass = theme.is_glass();
    let vintage = theme.is_vintage();
    let (base_bg, base_fg, border) = match kind {
        PillKind::Primary => (
            theme.accent,
            theme.on_accent,
            if vintage {
                Some(mix(theme.accent, theme.warm, 0.38))
            } else {
                None
            },
        ),
        PillKind::Secondary => {
            if vintage {
                (
                    mix(theme.surface, theme.bg, 0.25),
                    theme.text,
                    Some(with_alpha(mix(theme.border, theme.text, 0.24), 225)),
                )
            } else if glass {
                (
                    with_alpha(theme.surface, if theme.dark { 182 } else { 188 }),
                    theme.text,
                    Some(with_alpha(theme.highlight, 170)),
                )
            } else {
                (theme.surface2, theme.text, Some(theme.border))
            }
        }
        PillKind::Ghost => (Color32::TRANSPARENT, theme.text, None),
    };
    let bg = match kind {
        PillKind::Primary => mix(
            base_bg,
            Color32::WHITE,
            0.10 * t + if pressed { 0.06 } else { 0.0 },
        ),
        PillKind::Secondary => mix(base_bg, theme.text, 0.06 * t),
        PillKind::Ghost => with_alpha(theme.text, (0.07 * t * 255.0) as u8),
    };
    let fg = base_fg;
    let radius_f = if vintage {
        3.0
    } else {
        (rect.height() * 0.5).round().clamp(10.0, 24.0)
    };
    let radius = radius_f as u8;
    let cr = CornerRadius::same(radius);
    if kind == PillKind::Primary && (glass || vintage) {
        paint_soft_shadow(
            p,
            rect,
            radius_f,
            if vintage { 0.5 } else { 1.0 },
            theme.dark,
        );
    }
    if bg.a() > 0 {
        let fill = if glass && kind == PillKind::Primary {
            with_alpha(bg, 236)
        } else {
            bg
        };
        if glass && matches!(kind, PillKind::Primary | PillKind::Secondary) {
            let top = with_alpha(
                mix(fill, Color32::WHITE, if theme.dark { 0.14 } else { 0.26 }),
                fill.a(),
            );
            paint_rounded_gradient(p, rect, radius_f, top, fill);
        } else if vintage {
            let top = mix(fill, Color32::WHITE, if theme.dark { 0.05 } else { 0.10 });
            let bottom = mix(fill, theme.text, if theme.dark { 0.05 } else { 0.025 });
            paint_rounded_gradient(p, rect, radius_f, top, bottom);
        } else {
            p.rect_filled(rect, cr, fill);
        }
    }
    if let Some(b) = border {
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(if vintage { 1.1_f32 } else { 1.0_f32 }, b),
            StrokeKind::Inside,
        );
    }
    if vintage && kind == PillKind::Primary {
        p.rect_stroke(
            rect.shrink(2.8),
            CornerRadius::same(1),
            Stroke::new(0.8_f32, with_alpha(fg, 68)),
            StrokeKind::Inside,
        );
    }
    if glass && matches!(kind, PillKind::Primary | PillKind::Secondary) {
        paint_glass_rim(
            p,
            rect,
            radius_f,
            theme,
            if kind == PillKind::Primary {
                0.95
            } else {
                0.72
            },
        );
    }
    let galley = make_galley(
        ui.ctx(),
        label,
        if vintage { 13.2 } else { 14.5 },
        if vintage {
            caps_font(theme, 700)
        } else {
            sans(600)
        },
        fg,
        f32::INFINITY,
        1,
        Align::LEFT,
        if vintage { 0.35 } else { 0.0 },
        None,
    );
    let icon_w = if icon.is_some() { 18.0 + 7.0 } else { 0.0 };
    let content_w = icon_w + galley.size().x;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let sq = Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(18.0));
        paint_icon(p, sq, ic, fg);
        x += icon_w;
    }
    p.galley_with_override_text_color(
        Pos2::new(x, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn paint_tab_badge(p: &egui::Painter, rect: Rect, title: &str, url: &str, theme: &ChromeTheme) {
    if theme.is_vintage() {
        let cr = CornerRadius::same(3);
        let mut icon_name = "globe";
        let mut draw_letter = false;
        if let Ok(parsed) = Url::parse(url) {
            if parsed.scheme() == "aura" {
                icon_name = match parsed.host_str().unwrap_or("newtab") {
                    "newtab" | "start" => "sparkles",
                    "history" => "clock",
                    "bookmarks" => "bookmark",
                    "settings" => "settings",
                    "guide" => "book",
                    "search" => "search",
                    "focus" => "compass",
                    _ => "globe",
                };
            } else {
                draw_letter = true;
            }
        } else {
            draw_letter = true;
        }
        let bg = mix(theme.surface2, theme.tab_active, 0.4);
        p.rect_filled(rect, cr, bg);
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, with_alpha(theme.accent, 130)),
            StrokeKind::Inside,
        );
        if draw_letter {
            let host = Url::parse(url)
                .ok()
                .and_then(|u| {
                    u.host_str()
                        .map(|h| h.trim_start_matches("www.").to_string())
                })
                .unwrap_or_default();
            let letter = host
                .chars()
                .chain(title.chars())
                .find(|ch| ch.is_alphanumeric())
                .map(|ch| ch.to_uppercase().to_string())
                .unwrap_or_else(|| "A".into());
            let g = make_galley(
                p.ctx(),
                &letter,
                rect.width() * 0.62,
                serif_for(theme, 700, false),
                theme.accent,
                f32::INFINITY,
                1,
                Align::LEFT,
                0.0,
                None,
            );
            p.galley(
                Pos2::new(
                    rect.center().x - g.size().x * 0.5,
                    rect.center().y - g.size().y * 0.5 - 0.5,
                ),
                g,
                theme.accent,
            );
        } else {
            let s = rect.width() * 0.56;
            paint_icon(
                p,
                Rect::from_center_size(rect.center(), Vec2::splat(s)),
                icon_name,
                theme.accent,
            );
        }
        return;
    }
    let cr = CornerRadius::same((rect.width() * 0.30).round().clamp(5.0, 9.0) as u8);
    if let Ok(parsed) = Url::parse(url) {
        if parsed.scheme() == "aura" {
            let host = parsed.host_str().unwrap_or("newtab");
            let (bg, fg, icon) = match host {
                "newtab" | "start" => (theme.accent_soft, theme.accent_ink, "sparkles"),
                "history" => (with_alpha(theme.sky, 220), theme.accent_ink, "clock"),
                "bookmarks" => (with_alpha(theme.sky, 200), theme.accent_ink, "bookmark"),
                "settings" => (theme.surface2, theme.text, "settings"),
                "guide" => (with_alpha(theme.accent_soft, 220), theme.accent_ink, "book"),
                "search" => (with_alpha(theme.sky, 220), theme.accent_ink, "search"),
                _ => (theme.surface2, theme.text, "globe"),
            };
            p.rect_filled(rect, cr, bg);
            let s = rect.width() * 0.58;
            paint_icon(
                p,
                Rect::from_center_size(rect.center(), Vec2::splat(s)),
                icon,
                fg,
            );
            return;
        }
    }
    // Deterministic letter badge for web pages.
    let host = Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| "?".into());
    let letter = host
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| {
            title
                .chars()
                .find(|ch| ch.is_alphanumeric())
                .map(|ch| ch.to_uppercase().to_string())
                .unwrap_or_else(|| "•".into())
        });
    let palette: [(&str, &str); 6] = [
        ("#B56B84", "#E6B3C4"),
        ("#6F80A8", "#B9C5E2"),
        ("#8C6F9E", "#CDB9DA"),
        ("#A8815E", "#E0C3A8"),
        ("#5F8C86", "#B4D4CE"),
        ("#A56B62", "#E2B8B0"),
    ];
    let h = host
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (c1, c2) = palette[(h as usize) % palette.len()];
    let base = parse_color(c1);
    p.rect_filled(rect, cr, base);
    // Subtle highlight circle in the corner for depth.
    p.circle_filled(
        Pos2::new(
            rect.left() + rect.width() * 0.30,
            rect.top() + rect.height() * 0.26,
        ),
        rect.width() * 0.26,
        with_alpha(parse_color(c2), 170),
    );
    let g = make_galley(
        p.ctx(),
        &letter,
        rect.width() * 0.50,
        sans(700),
        Color32::from_rgb(0xFF, 0xFF, 0xFF),
        f32::INFINITY,
        1,
        Align::LEFT,
        0.0,
        None,
    );
    p.galley(
        Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5 - 0.5,
        ),
        g,
        Color32::WHITE,
    );
}

fn paint_spinner_arc(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    width: f32,
    color: Color32,
    time: f64,
) {
    let phase = (time * 2.7) as f32 % std::f32::consts::TAU;
    let steps = 22;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = phase + i as f32 / steps as f32 * 4.5;
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(width, color)));
}

fn paint_space_orb(p: &egui::Painter, center: Pos2, r: f32, color_hex: &str, name: &str) {
    let base = parse_color(color_hex);
    let light = mix(base, Color32::WHITE, 0.35);
    p.circle_filled(center, r, base);
    p.circle_filled(
        Pos2::new(center.x - r * 0.22, center.y - r * 0.24),
        r * 0.68,
        with_alpha(light, 150),
    );
    p.circle_filled(
        Pos2::new(center.x - r * 0.34, center.y - r * 0.36),
        r * 0.30,
        with_alpha(Color32::WHITE, 90),
    );
    let letter = name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| "•".into());
    let g = make_galley(
        p.ctx(),
        &letter,
        r * 0.86,
        sans(700),
        Color32::WHITE,
        f32::INFINITY,
        1,
        Align::LEFT,
        0.0,
        None,
    );
    p.galley(
        Pos2::new(
            center.x - g.size().x * 0.5,
            center.y - g.size().y * 0.5 - 0.5,
        ),
        g,
        Color32::WHITE,
    );
}

fn paint_brand_orb(p: &egui::Painter, center: Pos2, r: f32, theme: &ChromeTheme) {
    if theme.is_vintage() {
        // An antique astrolabe medallion: ink disc, brass rings, compass star
        // and a small vermilion centre.
        let dark_ink = if theme.dark {
            Color32::from_rgb(0x11, 0x1B, 0x18)
        } else {
            Color32::from_rgb(0xA4, 0x3A, 0x28)
        };
        paint_soft_glow(p, center, r * 2.2, theme.accent, 28.0);
        p.circle_filled(center, r * 1.04, dark_ink);
        p.circle_stroke(
            center,
            r,
            Stroke::new((r * 0.13).clamp(1.2, 2.0), theme.accent),
        );
        p.circle_stroke(
            center,
            r * 0.78,
            Stroke::new(0.8_f32, with_alpha(theme.text, 140)),
        );
        // Cardinal ticks.
        for i in 0..12 {
            let a = i as f32 * std::f32::consts::TAU / 12.0;
            let (sx, sy) = (a.cos(), a.sin());
            let inner = if i % 3 == 0 { 0.68 } else { 0.80 };
            p.line_segment(
                [
                    Pos2::new(center.x + r * inner * sx, center.y + r * inner * sy),
                    Pos2::new(center.x + r * 0.95 * sx, center.y + r * 0.95 * sy),
                ],
                Stroke::new(
                    if i % 3 == 0 { 1.1_f32 } else { 0.7_f32 },
                    with_alpha(theme.text, 200),
                ),
            );
        }
        // Four-point compass star.
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            let len = if i % 2 == 0 { 0.60 } else { 0.32 };
            p.line_segment(
                [
                    Pos2::new(center.x, center.y),
                    Pos2::new(center.x + r * len * a.cos(), center.y + r * len * a.sin()),
                ],
                Stroke::new(
                    if i % 2 == 0 { 1.2_f32 } else { 0.8_f32 },
                    with_alpha(theme.accent, 235),
                ),
            );
        }
        p.circle_filled(center, r * 0.16, theme.warm);
        return;
    }
    let glassy = theme.is_glass();
    if glassy {
        paint_soft_glow(
            p,
            center,
            r * 2.2,
            mix(theme.accent, Color32::WHITE, 0.25),
            if theme.dark { 70.0 } else { 54.0 },
        );
    }
    match theme.region {
        RegionStyle::Classic => {
            p.circle_filled(center, r, theme.accent);
            p.circle_filled(
                Pos2::new(center.x - r * 0.20, center.y - r * 0.22),
                r * 0.72,
                with_alpha(mix(theme.accent, Color32::WHITE, 0.35), 205),
            );
            p.circle_filled(
                Pos2::new(center.x + r * 0.26, center.y + r * 0.20),
                r * 0.56,
                with_alpha(theme.warm, 165),
            );
            p.circle_filled(
                Pos2::new(center.x - r * 0.30, center.y - r * 0.34),
                r * 0.30,
                with_alpha(mix(theme.accent_soft, Color32::WHITE, 0.5), 190),
            );
            paint_icon(
                p,
                Rect::from_center_size(center, Vec2::splat(r * 1.05)),
                "leaf",
                with_alpha(Color32::WHITE, 238),
            );
        }
        RegionStyle::Chinese => {
            // Cinnabar seal with a gilded inner rule and the character 雅.
            let side = r * 1.92;
            let seal = Rect::from_center_size(center, Vec2::splat(side));
            let cr = CornerRadius::same((r * 0.34).round().clamp(2.0, 12.0) as u8);
            p.rect_filled(seal, cr, theme.accent);
            p.rect_stroke(
                seal.shrink(2.0),
                CornerRadius::same((r * 0.25).round().clamp(1.0, 10.0) as u8),
                Stroke::new(1.0_f32, with_alpha(theme.warm, 200)),
                StrokeKind::Inside,
            );
            let g = make_galley(
                p.ctx(),
                "雅",
                r * 1.14,
                sans(700),
                theme.on_accent,
                f32::INFINITY,
                1,
                Align::LEFT,
                0.0,
                None,
            );
            p.galley(
                Pos2::new(
                    center.x - g.size().x * 0.5,
                    center.y - g.size().y * 0.5 - 0.5,
                ),
                g,
                theme.on_accent,
            );
            if glassy {
                p.rect_filled(
                    Rect::from_min_size(seal.min, Vec2::new(side, side * 0.42)),
                    CornerRadius {
                        nw: cr.nw,
                        ne: cr.ne,
                        sw: 0,
                        se: 0,
                    },
                    with_alpha(Color32::WHITE, 26),
                );
            }
        }
        RegionStyle::Japanese => {
            // Indigo hanko with 和 and a small sakura dot.
            p.circle_filled(center, r, theme.accent);
            p.circle_stroke(
                center,
                r - 1.5,
                Stroke::new(1.2_f32, with_alpha(theme.highlight, 150)),
            );
            let g = make_galley(
                p.ctx(),
                "和",
                r * 1.14,
                sans(700),
                theme.on_accent,
                f32::INFINITY,
                1,
                Align::LEFT,
                0.0,
                None,
            );
            p.galley(
                Pos2::new(
                    center.x - g.size().x * 0.5,
                    center.y - g.size().y * 0.5 - 0.5,
                ),
                g,
                theme.on_accent,
            );
            p.circle_filled(
                Pos2::new(center.x + r * 0.62, center.y - r * 0.68),
                r * 0.30,
                theme.warm,
            );
            if glassy {
                p.circle_filled(
                    Pos2::new(center.x - r * 0.32, center.y - r * 0.38),
                    r * 0.30,
                    with_alpha(Color32::WHITE, 60),
                );
            }
        }
        RegionStyle::British => {
            // Racing-green crest: brass double ring and a small crown.
            p.circle_filled(center, r, theme.accent);
            p.circle_stroke(center, r - 0.8, Stroke::new(1.6_f32, theme.warm));
            p.circle_stroke(
                center,
                r - 3.4,
                Stroke::new(0.9_f32, with_alpha(theme.warm, 150)),
            );
            let s = r / 12.0;
            let crown_col = if glassy {
                Color32::from_rgb(0xFF, 0xFB, 0xEF)
            } else {
                theme.on_accent
            };
            let pts = vec![
                Pos2::new(center.x - 6.2 * s, center.y + 3.8 * s),
                Pos2::new(center.x - 6.2 * s, center.y - 3.0 * s),
                Pos2::new(center.x - 2.5 * s, center.y + 0.2 * s),
                Pos2::new(center.x, center.y - 4.6 * s),
                Pos2::new(center.x + 2.5 * s, center.y + 0.2 * s),
                Pos2::new(center.x + 6.2 * s, center.y - 3.0 * s),
                Pos2::new(center.x + 6.2 * s, center.y + 3.8 * s),
                Pos2::new(center.x - 6.2 * s, center.y + 3.8 * s),
            ];
            p.add(Shape::line(pts, Stroke::new(1.45_f32 * s, crown_col)));
            for (dx, dy) in [(-6.2_f32, -3.6_f32), (0.0, -5.2), (6.2, -3.6)] {
                p.circle_filled(
                    Pos2::new(center.x + dx * s, center.y + dy * s),
                    1.1 * s,
                    theme.warm,
                );
            }
            p.line_segment(
                [
                    Pos2::new(center.x - 6.2 * s, center.y - 0.4 * s),
                    Pos2::new(center.x + 6.2 * s, center.y - 0.4 * s),
                ],
                Stroke::new(1.0_f32 * s, with_alpha(theme.warm, 210)),
            );
            if glassy {
                p.circle_filled(
                    Pos2::new(center.x - r * 0.34, center.y - r * 0.38),
                    r * 0.28,
                    with_alpha(Color32::WHITE, 42),
                );
            }
        }
    }
    if glassy {
        paint_glass_rim(
            p,
            Rect::from_center_size(center, Vec2::splat(r * 2.05)),
            r,
            theme,
            0.55,
        );
    }
}

fn paint_canvas_backdrop(p: &egui::Painter, full: Rect, theme: &ChromeTheme, ambient: &Ambient) {
    let dark = theme.dark;
    p.rect_filled(full, 0.0, theme.canvas);
    match theme.style {
        UiStyle::Vintage => {
            paint_linear_gradient(
                p,
                full,
                &[theme.canvas_top, theme.canvas, theme.canvas_bottom],
                true,
            );
            // Warm brass lamp-light in the upper right, a cool verdigris
            // counter-light low on the left, and a soft vignette.
            paint_soft_blob(
                p,
                Pos2::new(full.right() - 60.0, full.top() + 30.0),
                440.0,
                theme.glow_a,
                if dark { 42.0 } else { 46.0 },
            );
            paint_soft_blob(
                p,
                Pos2::new(full.left() + 260.0, full.bottom() + 40.0),
                430.0,
                theme.glow_c,
                if dark { 42.0 } else { 56.0 },
            );
            paint_soft_glow(
                p,
                Pos2::new(full.center().x, full.top() + 40.0),
                320.0,
                theme.glow_b,
                if dark { 28.0 } else { 20.0 },
            );
            // A faint celestial chart grid and stars on the dark desk.
            let chart_c = Pos2::new(full.right() - 190.0, full.top() + 150.0);
            let brass = with_alpha(theme.highlight, if dark { 44 } else { 36 });
            for (rr, sw) in [(250.0_f32, 1.0_f32), (198.0, 0.8), (130.0, 0.8)] {
                p.circle_stroke(chart_c, rr, Stroke::new(sw, brass));
            }
            for i in 0..24 {
                let a = i as f32 * std::f32::consts::TAU / 24.0;
                p.line_segment(
                    [
                        Pos2::new(chart_c.x + 198.0 * a.cos(), chart_c.y + 198.0 * a.sin()),
                        Pos2::new(chart_c.x + 250.0 * a.cos(), chart_c.y + 250.0 * a.sin()),
                    ],
                    Stroke::new(
                        0.8_f32,
                        with_alpha(theme.highlight, if dark { 34 } else { 28 }),
                    ),
                );
            }
            for i in 0..16 {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                p.line_segment(
                    [
                        Pos2::new(chart_c.x, chart_c.y),
                        Pos2::new(
                            chart_c.x + (if i % 4 == 0 { 116.0 } else { 132.0 }) * a.cos(),
                            chart_c.y + (if i % 4 == 0 { 116.0 } else { 132.0 }) * a.sin(),
                        ),
                    ],
                    Stroke::new(0.7_f32, brass),
                );
            }
            // Deterministic dust / stars on the backdrop.
            let mut h = 0xA11C_E5EDu32;
            for i in 0..46u32 {
                h ^= h << 13;
                h ^= h >> 17;
                h ^= h << 5;
                let x = full.left() + ((h & 0xFFFF) as f32 / 65535.0) * full.width();
                h = h.wrapping_mul(0x9E37_79B1).wrapping_add(i);
                let y = full.top() + ((h >> 7 & 0xFFFF) as f32 / 65535.0) * full.height();
                let rr = 0.6 + ((h >> 20) % 4) as f32 * 0.32;
                let a = if dark { 46 } else { 34 } + ((h >> 3) % 34) as u8;
                p.circle_filled(Pos2::new(x, y), rr, with_alpha(theme.highlight, a));
            }
            paint_paper_grain(p, full, true, 0.45);
        }
        UiStyle::Material => {
            // Clean paper: just a gentle tonal wash, so regional ornaments and
            // page content carry the character instead of decorative blobs.
            paint_linear_gradient(
                p,
                full,
                &[theme.canvas_top, theme.canvas, theme.canvas_bottom],
                true,
            );
        }
        UiStyle::Glass => {
            paint_linear_gradient(
                p,
                full,
                &[theme.canvas_top, theme.canvas, theme.canvas_bottom],
                true,
            );
            let base_a = if dark { 80.0 } else { 98.0 };
            let specs = [
                (
                    Pos2::new(full.right() - 40.0, full.top() + 20.0),
                    430.0,
                    theme.glow_a,
                    1.0,
                ),
                (
                    Pos2::new(full.left() + 250.0, full.bottom() + 30.0),
                    440.0,
                    theme.glow_b,
                    0.9,
                ),
                (
                    Pos2::new(full.left() + 70.0, full.top() + 140.0),
                    350.0,
                    theme.glow_c,
                    1.0,
                ),
                (
                    Pos2::new(full.right() - 180.0, full.bottom() - 20.0),
                    350.0,
                    theme.glow_a,
                    0.7,
                ),
                (
                    Pos2::new(full.left() + 480.0, full.top() + 200.0),
                    280.0,
                    theme.glow_b,
                    0.45,
                ),
            ];
            for (center, rad, color, k) in specs {
                paint_soft_blob(p, center, rad, color, base_a * k);
            }
            paint_soft_glow(
                p,
                Pos2::new(full.left() + 560.0, full.top() + 20.0),
                260.0,
                Color32::WHITE,
                if dark { 10.0 } else { 30.0 },
            );
        }
    }
    ambient.paint_canvas(p, full, theme);
}

fn paint_soft_blob(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    base_alpha: f32,
) {
    paint_soft_glow(painter, center, radius, color, base_alpha);
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

/// Bridges the renderer's host contract to the browser engine for one tab.
struct PageHost<'a> {
    browser: &'a mut Browser,
    tab_id: u64,
}

impl AuiHost for PageHost<'_> {
    fn lookup_image(&mut self, src: &str) -> ImageInfo {
        let handle = self.browser.image_for(self.tab_id, src);
        match handle.entry {
            ImageEntry::Loaded(img) => ImageInfo {
                key: handle.key,
                width: Some(img.width),
                height: Some(img.height),
            },
            ImageEntry::Loading | ImageEntry::Failed(_) => ImageInfo {
                key: handle.key,
                width: None,
                height: None,
            },
        }
    }

    fn image_state(&mut self, key: &str) -> HostImage {
        match self.browser.image_entry(key) {
            Some(ImageEntry::Loaded(img)) => HostImage::Loaded(Arc::new(RenderImage {
                width: img.width,
                height: img.height,
                rgba: img.rgba.clone(),
            })),
            Some(ImageEntry::Failed(message)) => HostImage::Failed(message),
            Some(ImageEntry::Loading) | None => HostImage::Loading,
        }
    }

    fn invoke_callback(
        &mut self,
        widget_id: u64,
        prop: &str,
        args: &[CallbackArg],
        gesture: bool,
    ) -> bool {
        self.browser
            .invoke_callback_by_id(self.tab_id, widget_id, prop, args, gesture)
    }

    fn activate_link(&mut self, href: &str, new_tab: bool) -> bool {
        self.browser.activate_link(self.tab_id, href, new_tab)
    }
}

pub struct AuraApp {
    browser: Browser,
    theme: ChromeTheme,
    ambient: Ambient,
    page_cache: Option<PageCache>,
    page_state: PageState,
    sidebar_scroll: f32,
    space_popup_open: bool,
    space_card_rect: Rect,
    popup_rect: Rect,
    // address bar state
    addr_text: String,
    addr_editing: bool,
    addr_focus_request: bool,
    addr_select_all: bool,
    addr_synced_tab: u64,
    addr_synced_url: String,
    addr_pill_rect: Rect,
    addr_dropdown_rect: Rect,
    // regions from the last frame
    last_main_rect: Rect,
    last_content_rect: Rect,
    last_full_rect: Rect,
    last_window_title: String,
    /// Skip rebuilding the page layout for one frame after an egui theme
    /// switch: egui settles its font/theme state at the frame boundary, and
    /// galleys laid out in the switch frame would keep stale glyph atlases.
    suppress_page_build: bool,
    // quick switcher (Ctrl+P)
    switcher_open: bool,
    switcher_query: String,
    switcher_selected: usize,
    switcher_focus_request: bool,
    switcher_last_query: String,
    // address suggestion keyboard selection
    addr_sugg_selected: Option<usize>,
    addr_sugg_query: String,
    // keyboard shortcut sheet (Ctrl+/ or F1)
    shortcuts_open: bool,
    shortcuts_ignore_click: bool,
    // window / session chrome
    private: bool,
    fullscreen: bool,
    // find in page (Ctrl+F)
    find_open: bool,
    find_query: String,
    find_select_all: bool,
    find_focus_request: bool,
    find_last_query: String,
    find_matches: Vec<u64>,
    find_current: usize,
    find_pending_scroll: bool,
    find_synced_tab: u64,
    find_synced_url: String,
    find_synced_epoch: u64,
    find_synced_ready: bool,
}

impl AuraApp {
    pub fn new(cc: &eframe::CreationContext<'_>, browser: Browser, private: bool) -> Self {
        let ctx = &cc.egui_ctx;
        install_fonts(ctx);
        let dark = browser.settings.theme == "dark";
        let style = UiStyle::parse(&browser.settings.ui_style);
        let region = RegionStyle::parse(&browser.settings.region);
        let theme = ChromeTheme::new_styled(&browser.theme_tokens(), dark, style, region);
        apply_style(ctx, &theme);
        let ambient = Ambient::new(browser.settings.ambient, &browser.settings.weather, 0.0);
        let mut app = AuraApp {
            browser,
            theme,
            ambient,
            page_cache: None,
            page_state: PageState::default(),
            sidebar_scroll: 0.0,
            space_popup_open: false,
            space_card_rect: Rect::NOTHING,
            popup_rect: Rect::NOTHING,
            addr_text: String::new(),
            addr_editing: false,
            addr_focus_request: false,
            addr_select_all: false,
            addr_synced_tab: u64::MAX,
            addr_synced_url: String::new(),
            addr_pill_rect: Rect::NOTHING,
            addr_dropdown_rect: Rect::NOTHING,
            last_main_rect: Rect::NOTHING,
            last_content_rect: Rect::NOTHING,
            last_full_rect: Rect::NOTHING,
            last_window_title: String::new(),
            suppress_page_build: false,
            switcher_open: false,
            switcher_query: String::new(),
            switcher_selected: 0,
            switcher_focus_request: false,
            switcher_last_query: String::new(),
            addr_sugg_selected: None,
            addr_sugg_query: String::new(),
            shortcuts_open: false,
            shortcuts_ignore_click: false,
            private,
            fullscreen: false,
            find_open: false,
            find_query: String::new(),
            find_select_all: false,
            find_focus_request: false,
            find_last_query: String::new(),
            find_matches: Vec::new(),
            find_current: 0,
            find_pending_scroll: false,
            find_synced_tab: u64::MAX,
            find_synced_url: String::new(),
            find_synced_epoch: u64::MAX,
            find_synced_ready: false,
        };
        app.sync_address_state(ctx);
        app
    }

    fn update_window_title(&mut self, ctx: &Context) {
        let tab = self.browser.active();
        let app_name = if self.private {
            "Aura (Private)"
        } else {
            "Aura"
        };
        let desired = if tab.title.is_empty() {
            app_name.to_string()
        } else {
            format!("{} — {}", tab.title, app_name)
        };
        if desired != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired.clone()));
            self.last_window_title = desired;
        }
    }

    fn request_repaints(&self, ctx: &Context) {
        let mut soon = false;
        if self.browser.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(33));
            soon = true;
        }
        if let Some(due) = self.browser.next_timer_due() {
            let now = Instant::now();
            if due <= now {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
        if self.browser.has_pending_images()
            || self.browser.images_version()
                != self
                    .page_cache
                    .as_ref()
                    .map(|c| c.images_version)
                    .unwrap_or(0)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
            soon = true;
        }
        if !self.browser.toasts().is_empty() {
            ctx.request_repaint_after(Duration::from_millis(50));
            soon = true;
        }
        if self.browser.active().status == TabStatus::Loading {
            ctx.request_repaint_after(Duration::from_millis(33));
            soon = true;
        }
        if self
            .page_cache
            .as_ref()
            .map(|c| c.layout.animated)
            .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(33));
            soon = true;
        }
        if let Some(delay) = self.ambient.repaint_after() {
            ctx.request_repaint_after(delay);
            soon = true;
        }
        if let Some(delay) = self.browser.save_due_in() {
            ctx.request_repaint_after(delay);
            soon = true;
        }
        if self.find_pending_scroll || self.find_focus_request {
            ctx.request_repaint();
            soon = true;
        }
        let _ = soon;
    }

    // -- address bar state ------------------------------------------------

    fn sync_address_state(&mut self, ctx: &Context) {
        let (tab_id, tab_url) = {
            let tab = self.browser.active();
            (tab.id, tab.url.clone())
        };
        if self.addr_synced_tab != tab_id {
            ctx.memory_mut(|m| m.stop_text_input());
            if self.addr_editing {
                self.cancel_address_edit(ctx);
            }
            self.addr_text = tab_url.clone();
            self.addr_synced_tab = tab_id;
            self.addr_synced_url = tab_url;
            return;
        }
        if !self.addr_editing && (self.addr_synced_url != tab_url || self.addr_text != tab_url) {
            self.addr_text = tab_url.clone();
            self.addr_synced_url = tab_url;
        }
    }

    fn begin_address_edit(&mut self) {
        let tab = self.browser.active();
        self.addr_text = tab.url.clone();
        self.addr_editing = true;
        self.addr_focus_request = true;
        self.addr_select_all = true;
        self.addr_sugg_selected = None;
        self.addr_sugg_query.clear();
        self.space_popup_open = false;
    }

    fn cancel_address_edit(&mut self, ctx: &Context) {
        self.addr_editing = false;
        self.addr_focus_request = false;
        self.addr_select_all = false;
        self.addr_sugg_selected = None;
        self.addr_sugg_query.clear();
        let tab = self.browser.active();
        self.addr_text = tab.url.clone();
        self.addr_synced_tab = tab.id;
        self.addr_synced_url = tab.url.clone();
        ctx.memory_mut(|m| {
            m.surrender_focus(addr_id());
            m.stop_text_input();
        });
    }

    fn submit_address_text(&mut self, ctx: &Context, input: &str) {
        let text = input.trim().to_string();
        if text.is_empty() {
            self.cancel_address_edit(ctx);
            return;
        }
        self.addr_editing = false;
        self.addr_focus_request = false;
        self.addr_select_all = false;
        self.addr_sugg_selected = None;
        self.addr_sugg_query.clear();
        ctx.memory_mut(|m| {
            m.surrender_focus(addr_id());
            m.stop_text_input();
        });
        let tab = self.browser.active_tab;
        self.space_popup_open = false;
        self.browser.navigate_input(tab, &text);
        let active = self.browser.active();
        self.addr_text = active.url.clone();
        self.addr_synced_tab = active.id;
        self.addr_synced_url = active.url.clone();
        self.page_cache = None;
    }

    fn compute_suggestions(&self, q: &str) -> Vec<Suggestion> {
        let ql = q.to_lowercase();
        let mut out = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for b in &self.browser.bookmarks {
            if b.title.to_lowercase().contains(&ql) || b.url.to_lowercase().contains(&ql) {
                if seen.insert(b.url.clone()) {
                    out.push(Suggestion {
                        title: b.title.clone(),
                        detail: b.url.clone(),
                        url: b.url.clone(),
                        kind: SuggKind::Bookmark,
                    });
                }
            }
            if out.len() >= 6 {
                break;
            }
        }
        for h in &self.browser.history {
            if out.len() >= 6 {
                break;
            }
            if h.title.to_lowercase().contains(&ql) || h.url.to_lowercase().contains(&ql) {
                if seen.insert(h.url.clone()) {
                    out.push(Suggestion {
                        title: h.title.clone(),
                        detail: h.url.clone(),
                        url: h.url.clone(),
                        kind: SuggKind::History,
                    });
                }
            }
        }
        if out.is_empty() {
            let (title, kind) = match resolve_user_input(q) {
                InputTarget::Search(_) => (format!("Search for “{}”", q), SuggKind::Search),
                _ => (format!("Open “{}”", q), SuggKind::Open),
            };
            out.push(Suggestion {
                title,
                detail: "Press Enter".into(),
                url: q.to_string(),
                kind,
            });
        }
        out
    }

    // -- shortcuts --------------------------------------------------------

    fn open_shortcuts(&mut self, ctx: &Context) {
        self.cancel_address_edit(ctx);
        self.space_popup_open = false;
        self.shortcuts_open = true;
        self.shortcuts_ignore_click = true;
        ctx.memory_mut(|m| m.stop_text_input());
    }

    fn open_find(&mut self, ctx: &Context) {
        self.cancel_address_edit(ctx);
        self.space_popup_open = false;
        if self.switcher_open {
            self.close_switcher(ctx);
        }
        if self.find_open {
            self.find_focus_request = true;
            self.find_select_all = true;
            return;
        }
        self.find_open = true;
        self.find_query.clear();
        self.find_last_query = "\u{0}".to_string();
        self.find_matches.clear();
        self.find_current = 0;
        self.find_pending_scroll = false;
        self.find_select_all = false;
        self.find_focus_request = true;
        self.find_synced_tab = self.browser.active_tab;
        self.find_synced_url = self.browser.active().url.clone();
        self.find_synced_epoch = u64::MAX;
        self.find_synced_ready = false;
        self.page_state.find_matches.clear();
        self.page_state.find_current = None;
        ctx.memory_mut(|m| m.stop_text_input());
    }

    fn close_find(&mut self, ctx: &Context) {
        if !self.find_open
            && self.find_matches.is_empty()
            && self.page_state.find_matches.is_empty()
        {
            return;
        }
        self.find_open = false;
        self.find_query.clear();
        self.find_last_query.clear();
        self.find_matches.clear();
        self.find_current = 0;
        self.find_pending_scroll = false;
        self.find_select_all = false;
        self.find_focus_request = false;
        self.find_synced_tab = u64::MAX;
        self.find_synced_url.clear();
        self.find_synced_epoch = u64::MAX;
        self.find_synced_ready = false;
        self.page_state.find_matches.clear();
        self.page_state.find_current = None;
        ctx.memory_mut(|m| {
            m.surrender_focus(find_id());
            m.stop_text_input();
        });
    }

    fn step_find(&mut self, ctx: &Context, delta: isize) {
        let n = self.find_matches.len();
        if n == 0 {
            return;
        }
        let cur = self.find_current.min(n - 1) as isize;
        let next = (cur + delta).rem_euclid(n as isize) as usize;
        self.find_current = next;
        self.page_state.find_current = self.find_matches.get(next).copied();
        self.find_pending_scroll = true;
        ctx.request_repaint();
    }

    fn sync_find(&mut self, ctx: &Context) {
        if !self.find_open {
            return;
        }
        let tab_id = self.browser.active_tab;
        let url = self.browser.active().url.clone();
        if tab_id != self.find_synced_tab || url != self.find_synced_url {
            self.close_find(ctx);
            return;
        }
        let ready = self.browser.active().status == TabStatus::Ready;
        let epoch = if ready {
            self.browser.tree_epoch(tab_id)
        } else {
            0
        };
        let query = self.find_query.trim().to_lowercase();
        if query == self.find_last_query
            && epoch == self.find_synced_epoch
            && ready == self.find_synced_ready
        {
            return;
        }
        let query_changed = query != self.find_last_query;
        self.find_last_query = query.clone();
        self.find_synced_epoch = epoch;
        self.find_synced_ready = ready;
        let old_current_id = self.find_matches.get(self.find_current).copied();
        let matches: Vec<u64> = if ready && !query.is_empty() {
            self.browser
                .tree(tab_id)
                .map(|tree| find_widgets(tree, &query))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let new_current = if matches.is_empty() {
            0
        } else {
            old_current_id
                .and_then(|id| matches.iter().position(|m| *m == id))
                .unwrap_or(0)
        };
        self.find_matches = matches;
        self.find_current = new_current;
        let current_id = self.find_matches.get(self.find_current).copied();
        self.page_state.find_matches = self.find_matches.iter().copied().collect();
        self.page_state.find_current = current_id;
        if current_id.is_some() && (query_changed || old_current_id != current_id) {
            self.find_pending_scroll = true;
            ctx.request_repaint();
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (cmd, alt, shift) =
            ctx.input(|i| (i.modifiers.command, i.modifiers.alt, i.modifiers.shift));
        let pressed = |key: Key| ctx.input(|i| i.key_pressed(key));
        let cmdk = |key: Key| cmd && !alt && pressed(key);
        if self.shortcuts_open {
            if pressed(Key::Escape) || pressed(Key::F1) || (cmd && !alt && pressed(Key::Slash)) {
                self.shortcuts_open = false;
            }
            return;
        }
        if self.switcher_open {
            if pressed(Key::Escape) || (cmd && !alt && !shift && pressed(Key::P)) {
                self.close_switcher(ctx);
            }
            return;
        }
        if (cmd && !alt && pressed(Key::Slash)) || pressed(Key::F1) {
            self.open_shortcuts(ctx);
            return;
        }
        if cmd && !alt && !shift && pressed(Key::P) {
            self.open_switcher(ctx);
            return;
        }
        if cmd && !alt && !shift && pressed(Key::F) {
            self.open_find(ctx);
            return;
        }
        if pressed(Key::F11) && !cmd && !alt && !shift {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            return;
        }
        // Address suggestions: Up/Down move the highlight, Enter opens it.
        if self.addr_editing {
            let q = self.addr_text.trim().to_string();
            if q != self.addr_sugg_query {
                self.addr_sugg_query = q.clone();
                self.addr_sugg_selected = None;
            }
            if !q.is_empty() && !cmd && !alt && !shift {
                let items = self.compute_suggestions(&q);
                let len = items.len();
                if len > 0 {
                    if pressed(Key::ArrowDown) {
                        self.addr_sugg_selected = Some(match self.addr_sugg_selected {
                            Some(i) => (i + 1) % len,
                            None => 0,
                        });
                        ctx.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
                        });
                        return;
                    }
                    if pressed(Key::ArrowUp) {
                        self.addr_sugg_selected = Some(match self.addr_sugg_selected {
                            Some(i) => (i + len - 1) % len,
                            None => len - 1,
                        });
                        ctx.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
                        });
                        return;
                    }
                    if pressed(Key::Enter) {
                        if let Some(i) = self.addr_sugg_selected {
                            if let Some(item) = items.get(i) {
                                let url = item.url.clone();
                                self.submit_address_text(ctx, &url);
                                return;
                            }
                        }
                    }
                }
            }
        }
        if cmd && shift && !alt && pressed(Key::T) {
            self.cancel_address_edit(ctx);
            ctx.memory_mut(|m| m.stop_text_input());
            if self.browser.reopen_closed_tab().is_some() {
                self.page_cache = None;
            } else {
                self.browser.push_toast("No recently closed tabs to reopen");
            }
            return;
        }
        if cmdk(Key::L) || cmdk(Key::K) {
            self.begin_address_edit();
            // If already editing, just select everything again.
            if self.addr_editing {
                self.addr_select_all = true;
                self.addr_focus_request = true;
            }
        }
        if cmd && !shift && !alt && pressed(Key::T) {
            self.cancel_address_edit(ctx);
            ctx.memory_mut(|m| m.stop_text_input());
            self.browser.new_tab();
            self.page_cache = None;
        }
        if cmdk(Key::W) {
            let id = self.browser.active_tab;
            self.cancel_address_edit(ctx);
            self.browser.close_tab(id);
            self.page_cache = None;
        }
        if cmdk(Key::R) || pressed(Key::F5) {
            let id = self.browser.active_tab;
            self.cancel_address_edit(ctx);
            ctx.memory_mut(|m| m.stop_text_input());
            self.browser.reload(id);
        }
        if cmdk(Key::D) {
            self.browser.toggle_bookmark_active();
        }
        if cmdk(Key::B) {
            self.browser.toggle_sidebar_collapsed();
        }
        if alt && pressed(Key::ArrowLeft) && !cmd {
            let id = self.browser.active_tab;
            self.cancel_address_edit(ctx);
            ctx.memory_mut(|m| m.stop_text_input());
            self.browser.go_back(id);
        }
        if alt && pressed(Key::ArrowRight) && !cmd {
            let id = self.browser.active_tab;
            self.cancel_address_edit(ctx);
            ctx.memory_mut(|m| m.stop_text_input());
            self.browser.go_forward(id);
        }
        // Ctrl+Tab / Ctrl+Shift+Tab cycle tabs in the active space.
        if cmd && pressed(Key::Tab) {
            let active = self.browser.active_space;
            let ids: Vec<u64> = self
                .browser
                .tabs_in_space(active)
                .iter()
                .map(|t| t.id)
                .collect();
            if ids.len() > 1 {
                if let Some(pos) = ids.iter().position(|id| *id == self.browser.active_tab) {
                    let next = if shift {
                        (pos + ids.len() - 1) % ids.len()
                    } else {
                        (pos + 1) % ids.len()
                    };
                    self.cancel_address_edit(ctx);
                    self.browser.activate_tab(ids[next]);
                    self.page_cache = None;
                }
            }
        }
        // Ctrl/Cmd+1..9 jump to tab N in the active space.
        let digit_keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        if cmd && !alt && !shift {
            for (i, key) in digit_keys.iter().enumerate() {
                if pressed(*key) {
                    let active = self.browser.active_space;
                    let ids: Vec<u64> = self
                        .browser
                        .tabs_in_space(active)
                        .iter()
                        .map(|t| t.id)
                        .collect();
                    if let Some(id) = ids.get(i) {
                        self.cancel_address_edit(ctx);
                        self.browser.activate_tab(*id);
                        self.page_cache = None;
                    }
                }
            }
        }
        if pressed(Key::Escape) {
            if self.space_popup_open {
                self.space_popup_open = false;
            } else if self.addr_editing {
                self.cancel_address_edit(ctx);
            } else if self.find_open {
                self.close_find(ctx);
            }
        }
    }

    fn open_internal(&mut self, ctx: &Context, url: &str) {
        self.cancel_address_edit(ctx);
        let tab = self.browser.active();
        let tid = tab.id;
        let on_newtab = is_newtab_url(&tab.url) || tab.status == TabStatus::Empty;
        if on_newtab {
            self.browser.navigate_input(tid, url);
        } else if let Some(id) = self.browser.new_tab() {
            self.browser.navigate_input(id, url);
        }
        self.space_popup_open = false;
        self.page_cache = None;
    }

    // -- sidebar ----------------------------------------------------------

    fn draw_sidebar(&mut self, ui: &mut Ui, full: Rect) {
        let collapsed = self.browser.settings.sidebar_collapsed;
        let w = if collapsed { RAIL_W } else { SIDEBAR_W };
        let full_rect = Rect::from_min_size(full.min, Vec2::new(w, full.height()));
        let p = ui.painter().clone();
        let base_theme = self.theme.clone();
        let theme = sidebar_theme(&base_theme);
        let glass = theme.is_glass();
        let vintage = theme.is_vintage();
        let (rect, panel_radius) = if vintage {
            let inset = if collapsed { 6.0 } else { 10.0 };
            (full_rect.shrink2(Vec2::new(inset, 10.0)), 9.0)
        } else if glass {
            let inset = if collapsed { 8.0 } else { 10.0 };
            (full_rect.shrink2(Vec2::new(inset, 10.0)), 26.0)
        } else {
            (full_rect, 0.0)
        };
        if vintage {
            // A floating ink-green ledger panel on the archive desk.
            style_shadow(&p, rect, panel_radius, 1.0, &theme);
            paint_rounded_gradient(
                &p,
                rect,
                panel_radius,
                theme.sidebar_top,
                theme.sidebar_bottom,
            );
            let cr = CornerRadius::same(panel_radius as u8);
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(1.15_f32, mix(theme.accent, theme.border, 0.42)),
                StrokeKind::Inside,
            );
            paint_archive_frame(&p, rect, panel_radius, &theme, 1.05);
            let clip = p.clip_rect().intersect(rect);
            let cp = p.with_clip_rect(clip);
            paint_paper_grain(&cp, rect.shrink(7.0), true, 0.55);
            paint_watermark(&cp, rect, &theme, 0.45);
        } else if glass {
            style_shadow(&p, rect, panel_radius, 0.85, &theme);
            paint_rounded_gradient(
                &p,
                rect,
                panel_radius,
                theme.sidebar_top,
                theme.sidebar_bottom,
            );
            let cr = CornerRadius::same(panel_radius as u8);
            p.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, with_alpha(theme.highlight, 190)),
                StrokeKind::Inside,
            );
            paint_glass_rim(&p, rect, panel_radius, &theme, 0.85);
        } else {
            // Material navigation drawer: flat tonal fill, quiet shapes.
            let sp = p.with_clip_rect(full_rect);
            paint_linear_gradient(
                &sp,
                full_rect,
                &[theme.sidebar_top, theme.sidebar_bottom],
                true,
            );
            p.line_segment(
                [
                    Pos2::new(full_rect.right() - 0.5, full.top()),
                    Pos2::new(full_rect.right() - 0.5, full.bottom()),
                ],
                Stroke::new(
                    1.0_f32,
                    with_alpha(theme.border, if theme.dark { 150 } else { 210 }),
                ),
            );
        }
        // Regional ornament (moon gate & clouds, sun & waves, tartan & rules)
        // sits quietly behind the sidebar controls.
        if !vintage && theme.region != RegionStyle::Classic {
            let wp = p.with_clip_rect(rect);
            paint_watermark(&wp, rect, &theme, 0.55);
        }
        self.ambient.paint_sidebar(&p, rect, &theme);
        if collapsed {
            self.draw_rail(ui, rect, &theme);
        } else {
            self.draw_full_sidebar(ui, rect, &theme);
        }
    }

    fn draw_full_sidebar(&mut self, ui: &mut Ui, rect: Rect, theme: &ChromeTheme) {
        let p = ui.painter().clone();
        let theme = theme.clone();
        let pad = 14.0;
        let x0 = rect.left() + pad;
        let x1 = rect.right() - pad;

        // Brand row.
        let top = rect.top() + 16.0;
        paint_brand_orb(
            &p,
            Pos2::new(x0 + 15.0, top + 17.0),
            if theme.is_vintage() { 13.0 } else { 11.5 },
            &theme,
        );
        let g = make_galley(
            ui.ctx(),
            "Aura",
            if theme.is_vintage() { 21.0 } else { 17.5 },
            brand_font(&theme),
            theme.text,
            200.0,
            1,
            Align::LEFT,
            if theme.is_vintage() {
                1.1
            } else if theme.is_material() {
                0.0
            } else {
                0.1
            },
            None,
        );
        let gw = g.size().x;
        p.galley(
            Pos2::new(x0 + 36.0, top + 17.0 - g.size().y * 0.5),
            g,
            theme.text,
        );
        let shortcuts_rect =
            Rect::from_min_size(Pos2::new(x1 - 66.0, top + 1.0), Vec2::splat(32.0));
        let header_limit = x1 - 70.0;
        if self.private {
            let bx = x0 + 36.0 + gw + 8.0;
            let pill = Rect::from_min_size(Pos2::new(bx, top + 17.0 - 10.0), Vec2::new(74.0, 20.0));
            if pill.right() < header_limit {
                let fill = if theme.is_glass() {
                    with_alpha(mix(theme.accent_soft, theme.accent, 0.16), 210)
                } else {
                    theme.accent_soft
                };
                p.rect_filled(pill, CornerRadius::same(10), fill);
                p.rect_stroke(
                    pill,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, with_alpha(theme.accent, 110)),
                    StrokeKind::Inside,
                );
                paint_icon(
                    &p,
                    Rect::from_center_size(
                        Pos2::new(pill.left() + 12.0, pill.center().y),
                        Vec2::splat(12.0),
                    ),
                    "eye-off",
                    theme.accent,
                );
                let pg = make_galley(
                    ui.ctx(),
                    "PRIVATE",
                    9.0,
                    sans(700),
                    with_alpha(theme.accent_ink, 230),
                    58.0,
                    1,
                    Align::LEFT,
                    0.65,
                    None,
                );
                p.galley(
                    Pos2::new(pill.left() + 22.0, pill.center().y - pg.size().y * 0.5),
                    pg,
                    theme.accent_ink,
                );
            }
        } else if theme.is_vintage() {
            let tg = make_galley(
                ui.ctx(),
                "ARCHIVE",
                8.6,
                caps_font(&theme, 700),
                with_alpha(theme.accent, 235),
                96.0,
                1,
                Align::LEFT,
                1.35,
                None,
            );
            let tx = x0 + 38.0 + gw + 7.0;
            if tx + 7.0 + tg.size().x < header_limit {
                let dc = Pos2::new(tx + 2.5, top + 19.5);
                p.add(Shape::convex_polygon(
                    vec![
                        Pos2::new(dc.x, dc.y - 3.0),
                        Pos2::new(dc.x + 3.0, dc.y),
                        Pos2::new(dc.x, dc.y + 3.0),
                        Pos2::new(dc.x - 3.0, dc.y),
                    ],
                    theme.warm,
                    Stroke::NONE,
                ));
                p.galley(
                    Pos2::new(tx + 8.0, top + 21.0 - tg.size().y * 0.5),
                    tg,
                    theme.accent,
                );
            }
        } else if let Some(tag) = region_tag(&theme) {
            let tg = make_galley(
                ui.ctx(),
                tag,
                9.6,
                sans(600),
                with_alpha(theme.accent, 215),
                90.0,
                1,
                Align::LEFT,
                0.4,
                None,
            );
            let tx = x0 + 36.0 + gw + 8.0;
            if tx + tg.size().x < header_limit {
                p.galley(
                    Pos2::new(tx, top + 20.0 - tg.size().y * 0.5),
                    tg,
                    theme.accent,
                );
            }
        }
        if chrome_icon_btn(
            ui,
            shortcuts_rect,
            Id::new("shortcuts-btn"),
            "keyboard",
            "Keyboard shortcuts  Ctrl+/",
            true,
            false,
            &theme,
            16.0,
        ) {
            self.open_shortcuts(ui.ctx());
        }
        let collapse_rect = Rect::from_min_size(Pos2::new(x1 - 32.0, top + 1.0), Vec2::splat(32.0));
        if chrome_icon_btn(
            ui,
            collapse_rect,
            Id::new("collapse-sidebar"),
            "sidebar",
            "Collapse sidebar  Ctrl+B",
            true,
            false,
            &theme,
            17.0,
        ) {
            self.browser.toggle_sidebar_collapsed();
            self.space_popup_open = false;
        }

        // Space switcher card.
        let space_rect = Rect::from_min_size(Pos2::new(x0, top + 48.0), Vec2::new(x1 - x0, 54.0));
        self.space_card_rect = space_rect;
        let space = self.browser.active_space().clone();
        let tab_count = self.browser.tabs_in_space(space.id).len();
        let space_resp = ui.interact(space_rect, Id::new("space-card"), Sense::click());
        let st = ui.ctx().animate_bool_with_time(
            Id::new("space-card-hv"),
            space_resp.hovered() || self.space_popup_open,
            0.1,
        );
        let vintage = theme.is_vintage();
        let space_r = if vintage {
            6.0
        } else if theme.is_glass() {
            18.0
        } else {
            16.0
        };
        let space_cr = CornerRadius::same(space_r as u8);
        style_shadow(
            &p,
            space_rect,
            space_r,
            if vintage { 0.8 } else { 0.55 },
            &theme,
        );
        let base_fill = if vintage {
            mix(theme.surface, theme.sky, 0.10)
        } else if theme.is_glass() {
            with_alpha(
                mix(theme.surface, theme.accent_soft, 0.30),
                if theme.dark { 196 } else { 192 },
            )
        } else {
            mix(theme.surface, theme.surface2, 0.15)
        };
        let fill = mix(
            base_fill,
            theme.accent_soft,
            if vintage {
                0.72 * st + 0.12
            } else if theme.is_glass() {
                0.22 * st
            } else {
                0.5 * st
            },
        );
        if vintage || theme.is_glass() {
            let top = with_alpha(
                mix(fill, Color32::WHITE, if theme.dark { 0.10 } else { 0.20 }),
                fill.a(),
            );
            paint_rounded_gradient(&p, space_rect, space_r, top, fill);
        } else {
            p.rect_filled(space_rect, space_cr, fill);
        }
        let space_border = if vintage {
            mix(with_alpha(theme.warm, 130), theme.accent, 0.35 + 0.3 * st)
        } else if theme.is_glass() {
            mix(with_alpha(theme.highlight, 170), theme.accent, 0.35 * st)
        } else {
            mix(with_alpha(theme.border, 220), theme.accent, 0.45 * st)
        };
        p.rect_stroke(
            space_rect,
            space_cr,
            Stroke::new(if vintage { 1.1_f32 } else { 1.0_f32 }, space_border),
            StrokeKind::Inside,
        );
        if vintage {
            p.rect_stroke(
                space_rect.shrink(3.0),
                CornerRadius::same(3),
                Stroke::new(0.8_f32, with_alpha(theme.warm, 58)),
                StrokeKind::Inside,
            );
        }
        if theme.is_glass() {
            paint_glass_rim(&p, space_rect, space_r, &theme, 0.65);
        }
        if vintage {
            // Brass medallion for the current space, with a vermilion gem.
            let oc = Pos2::new(space_rect.left() + 27.0, space_rect.center().y);
            p.circle_filled(oc, 14.0, mix(theme.surface2, theme.bg, 0.3));
            p.circle_stroke(oc, 14.0, Stroke::new(1.4_f32, theme.accent));
            p.circle_stroke(oc, 10.4, Stroke::new(0.8_f32, with_alpha(theme.text, 120)));
            let initial = space
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "A".into());
            let ig = make_galley(
                ui.ctx(),
                &initial,
                15.0,
                serif_for(&theme, 700, false),
                theme.text,
                f32::INFINITY,
                1,
                Align::LEFT,
                0.0,
                None,
            );
            p.galley(
                Pos2::new(oc.x - ig.size().x * 0.5, oc.y - ig.size().y * 0.5 - 0.5),
                ig,
                theme.text,
            );
            p.circle_filled(Pos2::new(oc.x + 11.0, oc.y + 10.0), 3.0, theme.warm);
        } else {
            paint_space_orb(
                &p,
                Pos2::new(space_rect.left() + 27.0, space_rect.center().y),
                14.0,
                space.color_hex(),
                &space.name,
            );
        }
        let name_g = truncate_galley(
            ui.ctx(),
            &space.name,
            if vintage { 16.5 } else { 14.5 },
            if vintage {
                serif_for(&theme, 600, false)
            } else {
                sans(600)
            },
            theme.text,
            space_rect.width() - 90.0,
        );
        let name_dy = if vintage { 18.0 } else { 17.0 };
        p.galley(
            Pos2::new(space_rect.left() + 50.0, space_rect.center().y - name_dy),
            name_g,
            theme.text,
        );
        let sub = if vintage {
            format!(
                "{} {} · ARCHIVE",
                tab_count,
                if tab_count == 1 { "TAB" } else { "TABS" }
            )
        } else {
            format!(
                "{} {}",
                tab_count,
                if tab_count == 1 { "tab" } else { "tabs" }
            )
        };
        let sub_g = make_galley(
            ui.ctx(),
            &sub,
            if vintage { 8.2 } else { 10.4 },
            if vintage {
                caps_font(&theme, 600)
            } else {
                sans(500)
            },
            with_alpha(if vintage { theme.accent } else { theme.muted }, 220),
            space_rect.width() - 90.0,
            1,
            Align::LEFT,
            if vintage { 0.85 } else { 0.2 },
            None,
        );
        p.galley(
            Pos2::new(
                space_rect.left() + 50.0,
                space_rect.center().y + if vintage { 2.0 } else { 4.0 },
            ),
            sub_g,
            theme.muted,
        );
        paint_icon(
            &p,
            Rect::from_center_size(
                Pos2::new(space_rect.right() - 22.0, space_rect.center().y),
                Vec2::splat(15.0),
            ),
            "chevron-down",
            theme.muted,
        );
        if space_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if space_resp.clicked() {
            self.space_popup_open = !self.space_popup_open;
        }

        // "Open tabs" label.
        let label_y = space_rect.bottom() + 18.0;
        let label_g = make_galley(
            ui.ctx(),
            if vintage { "OPEN TABS" } else { "Open tabs" },
            if vintage { 9.2 } else { 11.2 },
            if vintage {
                caps_font(&theme, 600)
            } else {
                sans(600)
            },
            with_alpha(if vintage { theme.accent } else { theme.muted }, 225),
            if vintage { 160.0 } else { 200.0 },
            1,
            Align::LEFT,
            if vintage { 1.1 } else { 0.2 },
            None,
        );
        let label_h = label_g.size().y;
        let label_w = label_g.size().x;
        p.galley(Pos2::new(x0 + 4.0, label_y), label_g, theme.muted);
        // Small brass rule next to the label.
        if vintage && x0 + 12.0 + label_w < x1 - 26.0 {
            p.line_segment(
                [
                    Pos2::new(x0 + 12.0 + label_w, label_y + label_h * 0.5),
                    Pos2::new(x1 - 22.0, label_y + label_h * 0.5),
                ],
                Stroke::new(0.8_f32, with_alpha(theme.muted, 80)),
            );
        }
        let count_g = make_galley(
            ui.ctx(),
            &format!("{tab_count}"),
            if vintage { 10.0 } else { 10.5 },
            if vintage { mono_font() } else { sans(600) },
            with_alpha(theme.muted, 190),
            60.0,
            1,
            Align::RIGHT,
            0.0,
            None,
        );
        p.galley(
            Pos2::new(x1 - 4.0 - count_g.size().x, label_y),
            count_g,
            theme.muted,
        );

        // Region map for the lower sidebar.
        let footer_h = 38.0;
        let footer_y = rect.bottom() - 14.0 - footer_h;
        let tabs_top = label_y + label_h + 8.0;

        let tabs: Vec<(u64, String, String, TabStatus)> = self
            .browser
            .tabs_in_space(self.browser.active_space)
            .iter()
            .map(|t| (t.id, t.title.clone(), t.url.clone(), t.status))
            .collect();
        let row_h = 40.0;
        let gap = 6.0;
        let content_h = if tabs.is_empty() {
            0.0
        } else {
            tabs.len() as f32 * row_h + (tabs.len() as f32 - 1.0) * gap
        };
        // The New Tab button sits right below the tab list, but never
        // overlaps the footer (the list scrolls when it grows).
        let newtab_y = (tabs_top + content_h + 4.0).min(footer_y - 10.0 - 38.0);
        let tabs_bottom = (newtab_y - 6.0).max(tabs_top + 10.0);
        let tabs_view = Rect::from_min_max(Pos2::new(x0, tabs_top), Pos2::new(x1, tabs_bottom));
        let max_scroll = (content_h - tabs_view.height()).max(0.0);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if let Some(pt) = pointer {
            if tabs_view.contains(pt) && max_scroll > 0.0 {
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                if wheel.abs() > 0.01 {
                    self.sidebar_scroll = (self.sidebar_scroll - wheel).clamp(0.0, max_scroll);
                }
            }
        }
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, max_scroll);
        let tp = p.with_clip_rect(tabs_view);
        for (i, (tid, title, url, status)) in tabs.iter().enumerate() {
            let y = tabs_top + i as f32 * (row_h + gap) - self.sidebar_scroll;
            let row = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, row_h));
            if row.bottom() < tabs_view.top() - 2.0 || row.top() > tabs_view.bottom() + 2.0 {
                continue;
            }
            let active = *tid == self.browser.active_tab;
            let row_id = Id::new(("tab-row", *tid));
            let close_id = Id::new(("tab-close", *tid));
            let close_rect = Rect::from_center_size(
                Pos2::new(row.right() - 20.0, row.center().y),
                Vec2::splat(26.0),
            );
            let close_hovered = pointer
                .map(|pt| close_rect.contains(pt) && tabs_view.contains(pt))
                .unwrap_or(false);
            let row_resp = ui.interact(row, row_id, Sense::click());
            let row_hovered = row_resp.hovered()
                && tabs_view
                    .contains(pointer.unwrap_or(Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY)));
            let ht =
                ui.ctx()
                    .animate_bool_with_time(row_id.with("hv"), row_hovered && !active, 0.1);
            // Background: Material pill indicator, floating glass capsule,
            // or regional accents (cinnabar/indigo marker, tartan double rule).
            let row_r: f32 = if theme.is_vintage() {
                5.0
            } else if theme.is_glass() {
                16.0
            } else {
                20.0
            };
            let row_cr = CornerRadius::same(row_r as u8);
            if active {
                if theme.is_vintage() {
                    tp.rect_filled(row, row_cr, theme.tab_active);
                    tp.rect_stroke(
                        row,
                        row_cr,
                        Stroke::new(1.0_f32, with_alpha(theme.accent, 150)),
                        StrokeKind::Inside,
                    );
                    tp.rect_stroke(
                        row.shrink(2.4),
                        CornerRadius::same(3),
                        Stroke::new(0.7_f32, with_alpha(theme.accent, 54)),
                        StrokeKind::Inside,
                    );
                    tp.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(row.left() + 3.0, row.center().y - 9.0),
                            Vec2::new(2.6, 18.0),
                        ),
                        CornerRadius::same(1),
                        theme.warm,
                    );
                } else {
                    tp.rect_filled(row, row_cr, theme.tab_active);
                    match theme.region {
                        RegionStyle::Chinese => {
                            tp.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(row.left() + 3.0, row.center().y - 9.0),
                                    Vec2::new(3.0, 18.0),
                                ),
                                CornerRadius::same(2),
                                theme.accent,
                            );
                            tp.rect_stroke(
                                row,
                                row_cr,
                                Stroke::new(1.0_f32, with_alpha(theme.warm, 115)),
                                StrokeKind::Inside,
                            );
                        }
                        RegionStyle::Japanese => {
                            tp.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(row.left() + 3.0, row.center().y - 8.0),
                                    Vec2::new(2.2, 16.0),
                                ),
                                CornerRadius::same(1),
                                theme.accent,
                            );
                            tp.rect_stroke(
                                row,
                                row_cr,
                                Stroke::new(
                                    1.0_f32,
                                    with_alpha(theme.border, if theme.dark { 140 } else { 170 }),
                                ),
                                StrokeKind::Inside,
                            );
                        }
                        RegionStyle::British => {
                            tp.rect_stroke(
                                row,
                                row_cr,
                                Stroke::new(1.0_f32, with_alpha(theme.accent, 135)),
                                StrokeKind::Inside,
                            );
                            tp.rect_stroke(
                                row.shrink(2.5),
                                CornerRadius::same((row_r - 2.0).round() as u8),
                                Stroke::new(0.8_f32, with_alpha(theme.warm, 130)),
                                StrokeKind::Inside,
                            );
                        }
                        RegionStyle::Classic => {
                            if !theme.is_glass() {
                                tp.rect_stroke(
                                    row,
                                    row_cr,
                                    Stroke::new(
                                        1.0_f32,
                                        with_alpha(
                                            theme.border,
                                            if theme.dark { 140 } else { 180 },
                                        ),
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                    }
                    if theme.is_glass() {
                        paint_glass_rim(&tp, row, row_r, &theme, 0.82);
                    }
                }
            } else if ht > 0.01 {
                tp.rect_filled(
                    row,
                    row_cr,
                    with_alpha(theme.tab_hover, (theme.tab_hover.a() as f32 * ht) as u8),
                );
            }
            // Badge.
            let badge = Rect::from_min_size(
                Pos2::new(row.left() + 11.0, row.center().y - 12.0),
                Vec2::splat(24.0),
            );
            if *status == TabStatus::Loading {
                tp.rect_filled(badge, CornerRadius::same(7), theme.surface2);
                let time = ui.input(|i| i.time);
                paint_spinner_arc(&tp, badge.center(), 6.5, 2.0, theme.accent, time);
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            } else {
                paint_tab_badge(&tp, badge, title, url, &theme);
            }
            // Title.
            let text_color = if active {
                theme.text
            } else {
                with_alpha(theme.text, 215)
            };
            let title_font = if theme.is_vintage() {
                serif_for(&theme, if active { 600 } else { 500 }, false)
            } else {
                match theme.region {
                    RegionStyle::British | RegionStyle::Chinese => {
                        serif_for(&theme, if active { 600 } else { 500 }, false)
                    }
                    _ => sans(if active { 600 } else { 500 }),
                }
            };
            let tg = truncate_galley(
                ui.ctx(),
                title,
                if theme.is_vintage() { 15.2 } else { 13.6 },
                title_font,
                text_color,
                row.width() - 24.0 - 24.0 - 26.0 - 8.0,
            );
            tp.galley(
                Pos2::new(row.left() + 44.0, row.center().y - tg.size().y * 0.5),
                tg,
                text_color,
            );
            // Close button.
            if close_hovered {
                tp.rect_filled(
                    close_rect,
                    CornerRadius::same(if theme.is_vintage() { 3 } else { 8 }),
                    with_alpha(theme.text, if theme.dark { 26 } else { 20 }),
                );
            }
            let close_resp = ui.interact(close_rect, close_id, Sense::click());
            let xcol = if close_hovered {
                theme.text
            } else {
                with_alpha(theme.muted, if active { 220 } else { 150 })
            };
            paint_icon(
                &tp,
                Rect::from_center_size(close_rect.center(), Vec2::splat(13.0)),
                "x",
                xcol,
            );
            if close_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let mut closed = false;
            if close_resp.clicked() {
                closed = true;
                self.cancel_address_edit(ui.ctx());
                self.browser.close_tab(*tid);
                self.page_cache = None;
            }
            if !closed && row_resp.clicked() && self.browser.tab(*tid).is_some() {
                self.cancel_address_edit(ui.ctx());
                self.browser.activate_tab(*tid);
                self.space_popup_open = false;
            }
        }
        // Subtle scroll indicator for the tab list.
        if max_scroll > 0.5 {
            let view_h = tabs_view.height();
            let thumb_h = (view_h / content_h * view_h).clamp(20.0, view_h);
            let ty = tabs_view.top() + (self.sidebar_scroll / max_scroll) * (view_h - thumb_h);
            tp.rect_filled(
                Rect::from_min_size(
                    Pos2::new(tabs_view.right() - 2.5, ty),
                    Vec2::new(3.0, thumb_h),
                ),
                CornerRadius::same(2),
                with_alpha(theme.text, 40),
            );
        }

        // Footer nav + new tab button (draw after tabs, outside the tabs clip).
        let items: [(&str, &str, &str); 3] = [
            ("clock", "History", "aura://history"),
            ("bookmark", "Bookmarks", "aura://bookmarks"),
            ("settings", "Settings", "aura://settings"),
        ];
        let active_url = self.browser.active().url.clone();
        let gap_f = 4.0;
        let item_w = (x1 - x0 - 2.0 * gap_f) / 3.0;
        for (i, (icon, label, url)) in items.iter().enumerate() {
            let r = Rect::from_min_size(
                Pos2::new(x0 + i as f32 * (item_w + gap_f), footer_y),
                Vec2::new(item_w, footer_h),
            );
            let active = active_url == *url || active_url.starts_with(&format!("{url}?"));
            let id = Id::new(("sidebar-nav", *icon));
            let resp = ui.interact(r, id, Sense::click());
            let t = ui
                .ctx()
                .animate_bool_with_time(id.with("hv"), resp.hovered(), 0.1);
            let nav_r = if theme.is_vintage() {
                4.0
            } else if theme.is_glass() {
                14.0
            } else {
                19.0
            };
            let nav_cr = CornerRadius::same(nav_r as u8);
            if active {
                p.rect_filled(
                    r,
                    nav_cr,
                    if theme.is_vintage() {
                        theme.tab_active
                    } else if theme.is_glass() {
                        theme.tab_active
                    } else {
                        theme.accent_soft
                    },
                );
                if theme.is_vintage() {
                    p.rect_stroke(
                        r,
                        nav_cr,
                        Stroke::new(1.0_f32, with_alpha(theme.accent, 145)),
                        StrokeKind::Inside,
                    );
                } else if theme.is_glass() {
                    paint_glass_rim(&p, r, nav_r, &theme, 0.62);
                } else if theme.region == RegionStyle::British {
                    p.rect_stroke(
                        r,
                        nav_cr,
                        Stroke::new(1.0_f32, with_alpha(theme.warm, 120)),
                        StrokeKind::Inside,
                    );
                }
            } else if t > 0.01 {
                p.rect_filled(
                    r,
                    nav_cr,
                    with_alpha(
                        theme.tab_hover,
                        (theme.tab_hover.a() as f32 * t).max(0.0) as u8,
                    ),
                );
            }
            let col = if active {
                if theme.is_vintage() {
                    theme.accent_ink
                } else {
                    theme.accent_ink
                }
            } else {
                with_alpha(theme.text, if theme.is_vintage() { 190 } else { 205 })
            };
            let label_txt = if theme.is_vintage() {
                label.to_uppercase()
            } else {
                label.to_string()
            };
            let g = make_galley(
                ui.ctx(),
                &label_txt,
                if theme.is_vintage() { 8.2 } else { 12.2 },
                if theme.is_vintage() {
                    caps_font(&theme, if active { 700 } else { 600 })
                } else {
                    sans(if active { 600 } else { 500 })
                },
                col,
                item_w,
                1,
                Align::LEFT,
                if theme.is_vintage() { 0.35 } else { 0.0 },
                None,
            );
            let icon_w = if theme.is_vintage() { 14.0 } else { 16.0 };
            let icon_gap = if theme.is_vintage() { 4.0 } else { 5.0 };
            let content_w = icon_w + icon_gap + g.size().x;
            let sx = r.center().x - content_w * 0.5;
            paint_icon(
                &p,
                Rect::from_center_size(
                    Pos2::new(sx + icon_w * 0.5, r.center().y),
                    Vec2::splat(if theme.is_vintage() { 14.0 } else { 15.5 }),
                ),
                icon,
                col,
            );
            p.galley(
                Pos2::new(sx + icon_w + icon_gap, r.center().y - g.size().y * 0.5),
                g,
                col,
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.open_internal(ui.ctx(), url);
            }
        }
        let nt_rect = Rect::from_min_size(Pos2::new(x0, newtab_y), Vec2::new(x1 - x0, 38.0));
        let nt_id = Id::new("new-tab-btn");
        let nt_resp = ui.interact(nt_rect, nt_id, Sense::click());
        let nt_t = ui
            .ctx()
            .animate_bool_with_time(nt_id.with("hv"), nt_resp.hovered(), 0.1);
        let vintage = theme.is_vintage();
        let nt_r = if vintage {
            4.0
        } else if theme.is_glass() {
            14.0
        } else {
            19.0
        };
        let nt_cr = CornerRadius::same(nt_r as u8);
        if vintage {
            let base = mix(theme.surface, theme.bg, 0.35);
            paint_rounded_gradient(&p, nt_rect, nt_r, mix(base, theme.surface2, 0.4), base);
            p.rect_stroke(
                nt_rect,
                nt_cr,
                Stroke::new(1.0_f32, with_alpha(theme.border, 190)),
                StrokeKind::Inside,
            );
        } else if theme.is_glass() {
            let base = with_alpha(theme.surface, if theme.dark { 72 } else { 88 });
            let top = with_alpha(
                mix(base, Color32::WHITE, if theme.dark { 0.10 } else { 0.22 }),
                base.a(),
            );
            paint_rounded_gradient(&p, nt_rect, nt_r, top, base);
            paint_glass_rim(&p, nt_rect, nt_r, &theme, 0.45);
        }
        if nt_t > 0.01 {
            p.rect_filled(
                nt_rect,
                nt_cr,
                with_alpha(theme.tab_hover, (theme.tab_hover.a() as f32 * nt_t) as u8),
            );
            if theme.is_glass() {
                paint_glass_rim(&p, nt_rect, nt_r, &theme, 0.7 * nt_t);
            }
        }
        let circle = Rect::from_center_size(
            Pos2::new(nt_rect.left() + 21.0, nt_rect.center().y),
            Vec2::splat(24.0),
        );
        if vintage {
            let box_r = Rect::from_center_size(circle.center(), Vec2::splat(20.0));
            p.rect_filled(box_r, CornerRadius::same(3), theme.accent_soft);
            p.rect_stroke(
                box_r,
                CornerRadius::same(3),
                Stroke::new(1.0_f32, with_alpha(theme.accent, 145)),
                StrokeKind::Inside,
            );
            paint_icon(
                &p,
                Rect::from_center_size(circle.center(), Vec2::splat(13.0)),
                "plus",
                theme.accent_ink,
            );
        } else if theme.is_glass() {
            p.circle_filled(circle.center(), 12.0, with_alpha(theme.accent, 54));
            p.circle_stroke(
                circle.center(),
                11.5,
                Stroke::new(1.0_f32, with_alpha(theme.highlight, 150)),
            );
            paint_icon(
                &p,
                Rect::from_center_size(circle.center(), Vec2::splat(14.0)),
                "plus",
                theme.accent,
            );
        } else {
            p.circle_filled(circle.center(), 12.0, theme.accent_soft);
            paint_icon(
                &p,
                Rect::from_center_size(circle.center(), Vec2::splat(14.0)),
                "plus",
                theme.accent_ink,
            );
        }
        let nt_g = make_galley(
            ui.ctx(),
            "New Tab",
            if vintage { 16.0 } else { 13.4 },
            if vintage {
                serif_for(&theme, 600, false)
            } else {
                sans(if theme.is_material() { 600 } else { 500 })
            },
            with_alpha(theme.text, 225),
            160.0,
            1,
            Align::LEFT,
            if vintage { 0.25 } else { 0.0 },
            None,
        );
        p.galley(
            Pos2::new(
                nt_rect.left() + 41.0,
                nt_rect.center().y - nt_g.size().y * 0.5,
            ),
            nt_g,
            theme.text,
        );
        let hint_g = make_galley(
            ui.ctx(),
            "Ctrl T",
            if vintage { 9.4 } else { 10.0 },
            if vintage { mono_font() } else { sans(500) },
            with_alpha(theme.muted, 170),
            60.0,
            1,
            Align::RIGHT,
            0.0,
            None,
        );
        p.galley(
            Pos2::new(
                nt_rect.right() - 8.0 - hint_g.size().x,
                nt_rect.center().y - hint_g.size().y * 0.5,
            ),
            hint_g,
            theme.muted,
        );
        if nt_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if nt_resp.clicked() {
            self.cancel_address_edit(ui.ctx());
            self.browser.new_tab();
            self.space_popup_open = false;
            self.page_cache = None;
        }
    }

    fn draw_rail(&mut self, ui: &mut Ui, rect: Rect, theme: &ChromeTheme) {
        let p = ui.painter().clone();
        let theme = theme.clone();
        let cx = rect.center().x;
        paint_brand_orb(&p, Pos2::new(cx, rect.top() + 32.0), 12.0, &theme);
        if self.private {
            let badge = Rect::from_center_size(
                Pos2::new(cx + 11.0, rect.top() + 23.0),
                Vec2::new(17.0, 17.0),
            );
            let fill = if theme.is_glass() {
                with_alpha(mix(theme.accent_soft, theme.accent, 0.2), 235)
            } else {
                theme.accent_soft
            };
            p.circle_filled(badge.center(), 8.5, fill);
            p.circle_stroke(
                badge.center(),
                8.5,
                Stroke::new(1.0_f32, with_alpha(theme.accent, 140)),
            );
            paint_icon(
                &p,
                Rect::from_center_size(badge.center(), Vec2::splat(10.5)),
                "eye-off",
                theme.accent,
            );
            let resp = ui.interact(badge.expand(3.0), Id::new("rail-private"), Sense::hover());
            let _ = resp.on_hover_text("Private session · nothing is saved to disk");
        }
        // Space orbs.
        let mut y = rect.top() + 66.0;
        let spaces: Vec<(u64, String, u8, bool)> = self
            .browser
            .spaces
            .iter()
            .map(|s| {
                (
                    s.id,
                    s.name.clone(),
                    s.color,
                    s.id == self.browser.active_space,
                )
            })
            .collect();
        let mut switch_to: Option<u64> = None;
        for (sid, name, color_idx, active) in &spaces {
            let r = Rect::from_center_size(Pos2::new(cx, y + 18.0), Vec2::splat(38.0));
            let id = Id::new(("rail-space", *sid));
            let resp = ui.interact(r, id, Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if theme.is_vintage() {
                let oc = Pos2::new(cx, y + 18.0);
                if *active {
                    p.circle_stroke(oc, 17.0, Stroke::new(1.5_f32, theme.accent));
                }
                p.circle_filled(oc, 13.0, mix(theme.surface2, theme.bg, 0.35));
                p.circle_stroke(
                    oc,
                    13.0,
                    Stroke::new(
                        if *active { 1.1_f32 } else { 0.8_f32 },
                        if *active {
                            theme.accent
                        } else {
                            with_alpha(theme.border, 180)
                        },
                    ),
                );
                let initial = name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "A".into());
                let ig = make_galley(
                    ui.ctx(),
                    &initial,
                    15.5,
                    serif_for(&theme, 600, false),
                    theme.text,
                    f32::INFINITY,
                    1,
                    Align::LEFT,
                    0.0,
                    None,
                );
                p.galley(
                    Pos2::new(oc.x - ig.size().x * 0.5, oc.y - ig.size().y * 0.5 - 0.5),
                    ig,
                    theme.text,
                );
                let gem = parse_color(SPACE_COLORS[(*color_idx as usize) % SPACE_COLORS.len()]);
                p.circle_filled(Pos2::new(oc.x + 9.5, oc.y + 9.5), 3.2, theme.bg);
                p.circle_filled(Pos2::new(oc.x + 9.5, oc.y + 9.5), 2.3, gem);
            } else {
                if *active {
                    p.circle_stroke(
                        Pos2::new(cx, y + 18.0),
                        16.5,
                        Stroke::new(1.6_f32, theme.accent),
                    );
                }
                paint_space_orb(
                    &p,
                    Pos2::new(cx, y + 18.0),
                    12.5,
                    SPACE_COLORS[(*color_idx as usize) % SPACE_COLORS.len()],
                    name,
                );
            }
            let mut resp = resp;
            resp = resp.on_hover_text(format!("{} space", name));
            if resp.clicked() {
                switch_to = Some(*sid);
            }
            y += 44.0;
        }
        if let Some(sid) = switch_to {
            self.cancel_address_edit(ui.ctx());
            self.browser.switch_space(sid);
            self.page_cache = None;
        }
        // Add space.
        if self.browser.spaces.len() < 12 {
            let r = Rect::from_center_size(Pos2::new(cx, y + 16.0), Vec2::splat(30.0));
            let id = Id::new("rail-add-space");
            let resp = ui.interact(r, id, Sense::click());
            let t = ui
                .ctx()
                .animate_bool_with_time(id.with("hv"), resp.hovered(), 0.1);
            if t > 0.01 {
                p.circle_filled(r.center(), 14.0, with_alpha(theme.text, (22.0 * t) as u8));
            }
            paint_icon(
                &p,
                Rect::from_center_size(r.center(), Vec2::splat(15.0)),
                "plus",
                with_alpha(theme.muted, 210),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text("New space");
            if resp.clicked() {
                self.cancel_address_edit(ui.ctx());
                self.browser.add_space();
                self.page_cache = None;
            }
            y += 38.0;
        }
        // Divider.
        p.line_segment(
            [Pos2::new(cx - 14.0, y + 4.0), Pos2::new(cx + 14.0, y + 4.0)],
            Stroke::new(1.0_f32, with_alpha(theme.border, 180)),
        );
        y += 16.0;

        // Tabs in active space.
        let bottom_limit = rect.bottom() - 14.0 - 6.0 * 40.0 - 16.0;
        let tabs: Vec<(u64, String, String, TabStatus)> = self
            .browser
            .tabs_in_space(self.browser.active_space)
            .iter()
            .map(|t| (t.id, t.title.clone(), t.url.clone(), t.status))
            .collect();
        let mut activate: Option<u64> = None;
        for (tid, title, url, status) in &tabs {
            if y + 38.0 > bottom_limit {
                break;
            }
            let active = *tid == self.browser.active_tab;
            let r = Rect::from_center_size(Pos2::new(cx, y + 19.0), Vec2::new(42.0, 38.0));
            let id = Id::new(("rail-tab", *tid));
            let resp = ui.interact(r, id, Sense::click());
            let rail_r = if theme.is_vintage() {
                5.0
            } else if theme.is_glass() {
                14.0
            } else {
                19.0
            };
            let rail_cr = CornerRadius::same(rail_r as u8);
            if active {
                p.rect_filled(r, rail_cr, theme.tab_active);
                if theme.is_vintage() {
                    p.rect_stroke(
                        r,
                        rail_cr,
                        Stroke::new(1.0_f32, with_alpha(theme.accent, 150)),
                        StrokeKind::Inside,
                    );
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(r.left() + 2.5, r.center().y - 8.0),
                            Vec2::new(2.4, 16.0),
                        ),
                        CornerRadius::same(1),
                        theme.warm,
                    );
                } else if theme.is_glass() {
                    paint_glass_rim(&p, r, rail_r, &theme, 0.78);
                } else if matches!(theme.region, RegionStyle::Chinese | RegionStyle::Japanese) {
                    p.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(r.left() + 2.5, r.center().y - 8.0),
                            Vec2::new(2.4, 16.0),
                        ),
                        CornerRadius::same(1),
                        theme.accent,
                    );
                } else if theme.region == RegionStyle::British {
                    p.rect_stroke(
                        r,
                        rail_cr,
                        Stroke::new(1.0_f32, with_alpha(theme.warm, 140)),
                        StrokeKind::Inside,
                    );
                } else {
                    p.rect_stroke(
                        r,
                        rail_cr,
                        Stroke::new(
                            1.0_f32,
                            with_alpha(theme.border, if theme.dark { 140 } else { 180 }),
                        ),
                        StrokeKind::Inside,
                    );
                }
            } else if resp.hovered() {
                p.rect_filled(r, rail_cr, theme.tab_hover);
            }
            let badge = Rect::from_center_size(r.center(), Vec2::splat(24.0));
            if *status == TabStatus::Loading {
                paint_spinner_arc(
                    &p,
                    badge.center(),
                    6.5,
                    2.0,
                    theme.accent,
                    ui.input(|i| i.time),
                );
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            } else {
                paint_tab_badge(&p, badge, title, url, &theme);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let r = resp.on_hover_text(title.as_str());
            if r.clicked() {
                activate = Some(*tid);
            }
            y += 42.0;
        }
        if let Some(tid) = activate {
            self.cancel_address_edit(ui.ctx());
            self.browser.activate_tab(tid);
            self.page_cache = None;
        }
        // Bottom actions.
        let mut by = rect.bottom() - 14.0 - 38.0;
        let actions: [(&str, &str, &str); 3] = [
            ("settings", "Settings", "aura://settings"),
            ("bookmark", "Bookmarks", "aura://bookmarks"),
            ("clock", "History", "aura://history"),
        ];
        let mut opened: Option<&str> = None;
        for (icon, label, url) in actions {
            let r = Rect::from_center_size(Pos2::new(cx, by + 19.0), Vec2::new(42.0, 38.0));
            let active = self.browser.active().url.starts_with(url);
            if chrome_icon_btn(
                ui,
                r,
                Id::new(("rail-nav", icon)),
                icon,
                label,
                true,
                active,
                &theme,
                17.0,
            ) {
                opened = Some(url);
            }
            by -= 40.0;
        }
        let r = Rect::from_center_size(Pos2::new(cx, by + 19.0), Vec2::new(42.0, 38.0));
        if chrome_icon_btn(
            ui,
            r,
            Id::new("rail-expand"),
            "chevron-right",
            "Expand sidebar  Ctrl+B",
            true,
            false,
            &theme,
            16.0,
        ) {
            self.browser.toggle_sidebar_collapsed();
        }
        by -= 40.0;
        let r = Rect::from_center_size(Pos2::new(cx, by + 19.0), Vec2::new(42.0, 38.0));
        if chrome_icon_btn(
            ui,
            r,
            Id::new("rail-shortcuts"),
            "keyboard",
            "Keyboard shortcuts  Ctrl+/",
            true,
            false,
            &theme,
            16.0,
        ) {
            self.open_shortcuts(ui.ctx());
        }
        by -= 40.0;
        let r = Rect::from_center_size(Pos2::new(cx, by + 19.0), Vec2::new(42.0, 38.0));
        if chrome_icon_btn(
            ui,
            r,
            Id::new("rail-newtab"),
            "plus",
            "New Tab  Ctrl+T",
            true,
            false,
            &theme,
            17.0,
        ) {
            self.cancel_address_edit(ui.ctx());
            self.browser.new_tab();
            self.page_cache = None;
        }
        if let Some(url) = opened {
            self.open_internal(ui.ctx(), url);
        }
    }

    // -- toolbar ----------------------------------------------------------

    /// Draws the floating toolbar and returns the page card rectangle.
    fn draw_toolbar(&mut self, ui: &mut Ui, main: Rect) -> Rect {
        let theme = self.theme.clone();
        let p = ui.painter().clone();
        let vintage = theme.is_vintage();
        let margin = if vintage { 18.0 } else { 14.0 };
        let left = main.left() + margin;
        let right = main.right() - margin;
        let y = main.top() + if vintage { 10.0 } else { 8.0 };
        let h = TOOLBAR_H;
        let tab = self.browser.active().clone_shallow();
        let tab_id = tab.id;
        let loading = tab.status == TabStatus::Loading;

        let glass = theme.is_glass();

        // Navigation pill (a paper ledger strip in the archive style).
        let nav_rect = Rect::from_min_size(Pos2::new(left, y), Vec2::new(126.0, h));
        let nav_r = if vintage { 5.0 } else { h * 0.5 };
        let nav_fill = if vintage {
            mix(theme.surface, theme.bg, 0.28)
        } else if glass {
            theme.glass
        } else {
            mix(theme.surface, theme.surface2, 0.35)
        };
        let nav_border = if vintage {
            with_alpha(mix(theme.border, theme.text, 0.22), 220)
        } else if glass {
            with_alpha(theme.highlight, 155)
        } else {
            with_alpha(theme.border, 165)
        };
        paint_panel(
            &p,
            nav_rect,
            nav_r,
            nav_fill,
            nav_border,
            if glass { 0.45 } else { 0.12 },
            &theme,
        );
        let btn = 36.0;
        let by = nav_rect.center().y - btn * 0.5;
        let back_rect = Rect::from_min_size(Pos2::new(nav_rect.left() + 5.0, by), Vec2::splat(btn));
        let fwd_rect =
            Rect::from_min_size(Pos2::new(back_rect.right() + 1.0, by), Vec2::splat(btn));
        let reload_rect =
            Rect::from_min_size(Pos2::new(fwd_rect.right() + 1.0, by), Vec2::splat(btn));
        let can_back = self.browser.active().can_go_back();
        let can_fwd = self.browser.active().can_go_forward();
        if chrome_icon_btn(
            ui,
            back_rect,
            Id::new("nav-back"),
            "arrow-left",
            "Back  Alt+←",
            can_back,
            false,
            &theme,
            17.0,
        ) {
            self.cancel_address_edit(ui.ctx());
            self.browser.go_back(tab_id);
            self.page_cache = None;
        }
        if chrome_icon_btn(
            ui,
            fwd_rect,
            Id::new("nav-forward"),
            "arrow-right",
            "Forward  Alt+→",
            can_fwd,
            false,
            &theme,
            17.0,
        ) {
            self.cancel_address_edit(ui.ctx());
            self.browser.go_forward(tab_id);
            self.page_cache = None;
        }
        if loading {
            // Spinner in place of the reload glyph; clicking still reloads.
            let time = ui.input(|i| i.time);
            let rp = p.with_clip_rect(reload_rect);
            paint_spinner_arc(&rp, reload_rect.center(), 6.3, 2.0, theme.accent, time);
        }
        if chrome_icon_btn(
            ui,
            reload_rect,
            Id::new("nav-reload"),
            if loading { "" } else { "reload" },
            if loading { "Reload" } else { "Reload  Ctrl+R" },
            true,
            false,
            &theme,
            17.0,
        ) {
            self.cancel_address_edit(ui.ctx());
            self.browser.reload(tab_id);
            self.page_cache = None;
        }

        // Star button.
        let star_rect = if vintage {
            Rect::from_min_size(Pos2::new(right - 46.0, y), Vec2::new(46.0, h))
        } else {
            Rect::from_min_size(Pos2::new(right - 38.0, y + 3.0), Vec2::splat(38.0))
        };
        let bookmarked = self.browser.is_bookmarked(&tab.url);
        if vintage {
            paint_panel(
                &p,
                star_rect,
                5.0,
                if bookmarked {
                    mix(theme.surface, theme.accent_soft, 0.55)
                } else {
                    mix(theme.surface, theme.bg, 0.28)
                },
                if bookmarked {
                    with_alpha(theme.accent, 150)
                } else {
                    with_alpha(mix(theme.border, theme.text, 0.22), 220)
                },
                0.35,
                &theme,
            );
        } else if glass {
            let star_bg = if bookmarked {
                with_alpha(mix(theme.surface, theme.accent_soft, 0.55), 210)
            } else {
                with_alpha(theme.surface, if theme.dark { 150 } else { 160 })
            };
            paint_panel(
                &p,
                star_rect,
                19.0,
                star_bg,
                with_alpha(theme.highlight, 150),
                0.3,
                &theme,
            );
        }
        let star_enabled = tab.status == TabStatus::Ready
            && is_valid_tab_url(&tab.url)
            && !is_newtab_url(&tab.url);
        if chrome_icon_btn(
            ui,
            star_rect,
            Id::new("star-btn"),
            if bookmarked { "star-filled" } else { "star" },
            if bookmarked {
                "Remove bookmark  Ctrl+D"
            } else {
                "Bookmark this page  Ctrl+D"
            },
            star_enabled,
            bookmarked,
            &theme,
            18.0,
        ) {
            self.browser.toggle_bookmark_active();
        }

        // Address pill.
        let pill = Rect::from_min_max(
            Pos2::new(nav_rect.right() + 10.0, y),
            Pos2::new(star_rect.left() - 8.0, y + h),
        );
        self.addr_pill_rect = pill;
        let pill_r = if vintage { 5.0 } else { h * 0.5 };
        let pill_radius = CornerRadius::same(pill_r as u8);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let pill_hover = pointer.map(|pt| pill.contains(pt)).unwrap_or(false);
        let editing = self.addr_editing;
        if (glass && editing) || (vintage && editing) {
            style_shadow(&p, pill, pill_r, if vintage { 0.55 } else { 0.7 }, &theme);
        }
        let pill_fill = if vintage {
            if editing {
                mix(theme.surface, Color32::WHITE, 0.14)
            } else if pill_hover {
                mix(theme.surface, theme.surface2, 0.38)
            } else {
                mix(theme.surface, theme.bg, 0.28)
            }
        } else if glass {
            if editing {
                with_alpha(
                    mix(theme.surface, theme.accent_soft, 0.12),
                    if theme.dark { 222 } else { 230 },
                )
            } else if pill_hover {
                mix(theme.glass, theme.surface, 0.4)
            } else {
                theme.glass
            }
        } else if editing {
            theme.surface
        } else if pill_hover {
            mix(
                mix(theme.surface, theme.surface2, 0.35),
                theme.accent_soft,
                0.28,
            )
        } else {
            mix(theme.surface, theme.surface2, 0.42)
        };
        if glass {
            let top = with_alpha(
                mix(
                    pill_fill,
                    Color32::WHITE,
                    if theme.dark { 0.10 } else { 0.22 },
                ),
                pill_fill.a(),
            );
            paint_rounded_gradient(&p, pill, pill_r, top, pill_fill);
        } else if vintage {
            paint_rounded_gradient(
                &p,
                pill,
                pill_r,
                mix(
                    pill_fill,
                    Color32::WHITE,
                    if theme.dark { 0.04 } else { 0.12 },
                ),
                mix(pill_fill, theme.warm, if theme.dark { 0.05 } else { 0.025 }),
            );
        } else {
            p.rect_filled(pill, pill_radius, pill_fill);
        }
        let border_color = if editing && vintage {
            mix(theme.accent, theme.warm, 0.25)
        } else if editing {
            theme.accent
        } else if pill_hover {
            if glass {
                mix(with_alpha(theme.highlight, 190), theme.accent, 0.35)
            } else if vintage {
                mix(
                    with_alpha(mix(theme.border, theme.text, 0.22), 225),
                    theme.accent,
                    0.45,
                )
            } else {
                mix(with_alpha(theme.border, 190), theme.accent, 0.4)
            }
        } else if glass {
            with_alpha(theme.highlight, 165)
        } else if vintage {
            with_alpha(mix(theme.border, theme.text, 0.22), 220)
        } else {
            with_alpha(theme.border, 150)
        };
        if editing && glass {
            for (grow, alpha) in [(4.5_f32, 22.0_f32), (2.0, 44.0)] {
                p.rect_stroke(
                    pill.expand(grow),
                    CornerRadius::same((pill_r + grow).round() as u8),
                    Stroke::new(2.0_f32, with_alpha(theme.accent, alpha as u8)),
                    StrokeKind::Inside,
                );
            }
        }
        if editing && vintage {
            p.rect_stroke(
                pill.expand(2.2),
                CornerRadius::same((pill_r + 2.0).round() as u8),
                Stroke::new(1.0_f32, with_alpha(theme.accent, 68)),
                StrokeKind::Inside,
            );
        }
        p.rect_stroke(
            pill,
            pill_radius,
            Stroke::new(
                if editing {
                    if vintage {
                        1.5_f32
                    } else {
                        1.7_f32
                    }
                } else if vintage {
                    1.1_f32
                } else {
                    1.0_f32
                },
                border_color,
            ),
            StrokeKind::Inside,
        );
        if vintage {
            p.rect_stroke(
                pill.shrink(3.0),
                CornerRadius::same(2),
                Stroke::new(
                    0.8_f32,
                    with_alpha(theme.warm, if editing { 86 } else { 52 }),
                ),
                StrokeKind::Inside,
            );
        }
        if glass {
            paint_glass_rim(&p, pill, pill_r, &theme, if editing { 0.95 } else { 0.7 });
        }

        // Security indicator.
        let url_raw = if self.addr_editing {
            self.addr_text.clone()
        } else {
            tab.url.clone()
        };
        let parsed = Url::parse(&url_raw).ok();
        let punycode_host = parsed
            .as_ref()
            .and_then(|u| u.host_str())
            .map(|h| {
                h.to_ascii_lowercase()
                    .split('.')
                    .any(|label| label.starts_with("xn--"))
            })
            .unwrap_or(false);
        let (sec_icon, sec_color, sec_tip) = match parsed.as_ref().map(|u| u.scheme()) {
            Some("aura") => ("sparkles", theme.accent, "Aura built-in page"),
            Some("https") if punycode_host => (
                "alert",
                theme.warm,
                "Internationalized domain name (Punycode) — check the spelling before entering details.",
            ),
            Some("https") => ("lock", theme.accent, "Connection is secure (HTTPS)"),
            Some("http") if punycode_host => (
                "alert",
                theme.warm,
                "Plain HTTP and an internationalized domain name — avoid entering private details.",
            ),
            Some("http") => ("info", theme.warm, "Not secure — this page uses plain HTTP"),
            _ => ("search", theme.muted, "Search or enter an address"),
        };
        let sec_sq = Rect::from_center_size(
            Pos2::new(pill.left() + 23.0, pill.center().y),
            Vec2::splat(16.0),
        );
        paint_icon(&p, sec_sq, sec_icon, sec_color);
        if let Some(pt) = pointer {
            if sec_sq.expand(5.0).contains(pt) && !self.addr_editing {
                ui.ctx().set_cursor_icon(CursorIcon::Help);
                // Lightweight tooltip: painted by hand so it matches the pill.
                let g = make_galley(
                    ui.ctx(),
                    sec_tip,
                    12.0,
                    sans(500),
                    Color32::from_rgb(0xFB, 0xFC, 0xFA),
                    360.0,
                    2,
                    Align::LEFT,
                    0.0,
                    None,
                );
                let tip_rect = Rect::from_min_size(
                    Pos2::new(pill.left() + 4.0, pill.bottom() + 9.0),
                    Vec2::new(g.size().x + 22.0, g.size().y + 14.0),
                );
                let tp = p.with_clip_rect(ui.ctx().screen_rect());
                let tip_r = if vintage {
                    4.0
                } else if glass {
                    13.0
                } else {
                    9.0
                };
                style_shadow(&tp, tip_rect, tip_r, 0.55, &theme);
                tp.rect_filled(
                    tip_rect,
                    CornerRadius::same(tip_r as u8),
                    if glass {
                        with_alpha(theme.text, 232)
                    } else if vintage {
                        Color32::from_rgb(0x16, 0x22, 0x1F)
                    } else {
                        theme.text
                    },
                );
                if vintage {
                    tp.rect_stroke(
                        tip_rect,
                        CornerRadius::same(tip_r as u8),
                        Stroke::new(1.0_f32, with_alpha(theme.warm, 150)),
                        StrokeKind::Inside,
                    );
                }
                if glass {
                    paint_glass_rim(&tp, tip_rect, tip_r, &theme, 0.5);
                }
                tp.galley(
                    Pos2::new(tip_rect.left() + 11.0, tip_rect.top() + 7.0),
                    g,
                    theme.bg,
                );
            }
        }

        let text_rect = Rect::from_min_max(
            Pos2::new(pill.left() + 42.0, pill.top() + 2.0),
            Pos2::new(pill.right() - 12.0, pill.bottom() - 2.0),
        );
        let addr_family = if vintage {
            serif_for(&theme, 600, false)
        } else {
            match theme.region {
                RegionStyle::British | RegionStyle::Chinese => serif_for(&theme, 500, false),
                _ => sans(500),
            }
        };
        let addr_size = if vintage { 17.2 } else { 14.7 };
        let addr_font = FontId::new(addr_size, addr_family.clone());
        if self.addr_editing {
            let id = addr_id();
            let mut buf = std::mem::take(&mut self.addr_text);
            let vpad =
                (((text_rect.height() - addr_size * 1.45) * 0.5).clamp(0.0, 16.0)).round() as i8;
            let old_clip = ui.clip_rect();
            ui.set_clip_rect(old_clip.intersect(pill));
            let resp = ui.put(
                text_rect,
                TextEdit::singleline(&mut buf)
                    .id(id)
                    .frame(false)
                    .font(addr_font.clone())
                    .text_color(theme.text)
                    .hint_text(
                        RichText::new(if vintage {
                            "Search the archive or enter an address"
                        } else {
                            "Search or enter an address"
                        })
                        .font(addr_font.clone())
                        .color(with_alpha(theme.muted, 180)),
                    )
                    .margin(Margin::symmetric(0, vpad))
                    .desired_width(text_rect.width()),
            );
            ui.set_clip_rect(old_clip);
            self.addr_text = buf;
            if self.addr_focus_request {
                resp.request_focus();
                self.addr_focus_request = false;
            }
            if self.addr_select_all {
                if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
                    let n = self.addr_text.chars().count();
                    st.cursor
                        .set_char_range(Some(egui::text_selection::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(n),
                        )));
                    st.store(ui.ctx(), id);
                }
                self.addr_select_all = false;
            }
            let (enter, escape) =
                ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
            // Clicking the suggestion dropdown moves focus for one frame; do
            // not cancel editing in that case.
            let pointer_in_dropdown = pointer
                .map(|pt| self.addr_dropdown_rect.contains(pt))
                .unwrap_or(false);
            if escape {
                self.cancel_address_edit(ui.ctx());
            } else if enter && (resp.lost_focus() || resp.has_focus()) {
                let text = self.addr_text.clone();
                self.submit_address_text(ui.ctx(), &text);
            } else if resp.lost_focus() && !pointer_in_dropdown {
                self.cancel_address_edit(ui.ctx());
            }
        } else {
            let click = ui.interact(pill, Id::new("aura-address-pill"), Sense::click());
            if click.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            if click.clicked() {
                self.begin_address_edit();
            }
            let is_new = is_newtab_url(&tab.url) || tab.url.is_empty();
            if is_new {
                let g = make_galley(
                    ui.ctx(),
                    if vintage {
                        "Search the archive or enter an address"
                    } else {
                        "Search the web or enter an address"
                    },
                    addr_size - 0.3,
                    addr_family.clone(),
                    with_alpha(theme.muted, 185),
                    text_rect.width(),
                    1,
                    Align::LEFT,
                    0.0,
                    None,
                );
                p.galley(
                    Pos2::new(text_rect.left(), text_rect.center().y - g.size().y * 0.5),
                    g,
                    theme.muted,
                );
            } else {
                let display = if tab.url.starts_with("aura://") {
                    tab.url.clone()
                } else {
                    display_url(&tab.url)
                };
                let color = if tab.status == TabStatus::Loading {
                    with_alpha(theme.text, 190)
                } else {
                    theme.text
                };
                let g = truncate_galley(
                    ui.ctx(),
                    &display,
                    addr_size - 0.2,
                    addr_family.clone(),
                    color,
                    text_rect.width(),
                );
                p.galley(
                    Pos2::new(text_rect.left(), text_rect.center().y - g.size().y * 0.5),
                    g,
                    color,
                );
            }
            let _ = sec_tip;
        }

        // Content card rectangle.
        let card = Rect::from_min_max(
            Pos2::new(
                main.left() + margin,
                y + h + if vintage { 10.0 } else { 8.0 },
            ),
            Pos2::new(
                main.right() - margin,
                main.bottom() - if vintage { 16.0 } else { 12.0 },
            ),
        );
        if loading {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        card
    }

    // -- content ----------------------------------------------------------

    fn draw_content(&mut self, ui: &mut Ui, ctx: &Context, card: Rect) {
        let tab = self.browser.active().clone_shallow();
        let tab_id = tab.id;
        let p = ui.painter().clone();
        match tab.status {
            TabStatus::Ready if self.browser.tree(tab_id).is_some() => {
                let card_r = self.theme.card_radius(CARD_RADIUS);
                if self.suppress_page_build {
                    // One clean frame with the new theme/fonts settles egui's
                    // glyph atlas before we lay out and cache the page again.
                    self.suppress_page_build = false;
                    self.page_cache = None;
                    decorative_page_card(&p, card, card_r, &self.theme);
                    ctx.request_repaint();
                    return;
                }
                let need = match &self.page_cache {
                    Some(cache) => {
                        cache.tab_id != tab_id
                            || cache.epoch != self.browser.tree_epoch(tab_id)
                            || cache.dark != self.theme.dark
                            || cache.style != self.theme.style
                            || cache.region != self.theme.region
                            || cache.images_version != self.browser.images_version()
                            || cache.viewport != card
                    }
                    None => true,
                };
                if need {
                    let epoch = self.browser.tree_epoch(tab_id);
                    let images_version = self.browser.images_version();
                    if let Some(tree) = self.browser.tree(tab_id).cloned() {
                        let mut host = PageHost {
                            browser: &mut self.browser,
                            tab_id,
                        };
                        let cache = build_page_cache(
                            ctx,
                            &mut host,
                            tab_id,
                            epoch,
                            images_version,
                            tree,
                            card,
                            &self.theme,
                        );
                        self.page_cache = Some(cache);
                    } else {
                        self.page_cache = None;
                    }
                }
                if let Some(cache) = &self.page_cache {
                    paint_page_shadow(&p, card, card_r, &self.theme);
                    if self.find_open && self.find_pending_scroll {
                        self.find_pending_scroll = false;
                        if let Some(id) = self.page_state.find_current {
                            let _ = reveal_widget(cache, &mut self.page_state, id);
                        }
                    }
                    let _ = keyboard_scroll(ui, cache, &mut self.page_state);
                    let old_clip = ui.clip_rect();
                    ui.set_clip_rect(old_clip.intersect(card));
                    let mut host = PageHost {
                        browser: &mut self.browser,
                        tab_id,
                    };
                    draw_page(
                        ui,
                        &mut host,
                        &self.theme,
                        cache,
                        &mut self.page_state,
                        card,
                    );
                    ui.set_clip_rect(old_clip);
                    // Rounded corners + hairline/specular border on top of
                    // page content.
                    mask_rounded_corners_solid(&p, card, card_r, self.theme.canvas);
                    paint_page_border(&p, card, card_r, &self.theme);
                    self.ambient.paint_card_edge(&p, card, card_r, &self.theme);
                    // A quiet reading-progress hairline along the top of long
                    // scrolling pages; only appears once the reader moves.
                    if let Some(content_h) = cache.layout.root.scroll_content {
                        let view_h = cache.layout.root.rect.height();
                        let max_scroll = (content_h - view_h).max(0.0);
                        if max_scroll > 24.0 {
                            let off = self
                                .page_state
                                .scroll
                                .get(&cache.layout.root.id)
                                .copied()
                                .unwrap_or(0.0)
                                .clamp(0.0, max_scroll);
                            if off > 1.0 {
                                let frac = off / max_scroll;
                                let x0 = card.left() + card_r + 12.0;
                                let x1 = card.right() - card_r - 12.0;
                                if x1 > x0 + 6.0 {
                                    let y = card.top() + 1.8;
                                    let rp = p.with_clip_rect(card);
                                    rp.line_segment(
                                        [Pos2::new(x0, y), Pos2::new(x0 + (x1 - x0) * frac, y)],
                                        Stroke::new(2.0_f32, with_alpha(self.theme.accent, 165)),
                                    );
                                }
                            }
                        }
                    }
                } else {
                    self.draw_loading_card(ui, ctx, card, tab_id);
                }
            }
            TabStatus::Loading | TabStatus::Empty => {
                self.draw_loading_card(ui, ctx, card, tab_id);
            }
            TabStatus::Error => {
                let err = self.browser.active().error.clone();
                self.draw_error_card(ui, ctx, card, tab_id, err);
            }
            TabStatus::Ready => {
                self.draw_loading_card(ui, ctx, card, tab_id);
            }
        }
    }

    fn draw_loading_card(&self, ui: &mut Ui, ctx: &Context, card: Rect, tab_id: u64) {
        let p = ui.painter().clone();
        let theme = &self.theme;
        let card_r = theme.card_radius(CARD_RADIUS);
        decorative_page_card(&p, card, card_r, theme);
        let label = self
            .browser
            .tab(tab_id)
            .and_then(|t| Url::parse(&t.url).ok())
            .map(|u| {
                if u.scheme() == "aura" {
                    fallback_title(&u, true)
                } else {
                    host_label(&u)
                }
            })
            .unwrap_or_else(|| "page".into());
        let cy = card.center().y - 12.0;
        let time = ui.input(|i| i.time);
        let radius = 17.0;
        p.circle_stroke(
            Pos2::new(card.center().x, cy),
            radius,
            Stroke::new(3.2_f32, with_alpha(theme.accent, 40)),
        );
        paint_spinner_arc(
            &p,
            Pos2::new(card.center().x, cy),
            radius,
            3.2,
            theme.accent,
            time,
        );
        let g = make_galley(
            ctx,
            &format!("Opening {label}…"),
            if theme.is_vintage() { 19.0 } else { 15.0 },
            if theme.is_vintage() {
                serif_for(theme, 500, true)
            } else {
                sans(500)
            },
            with_alpha(theme.text, 225),
            card.width() - 80.0,
            1,
            Align::LEFT,
            0.0,
            None,
        );
        p.galley(
            Pos2::new(card.center().x - g.size().x * 0.5, cy + radius + 18.0),
            g,
            theme.text,
        );
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn draw_error_card(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        card: Rect,
        tab_id: u64,
        err: Option<PageError>,
    ) {
        let p = ui.painter().clone();
        let theme = self.theme.clone();
        let card_r = theme.card_radius(CARD_RADIUS);
        decorative_page_card(&p, card, card_r, &theme);
        let Some(err) = err else { return };
        let (orb_bg, orb_fg, icon) = error_visual(&err.kind, &theme);
        let content_w = (card.width() - 90.0).clamp(280.0, 640.0);
        let text_w = (content_w - 20.0).min(540.0);
        let vintage = theme.is_vintage();
        let title_g = make_galley(
            ctx,
            &err.title,
            if vintage { 46.0 } else { 40.0 },
            serif_for(&theme, 600, false),
            theme.text,
            content_w,
            3,
            Align::Center,
            if vintage { 0.25 } else { 0.0 },
            Some(if vintage { 46.0 } else { 43.0 }),
        );
        let detail_g = make_galley(
            ctx,
            &err.detail,
            if vintage { 17.0 } else { 15.5 },
            if vintage {
                serif_for(&theme, 500, false)
            } else {
                sans(400)
            },
            with_alpha(theme.muted, 255),
            text_w,
            6,
            Align::Center,
            0.0,
            Some(if vintage { 23.0 } else { 23.0 }),
        );

        // Diagnostics block (compile errors).
        let mut diag_galley = None;
        let mut diag_box_size = Vec2::ZERO;
        if !err.diagnostics.is_empty() {
            let mut text = String::new();
            for (i, d) in err.diagnostics.iter().take(6).enumerate() {
                if i > 0 {
                    text.push('\n');
                }
                text.push_str(&format!(
                    "line {}:{}  {}  [{}]",
                    d.line, d.column, d.message, d.code
                ));
            }
            if err.diagnostics.len() > 6 {
                text.push_str(&format!("\n…and {} more", err.diagnostics.len() - 6));
            }
            let g = make_galley(
                ctx,
                &text,
                12.6,
                FontFamily::Name(MONO.into()),
                theme.layout.code_fg,
                content_w.min(600.0) - 32.0,
                12,
                Align::LEFT,
                0.0,
                Some(19.5),
            );
            let bw = (g.size().x + 32.0).min(content_w.min(600.0));
            let bh = g.size().y + 28.0;
            diag_box_size = Vec2::new(bw, bh);
            diag_galley = Some(g);
        }

        // Action buttons.
        let can_back = self
            .browser
            .tab(tab_id)
            .map(|t| t.can_go_back())
            .unwrap_or(false);
        let mut actions: Vec<(&str, &str, PillKind, ErrorAction)> = Vec::new();
        if err.retryable {
            actions.push(("Try again", "reload", PillKind::Primary, ErrorAction::Retry));
        }
        if can_back {
            actions.push((
                "Go back",
                "arrow-left",
                PillKind::Secondary,
                ErrorAction::Back,
            ));
        }
        actions.push(("Start page", "home", PillKind::Ghost, ErrorAction::Home));
        let btn_h = 42.0;
        let btn_gap = 10.0;
        let mut btn_sizes: Vec<f32> = Vec::new();
        for (label, icon, kind, _) in &actions {
            let g = make_galley(
                ctx,
                label,
                14.5,
                sans(600),
                Color32::WHITE,
                f32::INFINITY,
                1,
                Align::LEFT,
                0.0,
                None,
            );
            let w = g.size().x + 40.0 + if icon.is_empty() { 0.0 } else { 26.0 };
            let w = if *kind == PillKind::Ghost {
                w.min(132.0)
            } else {
                w
            }
            .max(96.0);
            btn_sizes.push(w);
        }
        let total_btns_w: f32 =
            btn_sizes.iter().sum::<f32>() + btn_gap * (actions.len().saturating_sub(1) as f32);

        // Vertical layout.
        let orb_r = 32.0;
        let gap_orb = 22.0;
        let gap_title = 12.0;
        let gap_after_detail = if diag_galley.is_some() { 18.0 } else { 0.0 };
        let gap_diag = if diag_galley.is_some() { 22.0 } else { 0.0 };
        let total_h = orb_r * 2.0
            + gap_orb
            + title_g.size().y
            + gap_title
            + detail_g.size().y
            + gap_after_detail
            + diag_box_size.y
            + gap_diag
            + btn_h;
        let mut y = card.top() + ((card.height() - total_h) * 0.42).max(22.0);
        let cx = card.center().x;
        // Icon orb: flat tonal disc for Material, luminous glass bead for
        // Liquid Glass.
        let orb_center = Pos2::new(cx, y + orb_r);
        if theme.is_glass() || vintage {
            paint_soft_glow(
                &p,
                orb_center,
                orb_r * 2.1,
                orb_bg,
                if vintage {
                    if theme.dark {
                        52.0
                    } else {
                        34.0
                    }
                } else if theme.dark {
                    88.0
                } else {
                    70.0
                },
            );
        }
        p.circle_filled(orb_center, orb_r, orb_bg);
        if vintage {
            p.circle_stroke(orb_center, orb_r, Stroke::new(1.5_f32, theme.warm));
            p.circle_stroke(
                orb_center,
                orb_r - 4.5,
                Stroke::new(0.8_f32, with_alpha(theme.warm, 130)),
            );
            // Four tiny compass ticks around the medallion.
            for i in 0..4 {
                let a = i as f32 * std::f32::consts::FRAC_PI_2;
                let (sx, sy) = (a.cos(), a.sin());
                p.line_segment(
                    [
                        Pos2::new(
                            orb_center.x + (orb_r - 9.0) * sx,
                            orb_center.y + (orb_r - 9.0) * sy,
                        ),
                        Pos2::new(
                            orb_center.x + (orb_r + 3.0) * sx,
                            orb_center.y + (orb_r + 3.0) * sy,
                        ),
                    ],
                    Stroke::new(1.1_f32, theme.warm),
                );
            }
        } else if theme.is_glass() {
            p.circle_filled(
                Pos2::new(orb_center.x - orb_r * 0.28, orb_center.y - orb_r * 0.34),
                orb_r * 0.34,
                with_alpha(Color32::WHITE, 46),
            );
            p.circle_stroke(
                orb_center,
                orb_r - 1.0,
                Stroke::new(1.2_f32, with_alpha(theme.highlight, 175)),
            );
        }
        paint_icon(
            &p,
            Rect::from_center_size(orb_center, Vec2::splat(30.0)),
            icon,
            orb_fg,
        );
        y += orb_r * 2.0 + gap_orb;
        y = paint_centered_galley(&p, cx, y, &title_g, theme.text);
        y += gap_title;
        y = paint_centered_galley(&p, cx, y, &detail_g, theme.muted);
        if let Some(g) = &diag_galley {
            y += gap_after_detail;
            let box_rect =
                Rect::from_min_size(Pos2::new(cx - diag_box_size.x * 0.5, y), diag_box_size);
            let diag_r = if vintage { 4 } else { 14 };
            p.rect_filled(box_rect, CornerRadius::same(diag_r), theme.layout.code_bg);
            p.rect_stroke(
                box_rect,
                CornerRadius::same(diag_r),
                Stroke::new(
                    1.0_f32,
                    if vintage {
                        with_alpha(theme.warm, 115)
                    } else {
                        with_alpha(Color32::WHITE, 16)
                    },
                ),
                StrokeKind::Inside,
            );
            let clip = box_rect.shrink2(Vec2::new(8.0, 6.0));
            p.with_clip_rect(clip).galley(
                Pos2::new(box_rect.left() + 16.0, box_rect.top() + 14.0),
                g.clone(),
                theme.layout.code_fg,
            );
            y += diag_box_size.y + gap_diag;
        }
        let mut bx = cx - total_btns_w * 0.5;
        let mut clicked: Option<ErrorAction> = None;
        for (i, (label, icon, kind, action)) in actions.iter().enumerate() {
            let w = btn_sizes[i];
            let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(w, btn_h));
            let icon_opt = if icon.is_empty() { None } else { Some(*icon) };
            if chrome_pill_btn(
                ui,
                r,
                Id::new(("err-btn", label.to_string())),
                label,
                icon_opt,
                *kind,
                &theme,
            ) {
                clicked = Some(action.clone());
            }
            bx += w + btn_gap;
        }
        if let Some(action) = clicked {
            match action {
                ErrorAction::Retry => {
                    self.browser.reload(tab_id);
                    self.page_cache = None;
                }
                ErrorAction::Back => {
                    self.browser.go_back(tab_id);
                    self.page_cache = None;
                }
                ErrorAction::Home => {
                    self.browser.navigate_input(tab_id, "aura://newtab");
                    self.page_cache = None;
                }
            }
        }
    }

    // -- overlays ---------------------------------------------------------

    fn draw_toasts(&mut self, ui: &mut Ui) {
        if self.browser.toasts().is_empty() || !self.last_content_rect.is_positive() {
            return;
        }
        let theme = self.theme.clone();
        let now = Instant::now();
        let toasts: Vec<(String, f32)> = self
            .browser
            .toasts()
            .iter()
            .filter_map(|t| {
                let age = now.saturating_duration_since(t.at).as_secs_f32();
                let alpha = if age < 0.18 {
                    age / 0.18
                } else if age > 2.4 {
                    ((3.1 - age) / 0.7).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if alpha <= 0.01 {
                    None
                } else {
                    Some((t.text.clone(), alpha))
                }
            })
            .collect();
        if toasts.is_empty() {
            return;
        }
        let p = ui.painter().clone();
        let card = self.last_content_rect;
        let max_w = (card.width() * 0.72).max(180.0).min(560.0);
        // Inverse surface: Material snackbar, frosted glass capsule or a
        // small ink-green archive slip with a brass rule.
        let vintage = theme.is_vintage();
        let bg = if vintage {
            Color32::from_rgb(0x17, 0x24, 0x20)
        } else {
            theme.text
        };
        let fg = if vintage {
            Color32::from_rgb(0xF2, 0xE8, 0xD2)
        } else {
            theme.bg
        };
        let glass = theme.is_glass();
        let mut y = card.bottom() - 24.0;
        for (text, alpha) in toasts.iter().rev().take(3) {
            let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
            let g = make_galley(
                ui.ctx(),
                text,
                if vintage { 15.2 } else { 13.4 },
                if vintage {
                    serif_for(&theme, 600, false)
                } else {
                    sans(500)
                },
                with_alpha(fg, a),
                max_w - 36.0,
                2,
                Align::Center,
                if vintage { 0.15 } else { 0.0 },
                Some(if vintage { 20.0 } else { 19.0 }),
            );
            let w = (g.size().x + 40.0).min(max_w).max(80.0);
            let h = g.size().y + 18.0;
            let r =
                Rect::from_min_size(Pos2::new(card.center().x - w * 0.5, y - h), Vec2::new(w, h));
            let toast_r = if vintage {
                4.0
            } else if glass {
                h * 0.5
            } else {
                10.0_f32.min(h * 0.5)
            };
            paint_soft_shadow(
                &p,
                r,
                toast_r,
                if vintage {
                    0.85
                } else if glass {
                    0.85
                } else {
                    0.35
                },
                true,
            );
            if glass {
                let base = with_alpha(bg, a);
                let top = with_alpha(mix(bg, Color32::WHITE, 0.18), a);
                paint_rounded_gradient(&p, r, toast_r, top, base);
                paint_glass_rim(&p, r, toast_r, &theme, 0.55 * alpha);
            } else if vintage {
                paint_rounded_gradient(
                    &p,
                    r,
                    toast_r,
                    with_alpha(mix(bg, Color32::WHITE, 0.08), a),
                    with_alpha(bg, a),
                );
                let border = with_alpha(theme.warm, (170.0 * alpha) as u8);
                p.rect_stroke(
                    r,
                    CornerRadius::same(toast_r as u8),
                    Stroke::new(1.0_f32, border),
                    StrokeKind::Inside,
                );
                p.rect_stroke(
                    r.shrink(2.6),
                    CornerRadius::same(2),
                    Stroke::new(0.8_f32, with_alpha(theme.warm, (62.0 * alpha) as u8)),
                    StrokeKind::Inside,
                );
                // Tiny vermilion diamond at the left edge.
                let dc = Pos2::new(r.left() + 12.0, r.center().y);
                p.add(Shape::convex_polygon(
                    vec![
                        Pos2::new(dc.x, dc.y - 3.4),
                        Pos2::new(dc.x + 3.4, dc.y),
                        Pos2::new(dc.x, dc.y + 3.4),
                        Pos2::new(dc.x - 3.4, dc.y),
                    ],
                    with_alpha(theme.accent, a),
                    Stroke::NONE,
                ));
            } else {
                p.rect_filled(
                    r,
                    CornerRadius::same(toast_r.round().clamp(0.0, 255.0) as u8),
                    with_alpha(bg, a),
                );
            }
            p.galley(
                Pos2::new(
                    if vintage {
                        r.center().x + 4.0
                    } else {
                        r.center().x
                    },
                    r.top() + 9.0,
                ),
                g,
                with_alpha(fg, a),
            );
            y -= h + 8.0;
        }
    }

    fn draw_space_popup(&mut self, ctx: &Context) {
        if !self.space_popup_open {
            self.popup_rect = Rect::NOTHING;
            return;
        }
        let anchor = self.space_card_rect;
        if !anchor.is_positive() {
            self.space_popup_open = false;
            return;
        }
        let theme = if self.theme.is_vintage() {
            sidebar_theme(&self.theme)
        } else {
            self.theme.clone()
        };
        let vintage = theme.is_vintage();
        let spaces: Vec<(u64, String, u8, usize, bool)> = self
            .browser
            .spaces
            .iter()
            .map(|s| {
                (
                    s.id,
                    s.name.clone(),
                    s.color,
                    self.browser.tabs_in_space(s.id).len(),
                    s.id == self.browser.active_space,
                )
            })
            .collect();
        let can_add = self.browser.spaces.len() < 12;
        let width = anchor.width();
        let row_h = 44.0;
        let pad = 6.0;
        let add_h = if can_add { 42.0 } else { 0.0 };
        let height =
            pad * 2.0 + spaces.len() as f32 * row_h + if can_add { 8.0 + add_h } else { 0.0 };
        let pos = Pos2::new(anchor.left(), anchor.bottom() + 6.0);
        let mut switch_to: Option<u64> = None;
        let mut add_new = false;
        egui::Area::new(Id::new("space-popup-area"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let p = ui.painter().clone();
                let glass = theme.is_glass();
                let panel_r = if vintage {
                    6.0
                } else if glass {
                    20.0
                } else {
                    16.0
                };
                let panel_fill = if glass {
                    with_alpha(
                        mix(theme.surface, theme.accent_soft, 0.28),
                        if theme.dark { 232 } else { 228 },
                    )
                } else {
                    theme.surface
                };
                paint_panel(
                    &p,
                    rect,
                    panel_r,
                    panel_fill,
                    if vintage {
                        mix(theme.accent, theme.border, 0.4)
                    } else if glass {
                        with_alpha(theme.highlight, 170)
                    } else {
                        with_alpha(theme.border, 220)
                    },
                    if vintage { 0.9 } else { 1.0 },
                    &theme,
                );
                let row_r = if vintage {
                    4.0
                } else if glass {
                    13.0
                } else {
                    10.0
                };
                let row_cr = CornerRadius::same(row_r as u8);
                for (i, (sid, name, color, count, active)) in spaces.iter().enumerate() {
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + pad, rect.top() + pad + i as f32 * row_h),
                        Vec2::new(width - 2.0 * pad, row_h - 2.0),
                    );
                    let id = Id::new(("space-row", *sid));
                    let resp = ui.interact(row, id, Sense::click());
                    if *active && vintage {
                        p.rect_filled(row, row_cr, theme.tab_active);
                        p.rect_stroke(
                            row,
                            row_cr,
                            Stroke::new(1.0_f32, with_alpha(theme.accent, 135)),
                            StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(
                            row,
                            row_cr,
                            if vintage {
                                with_alpha(Color32::WHITE, 14)
                            } else if glass {
                                with_alpha(Color32::WHITE, if theme.dark { 30 } else { 96 })
                            } else {
                                mix(theme.surface2, theme.accent_soft, 0.25)
                            },
                        );
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    paint_space_orb(
                        &p,
                        Pos2::new(row.left() + 22.0, row.center().y),
                        12.0,
                        SPACE_COLORS[(*color as usize) % SPACE_COLORS.len()],
                        name,
                    );
                    let row_font = if vintage {
                        serif_for(&theme, if *active { 600 } else { 500 }, false)
                    } else {
                        match theme.region {
                            RegionStyle::British | RegionStyle::Chinese => {
                                serif_for(&theme, if *active { 600 } else { 500 }, false)
                            }
                            _ => sans(if *active { 600 } else { 500 }),
                        }
                    };
                    let ng = truncate_galley(
                        ui.ctx(),
                        name,
                        if vintage { 16.5 } else { 14.0 },
                        row_font,
                        theme.text,
                        row.width() - 128.0,
                    );
                    p.galley(
                        Pos2::new(row.left() + 44.0, row.center().y - ng.size().y * 0.5),
                        ng,
                        theme.text,
                    );
                    let cg = make_galley(
                        ui.ctx(),
                        &format!("{count}"),
                        11.5,
                        sans(500),
                        with_alpha(theme.muted, 210),
                        40.0,
                        1,
                        Align::RIGHT,
                        0.0,
                        None,
                    );
                    p.galley(
                        Pos2::new(
                            row.right() - 34.0 - cg.size().x,
                            row.center().y - cg.size().y * 0.5,
                        ),
                        cg,
                        theme.muted,
                    );
                    if *active {
                        paint_icon(
                            &p,
                            Rect::from_center_size(
                                Pos2::new(row.right() - 20.0, row.center().y),
                                Vec2::splat(15.0),
                            ),
                            "check",
                            theme.accent,
                        );
                    }
                    if resp.clicked() {
                        switch_to = Some(*sid);
                    }
                }
                if can_add {
                    let sep_y = rect.top() + pad + spaces.len() as f32 * row_h + 4.0;
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + 12.0, sep_y),
                            Pos2::new(rect.right() - 12.0, sep_y),
                        ],
                        Stroke::new(1.0_f32, with_alpha(theme.border, 170)),
                    );
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + pad, sep_y + 4.0),
                        Vec2::new(width - 2.0 * pad, add_h - 4.0),
                    );
                    let resp = ui.interact(row, Id::new("space-row-add"), Sense::click());
                    if resp.hovered() {
                        p.rect_filled(
                            row,
                            row_cr,
                            if glass {
                                with_alpha(theme.accent, 42)
                            } else {
                                theme.accent_soft
                            },
                        );
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let circle = Rect::from_center_size(
                        Pos2::new(row.left() + 20.0, row.center().y),
                        Vec2::splat(22.0),
                    );
                    p.circle_filled(circle.center(), 11.0, theme.accent_soft);
                    paint_icon(
                        &p,
                        Rect::from_center_size(circle.center(), Vec2::splat(13.0)),
                        "plus",
                        theme.accent_ink,
                    );
                    if vintage {
                        p.rect_filled(circle, CornerRadius::same(3), theme.accent_soft);
                        paint_icon(
                            &p,
                            Rect::from_center_size(circle.center(), Vec2::splat(13.0)),
                            "plus",
                            theme.accent,
                        );
                    }
                    let g = make_galley(
                        ui.ctx(),
                        "New space",
                        if vintage { 16.0 } else { 13.6 },
                        if vintage {
                            serif_for(&theme, 600, false)
                        } else {
                            sans(600)
                        },
                        theme.accent_ink,
                        row.width() - 56.0,
                        1,
                        Align::LEFT,
                        0.0,
                        None,
                    );
                    p.galley(
                        Pos2::new(row.left() + 42.0, row.center().y - g.size().y * 0.5),
                        g,
                        theme.accent_ink,
                    );
                    if resp.clicked() {
                        add_new = true;
                    }
                }
            });
        self.popup_rect = Rect::from_min_size(pos, Vec2::new(width, height));
        if let Some(sid) = switch_to {
            self.space_popup_open = false;
            self.cancel_address_edit(ctx);
            self.browser.switch_space(sid);
            self.page_cache = None;
            return;
        }
        if add_new {
            self.space_popup_open = false;
            self.cancel_address_edit(ctx);
            self.browser.add_space();
            self.page_cache = None;
            return;
        }
        // Close when clicking outside; clicking the space card itself toggles
        // via its own handler, so treat the anchor as "inside".
        if ctx.input(|i| i.pointer.any_click()) {
            if let Some(pt) = ctx.input(|i| i.pointer.interact_pos()) {
                if !self.popup_rect.contains(pt) && !anchor.contains(pt) {
                    self.space_popup_open = false;
                }
            }
        }
    }

    fn open_switcher(&mut self, ctx: &Context) {
        self.cancel_address_edit(ctx);
        self.space_popup_open = false;
        self.switcher_open = true;
        self.switcher_query.clear();
        self.switcher_last_query.clear();
        self.switcher_selected = 0;
        self.switcher_focus_request = true;
        ctx.memory_mut(|m| m.stop_text_input());
    }

    fn close_switcher(&mut self, ctx: &Context) {
        if !self.switcher_open {
            return;
        }
        self.switcher_open = false;
        self.switcher_query.clear();
        self.switcher_last_query.clear();
        self.switcher_selected = 0;
        self.switcher_focus_request = false;
        ctx.memory_mut(|m| m.stop_text_input());
    }

    fn execute_switcher_action(&mut self, ctx: &Context, action: SwitcherAction) {
        self.close_switcher(ctx);
        match action {
            SwitcherAction::ActivateTab(id) => {
                self.cancel_address_edit(ctx);
                ctx.memory_mut(|m| m.stop_text_input());
                if self.browser.tab(id).is_some() {
                    self.browser.activate_tab(id);
                    self.space_popup_open = false;
                    self.page_cache = None;
                }
            }
            SwitcherAction::SwitchSpace(id) => {
                self.cancel_address_edit(ctx);
                ctx.memory_mut(|m| m.stop_text_input());
                if self.browser.spaces.iter().any(|s| s.id == id) {
                    self.browser.switch_space(id);
                    self.space_popup_open = false;
                    self.page_cache = None;
                }
            }
            SwitcherAction::OpenInternal(url) => {
                self.open_internal(ctx, url);
            }
            SwitcherAction::NewTab => {
                self.cancel_address_edit(ctx);
                ctx.memory_mut(|m| m.stop_text_input());
                self.browser.new_tab();
                self.space_popup_open = false;
                self.page_cache = None;
            }
            SwitcherAction::OpenFind => {
                self.open_find(ctx);
            }
            SwitcherAction::ReopenClosed => {
                self.cancel_address_edit(ctx);
                ctx.memory_mut(|m| m.stop_text_input());
                if self.browser.reopen_closed_tab().is_some() {
                    self.space_popup_open = false;
                    self.page_cache = None;
                } else {
                    self.browser.push_toast("No recently closed tabs to reopen");
                }
            }
            SwitcherAction::CopyAddress => {
                let url = self.browser.active().url.clone();
                if !url.is_empty() {
                    ctx.copy_text(url);
                    self.browser.push_toast("Address copied to clipboard");
                }
            }
            SwitcherAction::ToggleSidebar => {
                self.browser.toggle_sidebar_collapsed();
            }
            SwitcherAction::ToggleTheme => {
                if !self.browser.policy().locks_theme() {
                    let next = if self.browser.settings.theme == "dark" {
                        "light"
                    } else {
                        "dark"
                    };
                    self.browser.set_theme(next);
                    self.page_cache = None;
                    self.suppress_page_build = true;
                    ctx.request_repaint();
                }
            }
            SwitcherAction::ToggleAmbient => {
                if !self.browser.policy().locks_ambient() {
                    let next = !self.browser.settings.ambient;
                    self.browser.set_ambient(next);
                    ctx.request_repaint();
                }
            }
            SwitcherAction::ShowShortcuts => {
                self.open_shortcuts(ctx);
            }
        }
    }

    fn switcher_items(&self) -> Vec<SwitcherItem> {
        let query = self.switcher_query.trim().to_lowercase();
        let tokens: Vec<String> = query.split_whitespace().map(str::to_string).collect();
        let matches = |haystack: &str| {
            let h = haystack.to_lowercase();
            tokens.iter().all(|t| h.contains(t))
        };
        let active_space = self.browser.active_space;
        let mut items: Vec<SwitcherItem> = Vec::new();
        for space in &self.browser.spaces {
            for tab in self.browser.tabs_in_space(space.id) {
                let title = if tab.title.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    tab.title.clone()
                };
                let subtitle = format!("{} · {}", display_url(&tab.url), space.name);
                if matches(&format!("{title} {subtitle}")) {
                    items.push(SwitcherItem {
                        icon: "globe",
                        title,
                        subtitle,
                        kind: if space.id == active_space {
                            "Tab"
                        } else {
                            "Space tab"
                        },
                        action: SwitcherAction::ActivateTab(tab.id),
                    });
                }
            }
        }
        for space in &self.browser.spaces {
            let count = self.browser.tabs_in_space(space.id).len();
            let subtitle = format!("Space · {} tab{}", count, if count == 1 { "" } else { "s" });
            if matches(&format!("{} {subtitle}", space.name)) {
                items.push(SwitcherItem {
                    icon: "layers",
                    title: space.name.clone(),
                    subtitle,
                    kind: "Space",
                    action: SwitcherAction::SwitchSpace(space.id),
                });
            }
        }
        for (title, url, icon) in [
            ("Focus timer", "aura://focus", "sparkles"),
            ("History", "aura://history", "clock"),
            ("Bookmarks", "aura://bookmarks", "bookmark"),
            ("Settings", "aura://settings", "settings"),
            ("AuraUI Guide", "aura://guide", "book"),
            ("Search", "aura://search", "search"),
        ] {
            if matches(&format!("{title} {url}")) {
                items.push(SwitcherItem {
                    icon,
                    title: title.to_string(),
                    subtitle: url.to_string(),
                    kind: "Page",
                    action: SwitcherAction::OpenInternal(url),
                });
            }
        }

        // Actions: quick keyboard-first commands that are safe in any page.
        let mut actions: Vec<(&str, String, String, SwitcherAction)> = vec![
            (
                "plus",
                "New tab".into(),
                "Ctrl+T · Open a fresh tab in this space".into(),
                SwitcherAction::NewTab,
            ),
            (
                "search",
                "Find in page".into(),
                "Ctrl+F · Search text on this page".into(),
                SwitcherAction::OpenFind,
            ),
            (
                "rotate",
                "Reopen closed tab".into(),
                "Ctrl+Shift+T · Restore the last closed tab".into(),
                SwitcherAction::ReopenClosed,
            ),
            (
                "copy",
                "Copy page address".into(),
                "Copy the current URL to the clipboard".into(),
                SwitcherAction::CopyAddress,
            ),
            (
                "sidebar",
                "Toggle sidebar".into(),
                "Ctrl+B · Collapse or expand the sidebar".into(),
                SwitcherAction::ToggleSidebar,
            ),
        ];
        if !self.browser.policy().locks_theme() {
            let to_dark = self.browser.settings.theme != "dark";
            actions.push((
                if to_dark { "moon" } else { "sun" },
                if to_dark {
                    "Switch to dark theme".into()
                } else {
                    "Switch to light theme".into()
                },
                "Flip between light and dark palettes".into(),
                SwitcherAction::ToggleTheme,
            ));
        }
        if !self.browser.policy().locks_ambient() {
            let on = self.browser.settings.ambient;
            actions.push((
                "sparkles",
                if on {
                    "Pause ambient atmosphere".into()
                } else {
                    "Resume ambient atmosphere".into()
                },
                "Time & weather backdrop · uses only your local clock".into(),
                SwitcherAction::ToggleAmbient,
            ));
        }
        actions.push((
            "keyboard",
            "Keyboard shortcuts".into(),
            "Ctrl+/ or F1 · Every shortcut at a glance".into(),
            SwitcherAction::ShowShortcuts,
        ));
        for (icon, title, subtitle, action) in actions {
            if matches(&format!("{title} {subtitle}")) {
                items.push(SwitcherItem {
                    icon,
                    title,
                    subtitle,
                    kind: "Action",
                    action,
                });
            }
        }

        if !tokens.is_empty() && !query.is_empty() {
            items.sort_by_key(|item| {
                let t = item.title.to_lowercase();
                if t.starts_with(&query) {
                    0
                } else if t.contains(&query) {
                    1
                } else if tokens.iter().all(|tok| t.contains(tok)) {
                    2
                } else {
                    3
                }
            });
        }
        items.truncate(10);
        items
    }

    fn draw_find_bar(&mut self, ctx: &Context) {
        if !self.find_open {
            return;
        }
        let card = self.last_content_rect;
        if !card.is_positive() {
            return;
        }
        let theme = self.theme.clone();
        let glass = theme.is_glass();
        let width = 396.0_f32.min((card.width() - 24.0).max(260.0));
        let height = 44.0;
        let pos = Pos2::new(card.right() - 14.0 - width, card.top() + 16.0);
        let input_id = find_id();
        let matches_len = self.find_matches.len();
        let current = if matches_len == 0 {
            0
        } else {
            self.find_current.min(matches_len - 1) + 1
        };
        let query_empty = self.find_query.trim().is_empty();
        let count_text = if query_empty {
            String::new()
        } else if matches_len == 0 {
            "No matches".to_string()
        } else {
            format!("{current} / {matches_len}")
        };
        let count_color = if matches_len == 0 && !query_empty {
            theme.warm
        } else {
            theme.muted
        };
        let has_matches = matches_len > 0;
        let focus_req = self.find_focus_request;
        self.find_focus_request = false;
        let select_all = self.find_select_all;
        self.find_select_all = false;
        let find_focused = focus_req || ctx.memory(|m| m.has_focus(input_id));
        let (enter_pressed, shift_down, escape_pressed) = ctx.input(|i| {
            (
                i.key_pressed(Key::Enter),
                i.modifiers.shift,
                i.key_pressed(Key::Escape),
            )
        });
        let mut query_buf = std::mem::take(&mut self.find_query);
        let mut prev_clicked = false;
        let mut next_clicked = false;
        let mut close_clicked = false;
        let mut refocus = false;
        egui::Area::new(Id::new("find-bar-area"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let p = ui.painter().clone();
                let vintage = theme.is_vintage();
                let panel_r = if vintage {
                    5.0
                } else if glass {
                    15.0
                } else {
                    12.0
                };
                let fill = if glass {
                    with_alpha(
                        mix(theme.surface, theme.accent_soft, 0.18),
                        if theme.dark { 238 } else { 236 },
                    )
                } else if vintage {
                    mix(theme.surface, theme.bg, 0.22)
                } else {
                    theme.surface
                };
                let border = if vintage {
                    with_alpha(mix(theme.border, theme.text, 0.25), 225)
                } else if glass {
                    with_alpha(theme.highlight, 185)
                } else {
                    with_alpha(theme.border, 220)
                };
                paint_panel(&p, rect, panel_r, fill, border, 0.85, &theme);
                let pad = 8.0;
                paint_icon(
                    &p,
                    Rect::from_center_size(
                        Pos2::new(rect.left() + pad + 11.0, rect.center().y),
                        Vec2::splat(15.0),
                    ),
                    "search",
                    if vintage {
                        theme.warm
                    } else {
                        with_alpha(theme.muted, 215)
                    },
                );
                let close_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - pad - 14.0, rect.center().y),
                    Vec2::new(28.0, 28.0),
                );
                let next_rect = Rect::from_center_size(
                    Pos2::new(close_rect.left() - 2.0 - 14.0, rect.center().y),
                    Vec2::new(28.0, 28.0),
                );
                let prev_rect = Rect::from_center_size(
                    Pos2::new(next_rect.left() - 14.0, rect.center().y),
                    Vec2::new(28.0, 28.0),
                );
                let count_right = prev_rect.left() - 6.0;
                if !count_text.is_empty() {
                    let cg = make_galley(
                        ui.ctx(),
                        &count_text,
                        if vintage { 10.6 } else { 11.6 },
                        if vintage { mono_font() } else { sans(600) },
                        count_color,
                        82.0,
                        1,
                        Align::RIGHT,
                        0.0,
                        None,
                    );
                    p.galley(
                        Pos2::new(
                            count_right - cg.size().x,
                            rect.center().y - cg.size().y * 0.5,
                        ),
                        cg,
                        count_color,
                    );
                }
                let text_left = rect.left() + pad + 27.0;
                let text_right = if count_text.is_empty() {
                    prev_rect.left() - 8.0
                } else {
                    count_right - 82.0
                };
                let text_rect = Rect::from_min_max(
                    Pos2::new(text_left, rect.top() + 7.0),
                    Pos2::new(text_right.max(text_left + 40.0), rect.bottom() - 7.0),
                );
                let old_clip = ui.clip_rect();
                ui.set_clip_rect(old_clip.intersect(rect));
                let input_font = if vintage {
                    FontId::new(16.4, serif_for(&theme, 600, false))
                } else {
                    FontId::new(13.6, sans(500))
                };
                let hint_font = if vintage {
                    FontId::new(15.4, serif_for(&theme, 500, true))
                } else {
                    FontId::new(13.6, sans(500))
                };
                let resp = ui.put(
                    text_rect,
                    TextEdit::singleline(&mut query_buf)
                        .id(input_id)
                        .frame(false)
                        .font(input_font)
                        .text_color(theme.text)
                        .hint_text(
                            RichText::new(if vintage {
                                "Find in this folio…"
                            } else {
                                "Find in page"
                            })
                            .font(hint_font)
                            .color(with_alpha(theme.muted, 190)),
                        )
                        .margin(Margin::symmetric(0, if vintage { 3 } else { 5 }))
                        .desired_width(text_rect.width()),
                );
                ui.set_clip_rect(old_clip);
                if focus_req {
                    resp.request_focus();
                }
                if select_all {
                    if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), input_id) {
                        let n = query_buf.chars().count();
                        st.cursor
                            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(n),
                            )));
                        st.store(ui.ctx(), input_id);
                    }
                }
                if chrome_icon_btn(
                    ui,
                    prev_rect,
                    Id::new("find-prev"),
                    "chevron-up",
                    "Previous match  Shift+Enter",
                    has_matches,
                    false,
                    &theme,
                    15.0,
                ) {
                    prev_clicked = true;
                }
                if chrome_icon_btn(
                    ui,
                    next_rect,
                    Id::new("find-next"),
                    "chevron-down",
                    "Next match  Enter",
                    has_matches,
                    false,
                    &theme,
                    15.0,
                ) {
                    next_clicked = true;
                }
                if chrome_icon_btn(
                    ui,
                    close_rect,
                    Id::new("find-close"),
                    "x",
                    "Close find  Esc",
                    true,
                    false,
                    &theme,
                    14.0,
                ) {
                    close_clicked = true;
                }
                let clicked_inside = ui.input(|i| {
                    i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .map(|pt| rect.contains(pt))
                            .unwrap_or(false)
                });
                if clicked_inside && !close_clicked {
                    refocus = true;
                }
            });
        self.find_query = query_buf;
        if close_clicked || (escape_pressed && find_focused) {
            self.close_find(ctx);
            return;
        }
        if prev_clicked {
            self.step_find(ctx, -1);
            refocus = true;
        }
        if next_clicked {
            self.step_find(ctx, 1);
            refocus = true;
        }
        if find_focused && enter_pressed {
            self.step_find(ctx, if shift_down { -1 } else { 1 });
            refocus = true;
        }
        if refocus {
            self.find_focus_request = true;
            ctx.request_repaint();
        }
    }

    fn draw_quick_switcher(&mut self, ctx: &Context) {
        if !self.switcher_open {
            return;
        }
        let theme = self.theme.clone();
        let glass = theme.is_glass();
        let vintage = theme.is_vintage();
        let screen = ctx.screen_rect();
        let width = if vintage { 610.0_f32 } else { 580.0_f32 }
            .min((screen.width() - 32.0).max(320.0))
            .max(320.0);
        let x = screen.center().x - width * 0.5;
        let y = screen.top() + 84.0;
        let items = self.switcher_items();
        let row_h = if vintage { 46.0 } else { 44.0 };
        let pad = 10.0;
        let input_h = if vintage { 50.0 } else { 46.0 };
        let list_h = if items.is_empty() {
            34.0
        } else {
            items.len() as f32 * row_h
        };
        let total_h = pad * 2.0 + input_h + 8.0 + list_h;
        let panel_rect = Rect::from_min_size(
            Pos2::new(x.max(screen.left() + 8.0), y),
            Vec2::new(width, total_h),
        );
        let input_id = Id::new("quick-switcher-input");

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close_switcher(ctx);
            return;
        }
        let mut chosen: Option<SwitcherAction> = None;
        if !items.is_empty() {
            let mut selected = self.switcher_selected.min(items.len() - 1);
            if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                selected = (selected + 1) % items.len();
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                selected = (selected + items.len() - 1) % items.len();
            }
            self.switcher_selected = selected;
            if ctx.input(|i| i.key_pressed(Key::Enter)) {
                chosen = Some(items[selected].action.clone());
            }
        } else {
            self.switcher_selected = 0;
        }

        let _ = egui::Area::new(Id::new("quick-switcher-area"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (full, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(
                    full,
                    0.0,
                    Color32::from_black_alpha(if vintage {
                        if theme.dark {
                            108
                        } else {
                            78
                        }
                    } else if theme.dark {
                        84
                    } else {
                        40
                    }),
                );
                let rect = panel_rect;
                let panel_r = if vintage {
                    6.0
                } else if glass {
                    22.0
                } else {
                    16.0
                };
                let fill = if glass {
                    with_alpha(
                        mix(theme.surface, theme.accent_soft, 0.28),
                        if theme.dark { 244 } else { 240 },
                    )
                } else if vintage {
                    mix(theme.surface, theme.bg, 0.22)
                } else {
                    theme.surface
                };
                let border = if vintage {
                    with_alpha(mix(theme.border, theme.text, 0.25), 230)
                } else if glass {
                    with_alpha(theme.highlight, 175)
                } else {
                    with_alpha(theme.border, 220)
                };
                paint_panel(&p, rect, panel_r, fill, border, 1.4, &theme);
                let input_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + pad, rect.top() + pad),
                    Vec2::new(width - 2.0 * pad, input_h),
                );
                paint_icon(
                    &p,
                    Rect::from_center_size(
                        Pos2::new(input_rect.left() + 20.0, input_rect.center().y),
                        Vec2::splat(18.0),
                    ),
                    "search",
                    if vintage {
                        theme.warm
                    } else {
                        with_alpha(theme.muted, 210)
                    },
                );
                let text_rect = Rect::from_min_max(
                    Pos2::new(input_rect.left() + 40.0, input_rect.top()),
                    Pos2::new(input_rect.right() - 12.0, input_rect.bottom()),
                );
                let old_clip = ui.clip_rect();
                ui.set_clip_rect(old_clip.intersect(input_rect));
                let input_font = if vintage {
                    FontId::new(18.0, serif_for(&theme, 600, false))
                } else {
                    FontId::new(15.0, sans(500))
                };
                let hint_font = if vintage {
                    FontId::new(16.5, serif_for(&theme, 500, true))
                } else {
                    FontId::new(15.0, sans(500))
                };
                let resp = ui.put(
                    text_rect,
                    TextEdit::singleline(&mut self.switcher_query)
                        .id(input_id)
                        .frame(false)
                        .font(input_font)
                        .text_color(theme.text)
                        .hint_text(
                            RichText::new(if vintage {
                                "Search the archive — tabs, spaces, pages & commands…"
                            } else {
                                "Search tabs, spaces, pages and actions…"
                            })
                            .font(hint_font)
                            .color(with_alpha(theme.muted, 185)),
                        )
                        .margin(Margin::symmetric(0, if vintage { 7 } else { 8 }))
                        .desired_width(text_rect.width()),
                );
                ui.set_clip_rect(old_clip);
                if self.switcher_focus_request {
                    resp.request_focus();
                    self.switcher_focus_request = false;
                }
                if self.switcher_query != self.switcher_last_query {
                    self.switcher_last_query = self.switcher_query.clone();
                    self.switcher_selected = 0;
                }
                let divider_y = input_rect.bottom() + 4.0;
                if vintage {
                    let cx = rect.center().x;
                    let col = with_alpha(mix(theme.warm, theme.border, 0.45), 170);
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + pad, divider_y),
                            Pos2::new(cx - 7.0, divider_y),
                        ],
                        Stroke::new(0.9_f32, col),
                    );
                    p.line_segment(
                        [
                            Pos2::new(cx + 7.0, divider_y),
                            Pos2::new(rect.right() - pad, divider_y),
                        ],
                        Stroke::new(0.9_f32, col),
                    );
                    p.add(Shape::convex_polygon(
                        vec![
                            Pos2::new(cx, divider_y - 3.0),
                            Pos2::new(cx + 3.0, divider_y),
                            Pos2::new(cx, divider_y + 3.0),
                            Pos2::new(cx - 3.0, divider_y),
                        ],
                        theme.accent,
                        Stroke::NONE,
                    ));
                } else {
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + pad, divider_y),
                            Pos2::new(rect.right() - pad, divider_y),
                        ],
                        Stroke::new(1.0_f32, with_alpha(theme.border, 140)),
                    );
                }
                if items.is_empty() {
                    let g = make_galley(
                        ui.ctx(),
                        if vintage {
                            "Nothing in the archive matches that."
                        } else {
                            "No matching tabs, spaces or pages."
                        },
                        if vintage { 15.5 } else { 13.0 },
                        if vintage {
                            serif_for(&theme, 500, true)
                        } else {
                            sans(500)
                        },
                        with_alpha(theme.muted, 220),
                        width - 2.0 * pad,
                        1,
                        Align::LEFT,
                        0.0,
                        None,
                    );
                    p.galley(
                        Pos2::new(rect.left() + pad + 6.0, divider_y + 10.0),
                        g,
                        theme.muted,
                    );
                } else {
                    for (i, item) in items.iter().enumerate() {
                        let row = Rect::from_min_size(
                            Pos2::new(rect.left() + pad, divider_y + 4.0 + i as f32 * row_h),
                            Vec2::new(width - 2.0 * pad, row_h - 2.0),
                        );
                        let id = Id::new(("switcher-row", i));
                        let resp = ui.interact(row, id, Sense::click());
                        let selected = i == self.switcher_selected;
                        let sel_title = if theme.dark {
                            theme.text
                        } else {
                            Color32::from_rgb(0xF4, 0xEA, 0xD4)
                        };
                        let sel_muted = if theme.dark {
                            theme.muted
                        } else {
                            Color32::from_rgb(0xCF, 0xC0, 0xA0)
                        };
                        let sel_gold = if theme.dark { theme.warm } else { theme.warm };
                        if selected {
                            let rr = if vintage {
                                4.0
                            } else if glass {
                                12.0
                            } else {
                                10.0
                            };
                            if vintage {
                                let top = if theme.dark {
                                    mix(theme.surface2, theme.accent_soft, 0.45)
                                } else {
                                    Color32::from_rgb(0x23, 0x35, 0x2E)
                                };
                                let bottom = if theme.dark {
                                    mix(theme.surface2, theme.bg, 0.25)
                                } else {
                                    Color32::from_rgb(0x17, 0x25, 0x21)
                                };
                                paint_rounded_gradient(&p, row, rr, top, bottom);
                                p.rect_stroke(
                                    row,
                                    CornerRadius::same(rr as u8),
                                    Stroke::new(1.0_f32, with_alpha(theme.warm, 155)),
                                    StrokeKind::Inside,
                                );
                                p.rect_stroke(
                                    row.shrink(2.4),
                                    CornerRadius::same(2),
                                    Stroke::new(
                                        0.7_f32,
                                        with_alpha(theme.warm, if theme.dark { 55 } else { 70 }),
                                    ),
                                    StrokeKind::Inside,
                                );
                            } else {
                                p.rect_filled(
                                    row,
                                    CornerRadius::same(rr as u8),
                                    if glass {
                                        with_alpha(
                                            mix(theme.surface, theme.accent_soft, 0.78),
                                            if theme.dark { 215 } else { 228 },
                                        )
                                    } else {
                                        mix(theme.accent_soft, theme.surface, 0.22)
                                    },
                                );
                                if glass {
                                    paint_glass_rim(&p, row, rr, &theme, 0.65);
                                }
                            }
                        } else if resp.hovered() {
                            let rr = if vintage {
                                4.0
                            } else if glass {
                                12.0
                            } else {
                                10.0
                            };
                            p.rect_filled(
                                row,
                                CornerRadius::same(rr as u8),
                                if vintage {
                                    with_alpha(theme.surface2, if theme.dark { 130 } else { 150 })
                                } else if glass {
                                    with_alpha(Color32::WHITE, if theme.dark { 22 } else { 72 })
                                } else {
                                    with_alpha(theme.surface2, 200)
                                },
                            );
                        }
                        let icon_box = Rect::from_center_size(
                            Pos2::new(row.left() + 23.0, row.center().y),
                            Vec2::splat(26.0),
                        );
                        let icon_box_r = if vintage { 3 } else { 8 };
                        p.rect_filled(
                            icon_box,
                            CornerRadius::same(icon_box_r),
                            if vintage {
                                if selected {
                                    if theme.dark {
                                        with_alpha(theme.warm, 46)
                                    } else {
                                        with_alpha(theme.warm, 44)
                                    }
                                } else {
                                    with_alpha(theme.surface2, 170)
                                }
                            } else if selected {
                                theme.accent_soft
                            } else {
                                theme.surface2
                            },
                        );
                        if vintage && !selected {
                            p.rect_stroke(
                                icon_box,
                                CornerRadius::same(icon_box_r),
                                Stroke::new(0.8_f32, with_alpha(theme.border, 150)),
                                StrokeKind::Inside,
                            );
                        }
                        paint_icon(
                            &p,
                            Rect::from_center_size(icon_box.center(), Vec2::splat(15.0)),
                            item.icon,
                            if vintage && selected {
                                sel_gold
                            } else {
                                theme.accent
                            },
                        );
                        let title_col = if selected && vintage {
                            sel_title
                        } else {
                            theme.text
                        };
                        let title_g = truncate_galley(
                            ui.ctx(),
                            &item.title,
                            if vintage { 17.0 } else { 14.0 },
                            if vintage {
                                serif_for(&theme, 600, false)
                            } else {
                                sans(600)
                            },
                            title_col,
                            row.width() - 140.0,
                        );
                        p.galley(
                            Pos2::new(
                                row.left() + 48.0,
                                row.center().y - if vintage { 17.5 } else { 16.0 },
                            ),
                            title_g,
                            title_col,
                        );
                        let sub_col = if selected && vintage {
                            sel_muted
                        } else {
                            with_alpha(theme.muted, 225)
                        };
                        let sub_g = truncate_galley(
                            ui.ctx(),
                            &item.subtitle,
                            if vintage { 12.6 } else { 11.8 },
                            if vintage {
                                serif_for(&theme, 500, true)
                            } else {
                                sans(400)
                            },
                            sub_col,
                            row.width() - 140.0,
                        );
                        p.galley(
                            Pos2::new(
                                row.left() + 48.0,
                                row.center().y + if vintage { 2.0 } else { 3.0 },
                            ),
                            sub_g,
                            sub_col,
                        );
                        let kind_col = if selected && vintage {
                            sel_gold
                        } else {
                            with_alpha(theme.muted, 190)
                        };
                        let kind_label = if vintage {
                            item.kind.to_uppercase()
                        } else {
                            item.kind.to_string()
                        };
                        let kind_g = make_galley(
                            ui.ctx(),
                            &kind_label,
                            if vintage { 8.3 } else { 10.0 },
                            if vintage {
                                caps_font(&theme, 600)
                            } else {
                                sans(600)
                            },
                            kind_col,
                            100.0,
                            1,
                            Align::RIGHT,
                            if vintage { 0.9 } else { 0.3 },
                            None,
                        );
                        p.galley(
                            Pos2::new(
                                row.right() - 10.0 - kind_g.size().x,
                                row.center().y - kind_g.size().y * 0.5,
                            ),
                            kind_g,
                            kind_col,
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            chosen = Some(item.action.clone());
                        }
                    }
                }
            });

        if let Some(action) = chosen {
            self.execute_switcher_action(ctx, action);
            return;
        }
        if ctx.input(|i| i.pointer.any_click()) {
            if let Some(pt) = ctx.input(|i| i.pointer.interact_pos()) {
                if !panel_rect.contains(pt) {
                    self.close_switcher(ctx);
                }
            }
        }
    }

    fn draw_shortcuts_overlay(&mut self, ctx: &Context) {
        if !self.shortcuts_open {
            return;
        }
        let screen = ctx.screen_rect();
        let theme = self.theme.clone();
        let glass = theme.is_glass();
        let vintage = theme.is_vintage();
        let compact = screen.height() < 640.0;
        let row_h = if compact { 25.0 } else { 29.0 };
        let total_h: f32 =
            (if compact { 536.0_f32 } else { 600.0_f32 }).min(screen.height() - 20.0);
        let width = 800.0_f32.min(screen.width() - 48.0);

        let nav_rows: &[(&str, &str)] = &[
            ("Ctrl+L / Ctrl+K", "Focus the address bar"),
            ("Ctrl+R / F5", "Reload the current page"),
            ("Alt+Left / Alt+Right", "Back / forward"),
            ("Ctrl+F", "Find in page · Enter for next"),
            ("Ctrl+D", "Bookmark this page"),
            ("F11", "Toggle full screen"),
            ("Esc", "Cancel editing or close overlays"),
        ];
        let tab_rows: &[(&str, &str)] = &[
            ("Ctrl+T", "Open a new tab"),
            ("Ctrl+Shift+T", "Reopen the last closed tab"),
            ("Ctrl+W", "Close the current tab"),
            ("Ctrl+Tab / Shift+Tab", "Cycle tabs in this space"),
            ("Ctrl+1..9", "Jump to tab 1 through 9"),
            ("Ctrl+B", "Collapse or expand the sidebar"),
        ];
        let tool_rows: &[(&str, &str)] = &[
            ("Ctrl+P", "Quick switcher: jump anywhere"),
            ("Ctrl+/ or F1", "Open this shortcut sheet"),
            ("Up / Down", "Move through suggestions / results"),
            ("Enter", "Open the highlighted suggestion"),
            ("Shift+Enter", "Step to the previous find match"),
            ("Esc", "Close any overlay or menu"),
        ];

        let mut close_requested = false;
        egui::Area::new(Id::new("shortcuts-overlay"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(
                    rect,
                    0.0,
                    Color32::from_black_alpha(if vintage {
                        if theme.dark {
                            132
                        } else {
                            96
                        }
                    } else if theme.dark {
                        128
                    } else {
                        78
                    }),
                );
                let panel = Rect::from_center_size(rect.center(), Vec2::new(width, total_h));
                let panel_r = if vintage {
                    6.0
                } else if glass {
                    24.0
                } else {
                    18.0
                };
                let fill = if glass {
                    with_alpha(
                        mix(theme.surface, theme.accent_soft, 0.26),
                        if theme.dark { 250 } else { 247 },
                    )
                } else if vintage {
                    mix(theme.surface, theme.bg, 0.22)
                } else {
                    theme.surface
                };
                let border = if vintage {
                    with_alpha(mix(theme.border, theme.text, 0.25), 230)
                } else if glass {
                    with_alpha(theme.highlight, 190)
                } else {
                    with_alpha(theme.border, 225)
                };
                paint_panel(&p, panel, panel_r, fill, border, 1.25, &theme);

                let pad = 26.0;
                // Header.
                let header_top = panel.top() + 22.0;
                let icon_box = Rect::from_min_size(
                    Pos2::new(panel.left() + pad, header_top + 2.0),
                    Vec2::splat(38.0),
                );
                if vintage {
                    paint_rounded_gradient(
                        &p,
                        icon_box,
                        4.0,
                        mix(theme.accent, Color32::WHITE, 0.10),
                        mix(theme.accent, theme.text, 0.12),
                    );
                    p.rect_stroke(
                        icon_box,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, with_alpha(theme.warm, 180)),
                        StrokeKind::Inside,
                    );
                    p.rect_stroke(
                        icon_box.shrink(2.8),
                        CornerRadius::same(2),
                        Stroke::new(0.75_f32, with_alpha(theme.on_accent, 70)),
                        StrokeKind::Inside,
                    );
                } else if glass {
                    paint_rounded_gradient(
                        &p,
                        icon_box,
                        12.0,
                        mix(theme.accent_soft, Color32::WHITE, 0.15),
                        theme.accent_soft,
                    );
                    paint_glass_rim(&p, icon_box, 12.0, &theme, 0.65);
                } else {
                    p.rect_filled(icon_box, CornerRadius::same(12), theme.accent_soft);
                }
                paint_icon(
                    &p,
                    Rect::from_center_size(icon_box.center(), Vec2::splat(19.0)),
                    "keyboard",
                    if vintage {
                        theme.on_accent
                    } else {
                        theme.accent
                    },
                );
                let title_g = make_galley(
                    ui.ctx(),
                    "Keyboard shortcuts",
                    if vintage { 35.0 } else { 29.0 },
                    serif_for(&theme, if vintage { 600 } else { 500 }, false),
                    theme.text,
                    width - 150.0,
                    1,
                    Align::LEFT,
                    if vintage { 0.2 } else { 0.0 },
                    None,
                );
                p.galley(
                    Pos2::new(
                        panel.left() + pad + 52.0,
                        header_top - if vintage { 7.0 } else { 3.0 },
                    ),
                    title_g,
                    theme.text,
                );
                let sub_g = make_galley(
                    ui.ctx(),
                    if vintage {
                        "An index of keys for the archive."
                    } else {
                        "Move through Aura without leaving the keyboard."
                    },
                    if vintage { 15.0 } else { 12.8 },
                    if vintage {
                        serif_for(&theme, 500, true)
                    } else {
                        sans(500)
                    },
                    with_alpha(theme.muted, 235),
                    width - 150.0,
                    1,
                    Align::LEFT,
                    0.0,
                    None,
                );
                p.galley(
                    Pos2::new(panel.left() + pad + 52.0, header_top + 29.0),
                    sub_g,
                    theme.muted,
                );
                let close_rect = Rect::from_center_size(
                    Pos2::new(panel.right() - pad - 15.0, header_top + 16.0),
                    Vec2::new(30.0, 30.0),
                );
                if chrome_icon_btn(
                    ui,
                    close_rect,
                    Id::new("shortcuts-close"),
                    "x",
                    "Close  Esc",
                    true,
                    false,
                    &theme,
                    15.0,
                ) {
                    close_requested = true;
                }
                let divider_y = header_top + 58.0;
                if vintage {
                    let cx = panel.center().x;
                    let col = with_alpha(mix(theme.warm, theme.border, 0.42), 165);
                    p.line_segment(
                        [
                            Pos2::new(panel.left() + pad, divider_y),
                            Pos2::new(cx - 7.0, divider_y),
                        ],
                        Stroke::new(0.95_f32, col),
                    );
                    p.line_segment(
                        [
                            Pos2::new(cx + 7.0, divider_y),
                            Pos2::new(panel.right() - pad, divider_y),
                        ],
                        Stroke::new(0.95_f32, col),
                    );
                    p.add(Shape::convex_polygon(
                        vec![
                            Pos2::new(cx, divider_y - 3.2),
                            Pos2::new(cx + 3.2, divider_y),
                            Pos2::new(cx, divider_y + 3.2),
                            Pos2::new(cx - 3.2, divider_y),
                        ],
                        theme.accent,
                        Stroke::NONE,
                    ));
                } else {
                    p.line_segment(
                        [
                            Pos2::new(panel.left() + pad, divider_y),
                            Pos2::new(panel.right() - pad, divider_y),
                        ],
                        Stroke::new(1.0_f32, with_alpha(theme.border, 150)),
                    );
                }

                let col_gap = 26.0;
                let col_w = (width - 2.0 * pad - col_gap) * 0.5;
                let left_x = panel.left() + pad;
                let right_x = left_x + col_w + col_gap;
                let content_y = divider_y + 16.0;
                let key_col_w = 148.0;

                fn group(
                    ctx: &Context,
                    p: &egui::Painter,
                    theme: &ChromeTheme,
                    glass: bool,
                    x: f32,
                    mut y: f32,
                    col_w: f32,
                    key_col_w: f32,
                    row_h: f32,
                    title: &str,
                    rows: &[(&str, &str)],
                ) -> f32 {
                    let tg = make_galley(
                        ctx,
                        &title.to_uppercase(),
                        if theme.is_vintage() { 9.4 } else { 10.2 },
                        if theme.is_vintage() {
                            caps_font(theme, 700)
                        } else {
                            sans(700)
                        },
                        with_alpha(theme.accent, 235),
                        col_w,
                        1,
                        Align::LEFT,
                        if theme.is_vintage() { 1.35 } else { 0.85 },
                        None,
                    );
                    p.galley(Pos2::new(x, y + 2.0), tg, theme.accent);
                    y += 22.0;
                    for (keys, label) in rows {
                        let kg = make_galley(
                            ctx,
                            keys,
                            if theme.is_vintage() { 9.8 } else { 10.6 },
                            if theme.is_vintage() {
                                mono_font()
                            } else {
                                sans(600)
                            },
                            with_alpha(theme.text, 228),
                            key_col_w - 8.0,
                            1,
                            Align::LEFT,
                            0.0,
                            None,
                        );
                        let pill_w = (kg.size().x + 16.0).min(key_col_w - 8.0);
                        let pill_h = 21.0;
                        let pill = Rect::from_min_size(
                            Pos2::new(x, y + (row_h - pill_h) * 0.5),
                            Vec2::new(pill_w, pill_h),
                        );
                        let key_r = if theme.is_vintage() { 3.0 } else { 6.0 };
                        let pill_fill = if theme.is_vintage() {
                            mix(theme.surface2, theme.bg, 0.20)
                        } else if glass {
                            with_alpha(theme.surface, if theme.dark { 190 } else { 205 })
                        } else {
                            theme.surface2
                        };
                        p.rect_filled(pill, CornerRadius::same(key_r as u8), pill_fill);
                        p.rect_stroke(
                            pill,
                            CornerRadius::same(key_r as u8),
                            Stroke::new(
                                if theme.is_vintage() { 1.0_f32 } else { 1.0_f32 },
                                if theme.is_vintage() {
                                    with_alpha(mix(theme.border, theme.text, 0.3), 200)
                                } else if glass {
                                    with_alpha(theme.highlight, 140)
                                } else {
                                    with_alpha(theme.border, 190)
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        p.galley(
                            Pos2::new(pill.left() + 8.0, pill.center().y - kg.size().y * 0.5),
                            kg,
                            theme.text,
                        );
                        let lg = truncate_galley(
                            ctx,
                            label,
                            if theme.is_vintage() { 14.6 } else { 12.4 },
                            if theme.is_vintage() {
                                serif_for(theme, 600, false)
                            } else {
                                sans(500)
                            },
                            with_alpha(theme.text, 230),
                            (col_w - key_col_w).max(40.0),
                        );
                        p.galley(
                            Pos2::new(x + key_col_w, y + (row_h - lg.size().y) * 0.5),
                            lg,
                            theme.text,
                        );
                        y += row_h;
                    }
                    y
                }

                let mut left_y = content_y;
                left_y = group(
                    ui.ctx(),
                    &p,
                    &theme,
                    glass,
                    left_x,
                    left_y,
                    col_w,
                    key_col_w,
                    row_h,
                    "Navigation & page",
                    nav_rows,
                );
                left_y += 14.0;
                let _ = group(
                    ui.ctx(),
                    &p,
                    &theme,
                    glass,
                    left_x,
                    left_y,
                    col_w,
                    key_col_w,
                    row_h,
                    "Tabs & spaces",
                    tab_rows,
                );

                let mut right_y = content_y;
                right_y = group(
                    ui.ctx(),
                    &p,
                    &theme,
                    glass,
                    right_x,
                    right_y,
                    col_w,
                    key_col_w,
                    row_h,
                    "Tools & overlays",
                    tool_rows,
                );
                right_y += 14.0;
                let tip = Rect::from_min_size(Pos2::new(right_x, right_y), Vec2::new(col_w, 92.0));
                if vintage {
                    paint_rounded_gradient(
                        &p,
                        tip,
                        5.0,
                        mix(theme.surface, theme.accent_soft, 0.55),
                        mix(theme.surface, theme.warm, 0.10),
                    );
                    p.rect_stroke(
                        tip,
                        CornerRadius::same(5),
                        Stroke::new(1.0_f32, with_alpha(theme.warm, 155)),
                        StrokeKind::Inside,
                    );
                    p.rect_stroke(
                        tip.shrink(2.8),
                        CornerRadius::same(2),
                        Stroke::new(0.8_f32, with_alpha(theme.warm, 64)),
                        StrokeKind::Inside,
                    );
                } else if glass {
                    paint_rounded_gradient(
                        &p,
                        tip,
                        16.0,
                        with_alpha(mix(theme.accent_soft, Color32::WHITE, 0.22), 220),
                        with_alpha(mix(theme.accent_soft, theme.surface, 0.35), 210),
                    );
                    paint_glass_rim(&p, tip, 16.0, &theme, 0.7);
                } else {
                    p.rect_filled(tip, CornerRadius::same(14), theme.accent_soft);
                }
                if !vintage {
                    p.rect_stroke(
                        tip,
                        CornerRadius::same(if glass { 16 } else { 14 }),
                        Stroke::new(1.0_f32, with_alpha(theme.border, 160)),
                        StrokeKind::Inside,
                    );
                }
                let tip_icon = Rect::from_center_size(
                    Pos2::new(tip.left() + 25.0, tip.top() + 25.0),
                    Vec2::splat(if vintage { 18.0 } else { 17.0 }),
                );
                paint_icon(&p, tip_icon, "leaf", theme.accent);
                let tip_title = make_galley(
                    ui.ctx(),
                    "Try Aura Focus",
                    if vintage { 17.0 } else { 13.6 },
                    if vintage {
                        serif_for(&theme, 600, false)
                    } else {
                        sans(700)
                    },
                    theme.text,
                    col_w - 60.0,
                    1,
                    Align::LEFT,
                    0.0,
                    None,
                );
                p.galley(
                    Pos2::new(
                        tip.left() + 42.0,
                        tip.top() + if vintage { 13.0 } else { 16.5 },
                    ),
                    tip_title,
                    theme.text,
                );
                let tip_line = make_galley(
                    ui.ctx(),
                    "25-minute deep-work blocks and gentle breaks, built with AuraUI + TypeLua.",
                    if vintage { 13.2 } else { 11.8 },
                    if vintage {
                        serif_for(&theme, 500, true)
                    } else {
                        sans(400)
                    },
                    if vintage {
                        theme.muted
                    } else {
                        with_alpha(theme.muted, 240)
                    },
                    col_w - 34.0,
                    3,
                    Align::LEFT,
                    0.0,
                    Some(if vintage { 16.0 } else { 16.5 }),
                );
                p.galley(
                    Pos2::new(tip.left() + 17.0, tip.top() + 42.0),
                    tip_line,
                    theme.muted,
                );

                let footer_y = panel.bottom() - 40.0;
                p.line_segment(
                    [
                        Pos2::new(panel.left() + pad, footer_y - 8.0),
                        Pos2::new(panel.right() - pad, footer_y - 8.0),
                    ],
                    Stroke::new(1.0_f32, with_alpha(theme.border, 130)),
                );
                let foot_left = make_galley(
                    ui.ctx(),
                    "Quick switcher: Ctrl+P · Find in page: Ctrl+F",
                    if vintage { 9.8 } else { 11.6 },
                    if vintage { mono_font() } else { sans(500) },
                    with_alpha(theme.muted, 220),
                    width - 220.0,
                    1,
                    Align::LEFT,
                    if vintage { 0.3 } else { 0.0 },
                    None,
                );
                p.galley(
                    Pos2::new(panel.left() + pad, footer_y + 4.0),
                    foot_left,
                    theme.muted,
                );
                let foot_right = make_galley(
                    ui.ctx(),
                    if vintage {
                        "ESC TO CLOSE"
                    } else {
                        "Esc to close"
                    },
                    if vintage { 8.6 } else { 11.6 },
                    if vintage {
                        caps_font(&theme, 600)
                    } else {
                        sans(600)
                    },
                    with_alpha(theme.muted, 220),
                    140.0,
                    1,
                    Align::RIGHT,
                    if vintage { 0.9 } else { 0.0 },
                    None,
                );
                p.galley(
                    Pos2::new(panel.right() - pad - foot_right.size().x, footer_y + 4.0),
                    foot_right,
                    theme.muted,
                );

                let ignore_click = self.shortcuts_ignore_click;
                let clicked_out = !ignore_click
                    && ui.input(|i| {
                        i.pointer.any_click()
                            && i.pointer
                                .interact_pos()
                                .map(|pt| !panel.contains(pt))
                                .unwrap_or(false)
                    });
                if clicked_out && !close_requested {
                    close_requested = true;
                }
            });
        self.shortcuts_ignore_click = false;
        if close_requested {
            self.shortcuts_open = false;
        }
    }

    fn draw_address_suggestions(&mut self, ctx: &Context) {
        if !self.addr_editing {
            self.addr_dropdown_rect = Rect::NOTHING;
            return;
        }
        let q = self.addr_text.trim().to_string();
        if q.is_empty() || !self.addr_pill_rect.is_positive() {
            self.addr_dropdown_rect = Rect::NOTHING;
            return;
        }
        let items = self.compute_suggestions(&q);
        let theme = self.theme.clone();
        let vintage = theme.is_vintage();
        let anchor = self.addr_pill_rect;
        let width = anchor.width().max(360.0);
        let row_h = if vintage { 48.0 } else { 46.0 };
        let pad = 6.0;
        let height = pad * 2.0 + items.len() as f32 * row_h;
        let pos = Pos2::new(anchor.left(), anchor.bottom() + 7.0);
        let selected_idx = self.addr_sugg_selected;
        let mut chosen: Option<String> = None;
        egui::Area::new(Id::new("addr-suggest-area"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let p = ui.painter().clone();
                let glass = theme.is_glass();
                let panel_r = if vintage {
                    5.0
                } else if glass {
                    20.0
                } else {
                    16.0
                };
                let panel_fill = if glass {
                    with_alpha(
                        mix(theme.surface, theme.accent_soft, 0.20),
                        if theme.dark { 232 } else { 226 },
                    )
                } else if vintage {
                    mix(theme.surface, theme.bg, 0.22)
                } else {
                    theme.surface
                };
                paint_panel(
                    &p,
                    rect,
                    panel_r,
                    panel_fill,
                    if vintage {
                        with_alpha(mix(theme.border, theme.text, 0.25), 230)
                    } else if glass {
                        with_alpha(theme.highlight, 170)
                    } else {
                        with_alpha(theme.border, 220)
                    },
                    if vintage { 0.9 } else { 1.05 },
                    &theme,
                );
                let row_r = if vintage {
                    3.0
                } else if glass {
                    13.0
                } else {
                    10.0
                };
                let row_cr = CornerRadius::same(row_r as u8);
                for (i, item) in items.iter().enumerate() {
                    let row = Rect::from_min_size(
                        Pos2::new(rect.left() + pad, rect.top() + pad + i as f32 * row_h),
                        Vec2::new(width - 2.0 * pad, row_h - 2.0),
                    );
                    let id = Id::new(("addr-sugg", i, item.kind as u8));
                    let resp = ui.interact(row, id, Sense::click());
                    let selected = selected_idx == Some(i);
                    let sel_title = if theme.dark {
                        theme.text
                    } else {
                        Color32::from_rgb(0xF4, 0xEA, 0xD4)
                    };
                    let sel_muted = if theme.dark {
                        theme.muted
                    } else {
                        Color32::from_rgb(0xCF, 0xC0, 0xA0)
                    };
                    if selected {
                        if vintage {
                            let top = if theme.dark {
                                mix(theme.surface2, theme.accent_soft, 0.45)
                            } else {
                                Color32::from_rgb(0x23, 0x35, 0x2E)
                            };
                            let bottom = if theme.dark {
                                mix(theme.surface2, theme.bg, 0.25)
                            } else {
                                Color32::from_rgb(0x17, 0x25, 0x21)
                            };
                            paint_rounded_gradient(&p, row, row_r, top, bottom);
                            p.rect_stroke(
                                row,
                                row_cr,
                                Stroke::new(1.0_f32, with_alpha(theme.warm, 155)),
                                StrokeKind::Inside,
                            );
                            p.rect_stroke(
                                row.shrink(2.4),
                                CornerRadius::same(2),
                                Stroke::new(0.7_f32, with_alpha(theme.warm, 62)),
                                StrokeKind::Inside,
                            );
                        } else {
                            p.rect_filled(
                                row,
                                row_cr,
                                if glass {
                                    with_alpha(
                                        mix(theme.surface, theme.accent_soft, 0.75),
                                        if theme.dark { 210 } else { 225 },
                                    )
                                } else {
                                    mix(theme.accent_soft, theme.surface, 0.25)
                                },
                            );
                            if glass {
                                paint_glass_rim(&p, row, row_r, &theme, 0.65);
                            }
                        }
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    } else if resp.hovered() {
                        p.rect_filled(
                            row,
                            row_cr,
                            if vintage {
                                with_alpha(theme.surface2, if theme.dark { 130 } else { 150 })
                            } else if glass {
                                with_alpha(Color32::WHITE, if theme.dark { 30 } else { 96 })
                            } else {
                                mix(theme.surface2, theme.accent_soft, 0.25)
                            },
                        );
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let icon_tint = if selected && vintage {
                        if theme.dark {
                            theme.warm
                        } else {
                            Color32::from_rgb(0xD9, 0xB1, 0x6C)
                        }
                    } else {
                        match item.kind {
                            SuggKind::History => theme.muted,
                            SuggKind::Bookmark => theme.accent,
                            SuggKind::Search => theme.accent,
                            SuggKind::Open => theme.accent,
                        }
                    };
                    let (icon, _) = match item.kind {
                        SuggKind::History => ("clock", theme.muted),
                        SuggKind::Bookmark => ("bookmark", theme.accent),
                        SuggKind::Search => ("search", theme.accent),
                        SuggKind::Open => ("globe", theme.accent),
                    };
                    paint_icon(
                        &p,
                        Rect::from_center_size(
                            Pos2::new(row.left() + 23.0, row.center().y),
                            Vec2::splat(if vintage { 16.0 } else { 17.0 }),
                        ),
                        icon,
                        icon_tint,
                    );
                    let title = sanitize_title(&item.title);
                    let title_col = if selected && vintage {
                        sel_title
                    } else {
                        theme.text
                    };
                    let tg = truncate_galley(
                        ui.ctx(),
                        &title,
                        if vintage { 17.2 } else { 13.8 },
                        if vintage {
                            serif_for(&theme, 600, false)
                        } else {
                            sans(600)
                        },
                        title_col,
                        row.width() - 58.0,
                    );
                    p.galley(
                        Pos2::new(
                            row.left() + 44.0,
                            row.center().y - if vintage { 17.5 } else { 17.0 },
                        ),
                        tg,
                        title_col,
                    );
                    let detail = display_url(&item.detail);
                    let detail_col = if selected && vintage {
                        sel_muted
                    } else {
                        with_alpha(theme.muted, 225)
                    };
                    let dg = truncate_galley(
                        ui.ctx(),
                        &detail,
                        if vintage { 10.6 } else { 11.8 },
                        if vintage { mono_font() } else { sans(400) },
                        detail_col,
                        row.width() - 58.0,
                    );
                    p.galley(
                        Pos2::new(
                            row.left() + 44.0,
                            row.center().y + if vintage { 2.0 } else { 2.0 },
                        ),
                        dg,
                        detail_col,
                    );
                    if resp.clicked() {
                        chosen = Some(item.url.clone());
                    }
                }
            });
        self.addr_dropdown_rect = Rect::from_min_size(pos, Vec2::new(width, height));
        if let Some(url) = chosen {
            self.submit_address_text(ctx, &url);
            return;
        }
        if ctx.input(|i| i.pointer.any_click()) {
            if let Some(pt) = ctx.input(|i| i.pointer.interact_pos()) {
                if !self.addr_dropdown_rect.contains(pt)
                    && !anchor.contains(pt)
                    && !self.addr_pill_rect.contains(pt)
                {
                    self.cancel_address_edit(ctx);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SuggKind {
    History,
    Bookmark,
    Search,
    Open,
}

struct Suggestion {
    title: String,
    detail: String,
    url: String,
    kind: SuggKind,
}

#[derive(Clone)]
enum SwitcherAction {
    ActivateTab(u64),
    SwitchSpace(u64),
    OpenInternal(&'static str),
    NewTab,
    OpenFind,
    ReopenClosed,
    CopyAddress,
    ToggleSidebar,
    ToggleTheme,
    ToggleAmbient,
    ShowShortcuts,
}

struct SwitcherItem {
    icon: &'static str,
    title: String,
    subtitle: String,
    kind: &'static str,
    action: SwitcherAction,
}

#[derive(Clone, PartialEq, Eq)]
enum ErrorAction {
    Retry,
    Back,
    Home,
}

/// Lightweight copy of the tab fields the shell needs, so UI code does not
/// hold a borrow on the browser while it mutates state.
pub struct ShallowTab {
    pub id: u64,
    pub url: String,
    pub status: TabStatus,
}

trait BrowserTabExt {
    fn clone_shallow(&self) -> ShallowTab;
}

impl BrowserTabExt for aura_browser::Tab {
    fn clone_shallow(&self) -> ShallowTab {
        ShallowTab {
            id: self.id,
            url: self.url.clone(),
            status: self.status,
        }
    }
}

fn display_url(url: &str) -> String {
    let mut s = url.to_string();
    for prefix in ["https://", "http://", "aura://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if s.ends_with('/') && s.matches('/').count() == 1 {
        s.pop();
    }
    s
}

fn error_visual(kind: &PageErrorKind, theme: &ChromeTheme) -> (Color32, Color32, &'static str) {
    match kind {
        PageErrorKind::UnsupportedScheme(_) | PageErrorKind::Blocked => {
            (theme.sky, theme.accent_ink, "shield")
        }
        PageErrorKind::Policy => (
            with_alpha(theme.warm, 80),
            mix(theme.warm, theme.text, 0.45),
            "shield",
        ),
        PageErrorKind::InvalidAddress | PageErrorKind::MissingPage => {
            (theme.accent_soft, theme.accent_ink, "compass")
        }
        PageErrorKind::Network | PageErrorKind::Timeout => (
            with_alpha(theme.warm, 80),
            mix(theme.warm, theme.text, 0.45),
            "globe",
        ),
        PageErrorKind::TooLarge
        | PageErrorKind::UnsupportedContent { .. }
        | PageErrorKind::BadEncoding => (theme.sky, theme.accent_ink, "code"),
        PageErrorKind::Compile => (theme.accent_soft, theme.accent_ink, "code"),
        PageErrorKind::Script => (
            with_alpha(theme.warm, 80),
            mix(theme.warm, theme.text, 0.45),
            "terminal",
        ),
        PageErrorKind::Render => (theme.accent_soft, theme.accent_ink, "layers"),
    }
}

fn apply_style(ctx: &Context, theme: &ChromeTheme) {
    let mut v = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(theme.text);
    v.panel_fill = theme.canvas;
    v.window_fill = theme.surface;
    v.extreme_bg_color = theme.surface;
    v.faint_bg_color = theme.surface2;
    v.code_bg_color = theme.surface2;
    v.window_stroke = Stroke::new(1.0_f32, with_alpha(theme.border, 220));
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    v.window_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: theme.shadow,
    };
    v.popup_shadow = v.window_shadow;
    v.selection.bg_fill = with_alpha(theme.accent, 70);
    v.selection.stroke = Stroke::new(1.0_f32, theme.accent);
    v.hyperlink_color = theme.accent;
    v.error_fg_color = theme.danger;
    v.warn_fg_color = theme.warm;
    v.widgets.noninteractive.bg_fill = theme.surface;
    v.widgets.noninteractive.weak_bg_fill = theme.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    v.widgets.inactive.bg_fill = theme.surface2;
    v.widgets.inactive.weak_bg_fill = theme.surface2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    v.widgets.hovered.bg_fill = mix(theme.surface2, theme.accent_soft, 0.5);
    v.widgets.hovered.weak_bg_fill = mix(theme.surface2, theme.accent_soft, 0.5);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, with_alpha(theme.accent, 140));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme.text);
    v.widgets.active.bg_fill = theme.accent_soft;
    v.widgets.active.weak_bg_fill = theme.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, theme.accent_ink);
    v.widgets.open.bg_fill = theme.surface2;
    v.widgets.open.weak_bg_fill = theme.surface2;
    // Keep the tooltip dark and readable in both themes.
    ctx.set_theme(if theme.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.window_margin = Margin::same(10);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.interact_size = Vec2::new(36.0, 34.0);
        s.animation_time = 0.12;
        s.text_styles
            .insert(TextStyle::Body, FontId::new(14.0, sans(400)));
        s.text_styles
            .insert(TextStyle::Button, FontId::new(14.0, sans(600)));
        s.text_styles
            .insert(TextStyle::Small, FontId::new(12.0, sans(500)));
        s.text_styles
            .insert(TextStyle::Heading, FontId::new(22.0, sans(700)));
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Name(MONO.into())),
        );
    });
}

impl eframe::App for AuraApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.browser.poll();
        let anim_time = ctx.input(|i| i.time);
        self.ambient = Ambient::new(
            self.browser.settings.ambient,
            &self.browser.settings.weather,
            anim_time,
        );
        let dark = self.browser.settings.theme == "dark";
        let style = UiStyle::parse(&self.browser.settings.ui_style);
        let region = RegionStyle::parse(&self.browser.settings.region);
        if dark != self.theme.dark || style != self.theme.style || region != self.theme.region {
            self.theme = ChromeTheme::new_styled(&self.browser.theme_tokens(), dark, style, region);
            apply_style(ctx, &self.theme);
            self.page_cache = None;
            self.suppress_page_build = true;
            ctx.request_repaint();
        }
        self.sync_address_state(ctx);
        self.handle_shortcuts(ctx);
        self.sync_address_state(ctx);
        self.sync_find(ctx);

        CentralPanel::default()
            .frame(Frame::NONE.fill(self.theme.canvas))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                self.last_full_rect = full;
                let bg = ui.painter().clone();
                paint_canvas_backdrop(&bg, full, &self.theme, &self.ambient);
                self.draw_sidebar(ui, full);
                let sidebar_w = if self.browser.settings.sidebar_collapsed {
                    RAIL_W
                } else {
                    SIDEBAR_W
                };
                let main =
                    Rect::from_min_max(Pos2::new(full.left() + sidebar_w, full.top()), full.max);
                self.last_main_rect = main;
                let card = self.draw_toolbar(ui, main);
                self.last_content_rect = card;
                self.draw_content(ui, ctx, card);
                self.draw_toasts(ui);
            });
        self.suppress_page_build = false;
        self.draw_space_popup(ctx);
        self.draw_address_suggestions(ctx);
        self.draw_find_bar(ctx);
        self.draw_quick_switcher(ctx);
        self.draw_shortcuts_overlay(ctx);
        self.update_window_title(ctx);
        self.request_repaints(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.browser.flush();
    }
}

impl Drop for AuraApp {
    fn drop(&mut self) {
        self.browser.flush();
    }
}
