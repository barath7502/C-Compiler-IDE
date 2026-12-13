fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let candidates: &[(&str, bool, &[&str])] = &[
        (
            "consolas",
            true,
            &[
                r"C:\Windows\Fonts\consola.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ],
        ),
        (
            "cascadia",
            true,
            &[
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                r"C:\Windows\Fonts\CascadiaCode.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            ],
        ),
        (
            "courier",
            true,
            &[
                r"C:\Windows\Fonts\cour.ttf",
                "/usr/share/fonts/truetype/freefont/FreeMono.ttf",
            ],
        ),
        (
            "lucida",
            true,
            &[
                r"C:\Windows\Fonts\lucon.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ],
        ),
        (
            "segoe",
            false,
            &[
                r"C:\Windows\Fonts\segoeui.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
        ),
        (
            "calibri",
            false,
            &[
                r"C:\Windows\Fonts\calibri.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            ],
        ),
        (
            "georgia",
            false,
            &[
                r"C:\Windows\Fonts\georgia.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
            ],
        ),
        (
            "verdana",
            false,
            &[
                r"C:\Windows\Fonts\verdana.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
        ),
    ];

    for (family_name, is_mono, paths) in candidates {
        let fallback_family = if *is_mono {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        let mut loaded = false;
        for path in *paths {
            if let Ok(bytes) = fs::read(path) {
                fonts
                    .font_data
                    .insert((*family_name).to_owned(), egui::FontData::from_owned(bytes).into());
                let mut stack = vec![(*family_name).to_owned()];
                if let Some(fb) = fonts.families.get(&fallback_family) {
                    stack.extend(fb.iter().cloned());
                }
                fonts
                    .families
                    .insert(FontFamily::Name((*family_name).into()), stack);
                loaded = true;
                break;
            }
        }
        if !loaded {
            let fallback = fonts
                .families
                .get(&fallback_family)
                .cloned()
                .unwrap_or_default();
            fonts
                .families
                .insert(FontFamily::Name((*family_name).into()), fallback);
        }
    }

    ctx.set_fonts(fonts);
}

fn accent_rgb(custom_btn: Option<[u8; 3]>) -> Color32 {
    match custom_btn {
        Some([r, g, b]) => Color32::from_rgb(r, g, b),
        None => Color32::from_rgb(37, 99, 235),
    }
}

fn contrast_fg(bg: Color32) -> Color32 {
    let luma = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if luma > 168.0 {
        Color32::from_rgb(18, 22, 30)
    } else {
        Color32::WHITE
    }
}

fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - t) + (y as f32) * t).clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]))
}

fn apply_theme_and_ui_fonts(
    ctx: &egui::Context,
    theme: ThemeMode,
    custom_bg: Option<[u8; 3]>,
    custom_btn: Option<[u8; 3]>,
) {
    let mut visuals = match theme {
        ThemeMode::Dark => {
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::from_rgb(20, 23, 31);
            v.window_fill = Color32::from_rgb(24, 28, 38);
            v.extreme_bg_color = Color32::from_rgb(14, 17, 23);
            v.faint_bg_color = Color32::from_rgb(28, 33, 44);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 60, 78));
            v.window_rounding = egui::Rounding::same(10.0);
            v.menu_rounding = egui::Rounding::same(8.0);
            v.selection.bg_fill = Color32::from_rgb(37, 99, 235);
            v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(147, 197, 253));
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(24, 28, 38);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(44, 51, 66));
            v.widgets.noninteractive.rounding = egui::Rounding::same(6.0);
            v.widgets.inactive.bg_fill = Color32::from_rgb(34, 40, 54);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(30, 35, 48);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 60, 78));
            v.widgets.inactive.rounding = egui::Rounding::same(6.0);
            v.widgets.hovered.bg_fill = Color32::from_rgb(44, 52, 70);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(40, 47, 64);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(86, 146, 248));
            v.widgets.hovered.rounding = egui::Rounding::same(6.0);
            v.widgets.active.bg_fill = Color32::from_rgb(37, 99, 235);
            v.widgets.active.rounding = egui::Rounding::same(6.0);
            v
        }
        ThemeMode::Light => {
            let mut v = egui::Visuals::light();
            v.panel_fill = Color32::from_rgb(245, 247, 251);
            v.window_fill = Color32::from_rgb(255, 255, 255);
            v.extreme_bg_color = Color32::from_rgb(255, 255, 255);
            v.faint_bg_color = Color32::from_rgb(238, 242, 248);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(206, 214, 228));
            v.window_rounding = egui::Rounding::same(10.0);
            v.menu_rounding = egui::Rounding::same(8.0);
            v.selection.bg_fill = Color32::from_rgb(37, 99, 235);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(214, 221, 232));
            v.widgets.noninteractive.rounding = egui::Rounding::same(6.0);
            v.widgets.inactive.bg_fill = Color32::from_rgb(236, 240, 247);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(241, 245, 250);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(205, 213, 226));
            v.widgets.inactive.rounding = egui::Rounding::same(6.0);
            v.widgets.hovered.bg_fill = Color32::from_rgb(225, 233, 246);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(59, 130, 246));
            v.widgets.hovered.rounding = egui::Rounding::same(6.0);
            v.widgets.active.bg_fill = Color32::from_rgb(37, 99, 235);
            v.widgets.active.rounding = egui::Rounding::same(6.0);
            v
        }
    };
    if let Some([r, g, b]) = custom_bg {
        let base = Color32::from_rgb(r, g, b);
        let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        visuals.panel_fill = base;
        visuals.window_fill = base;
        visuals.extreme_bg_color = if luma < 128.0 {
            Color32::from_rgb(r.saturating_sub(6), g.saturating_sub(6), b.saturating_sub(6))
        } else {
            Color32::from_rgb(
                r.saturating_add(6),
                g.saturating_add(6),
                b.saturating_add(6),
            )
        };
    }
    if let Some(btn_rgb) = custom_btn {
        let accent = Color32::from_rgb(btn_rgb[0], btn_rgb[1], btn_rgb[2]);
        let fg = contrast_fg(accent);
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, fg);
        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.weak_bg_fill = accent;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, fg);
        let base_surface = match theme {
            ThemeMode::Dark => [26, 31, 42],
            ThemeMode::Light => [242, 245, 250],
        };
        let idle_fill = blend_rgb(
            base_surface,
            btn_rgb,
            if matches!(theme, ThemeMode::Dark) { 0.36 } else { 0.22 },
        );
        let hover_fill = blend_rgb(
            base_surface,
            btn_rgb,
            if matches!(theme, ThemeMode::Dark) { 0.56 } else { 0.36 },
        );
        visuals.widgets.inactive.bg_fill = idle_fill;
        visuals.widgets.inactive.weak_bg_fill = idle_fill;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, blend_rgb(base_surface, btn_rgb, 0.55));
        visuals.widgets.hovered.bg_fill = hover_fill;
        visuals.widgets.hovered.weak_bg_fill = hover_fill;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, accent);
    }
    ctx.set_visuals(visuals);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = vec2(7.0, 6.0);
    style.spacing.button_padding = vec2(9.0, 4.5);
    style.spacing.window_margin = Margin::same(14.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(12.0));
    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExplorerIcon {
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
}

fn draw_explorer_new_btn(ui: &mut egui::Ui, is_dark: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(72.0, 26.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(
            rect,
            5.0,
            if is_dark {
                Color32::from_rgb(44, 50, 64)
            } else {
                Color32::from_rgb(225, 232, 244)
            },
        );
    }
    let rim_col = if is_dark {
        Color32::from_rgb(195, 202, 214)
    } else {
        Color32::from_rgb(70, 78, 92)
    };
    let txt_col = if is_dark {
        Color32::from_rgb(235, 240, 248)
    } else {
        Color32::from_rgb(26, 30, 38)
    };
    let c = Pos2::new(rect.left() + 13.0, rect.center().y);
    let r = 7.5_f32;
    p.circle_stroke(c, r, Stroke::new(1.3_f32, rim_col));
    let plus_st = Stroke::new(1.6_f32, accent);
    p.line_segment([c + vec2(-3.8, 0.0), c + vec2(3.8, 0.0)], plus_st);
    p.line_segment([c + vec2(0.0, -3.8), c + vec2(0.0, 3.8)], plus_st);

    p.text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        "New",
        FontId::proportional(13.0),
        txt_col,
    );

    let cv = Pos2::new(rect.right() - 10.0, rect.center().y + 1.0);
    let chev_st = Stroke::new(1.4_f32, rim_col);
    p.line_segment([cv + vec2(-3.2, -2.0), cv + vec2(0.0, 1.5)], chev_st);
    p.line_segment([cv + vec2(0.0, 1.5), cv + vec2(3.2, -2.0)], chev_st);

    resp.on_hover_text("Create new file or folder")
}

fn draw_explorer_icon_btn(
    ui: &mut egui::Ui,
    icon: ExplorerIcon,
    enabled: bool,
    is_dark: bool,
    accent: Color32,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), sense);
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(
            rect,
            5.0,
            if is_dark {
                Color32::from_rgb(44, 50, 64)
            } else {
                Color32::from_rgb(225, 232, 244)
            },
        );
    }

    let base_col = if !enabled {
        if is_dark {
            Color32::from_rgb(76, 82, 96)
        } else {
            Color32::from_rgb(178, 184, 196)
        }
    } else if is_dark {
        Color32::from_rgb(206, 214, 226)
    } else {
        Color32::from_rgb(54, 62, 76)
    };
    let hi_col = if !enabled {
        if is_dark {
            Color32::from_rgb(66, 94, 128)
        } else {
            Color32::from_rgb(162, 178, 198)
        }
    } else if icon == ExplorerIcon::Delete {
        if is_dark {
            Color32::from_rgb(240, 108, 108)
        } else {
            Color32::from_rgb(198, 48, 48)
        }
    } else {
        accent
    };

    let c = rect.center();
    let st_base = Stroke::new(1.35_f32, base_col);
    let st_hi = Stroke::new(1.4_f32, hi_col);

    match icon {
        ExplorerIcon::Cut => {
            // Two crossing scissor blades + two circular rings
            p.line_segment([c + vec2(-4.2, -6.2), c + vec2(3.6, 3.0)], st_base);
            p.line_segment([c + vec2(4.2, -6.2), c + vec2(-3.6, 3.0)], st_base);
            p.circle_stroke(c + vec2(-3.8, 4.6), 2.5, st_hi);
            p.circle_stroke(c + vec2(3.8, 4.6), 2.5, st_hi);
        }
        ExplorerIcon::Copy => {
            // Back sheet + overlapping front sheet
            let back = egui::Rect::from_min_max(c + vec2(-6.2, -3.5), c + vec2(1.8, 6.2));
            let front = egui::Rect::from_min_max(c + vec2(-1.6, -6.4), c + vec2(6.2, 3.2));
            p.rect_stroke(back, 2.0, st_base);
            p.rect_filled(
                front,
                2.0,
                if is_dark {
                    Color32::from_rgb(22, 26, 35)
                } else {
                    Color32::from_rgb(245, 247, 251)
                },
            );
            p.rect_stroke(front, 2.0, st_hi);
        }
        ExplorerIcon::Paste => {
            // Clipboard frame + top clip + inner page
            let board = egui::Rect::from_min_max(c + vec2(-6.0, -5.2), c + vec2(3.5, 6.2));
            p.rect_stroke(board, 2.0, st_base);
            let clip = egui::Rect::from_min_max(c + vec2(-3.4, -7.2), c + vec2(1.0, -4.4));
            p.rect_stroke(clip, 1.2, st_base);
            let page = egui::Rect::from_min_max(c + vec2(-0.8, -1.8), c + vec2(6.2, 6.2));
            p.rect_filled(
                page,
                1.5,
                if is_dark {
                    Color32::from_rgb(22, 26, 35)
                } else {
                    Color32::from_rgb(245, 247, 251)
                },
            );
            p.rect_stroke(page, 1.5, st_hi);
        }
        ExplorerIcon::Rename => {
            // Rounded input box + 'A' + vertical I-beam cursor
            let box_r = egui::Rect::from_min_max(c + vec2(-7.5, -4.4), c + vec2(7.5, 4.4));
            p.rect_stroke(box_r, 2.5, st_base);
            p.text(
                c + vec2(-2.2, 0.2),
                Align2::CENTER_CENTER,
                "A",
                FontId::proportional(9.5),
                hi_col,
            );
            // I-beam cursor on right side of 'A'
            let ix = c.x + 3.4;
            p.line_segment([Pos2::new(ix, c.y - 6.2), Pos2::new(ix, c.y + 6.2)], st_hi);
            p.line_segment([Pos2::new(ix - 2.0, c.y - 6.2), Pos2::new(ix + 2.0, c.y - 6.2)], st_hi);
            p.line_segment([Pos2::new(ix - 2.0, c.y + 6.2), Pos2::new(ix + 2.0, c.y + 6.2)], st_hi);
        }
        ExplorerIcon::Delete => {
            // Trash can lid + handle + tapered body + 2 slats
            p.line_segment([c + vec2(-6.0, -4.2), c + vec2(6.0, -4.2)], st_hi);
            p.line_segment([c + vec2(-2.4, -6.2), c + vec2(2.4, -6.2)], st_hi);
            p.line_segment([c + vec2(-2.4, -6.2), c + vec2(-2.4, -4.2)], st_hi);
            p.line_segment([c + vec2(2.4, -6.2), c + vec2(2.4, -4.2)], st_hi);
            let body = egui::Rect::from_min_max(c + vec2(-4.5, -4.2), c + vec2(4.5, 6.2));
            p.rect_stroke(body, 1.5, st_base);
            p.line_segment([c + vec2(-1.6, -1.8), c + vec2(-1.6, 3.8)], st_base);
            p.line_segment([c + vec2(1.6, -1.8), c + vec2(1.6, 3.8)], st_base);
        }
    }

    resp.on_hover_text(tooltip)
}

// ───────────────────────────── Logo & Icon ("C") ─────────────────────────────

fn draw_c_logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = size * 0.48;

    // Night / Moon half: deep cosmic midnight indigo
    p.circle_filled(c, r, Color32::from_rgb(18, 25, 58));

    // Day / Sun half: warm golden-amber diagonal semicircle (strictly convex)
    let sun_start_deg: f32 = -62.0;
    let sun_end_deg: f32 = 118.0;
    let sun_half: Vec<Pos2> = (0..=28)
        .map(|i| {
            let t = i as f32 / 28.0;
            let rad = (sun_start_deg + t * (sun_end_deg - sun_start_deg)).to_radians();
            Pos2::new(c.x + rad.cos() * (r * 0.96), c.y + rad.sin() * (r * 0.96))
        })
        .collect();
    p.add(egui::Shape::convex_polygon(
        sun_half,
        Color32::from_rgb(245, 142, 34),
        Stroke::NONE,
    ));

    // Soft golden sun glow inside the right half
    p.circle_filled(
        c + vec2(r * 0.28, -r * 0.08),
        r * 0.42,
        Color32::from_rgba_unmultiplied(255, 214, 74, 155),
    );

    // Subtle twilight sheen + two tiny silver stars on the moon half
    p.circle_filled(
        c + vec2(-r * 0.56, -r * 0.36),
        (size * 0.045).max(1.0),
        Color32::from_rgb(225, 236, 255),
    );
    p.circle_filled(
        c + vec2(-r * 0.50, r * 0.44),
        (size * 0.035).max(0.9),
        Color32::from_rgb(185, 205, 255),
    );

    // Luminous golden-moon outer rim
    p.circle_stroke(
        c,
        r,
        Stroke::new(1.2_f32, Color32::from_rgb(252, 200, 92)),
    );

    // Bold geometric 'C' crescent arc with subtle contrast shadow
    let arc_r = r * 0.54;
    let start_deg: f32 = 38.0;
    let end_deg: f32 = 322.0;
    let steps = 36usize;
    let stroke_w = (size * 0.165).max(3.0_f32);

    let shadow_pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let rad = (start_deg + t * (end_deg - start_deg)).to_radians();
            Pos2::new(c.x + rad.cos() * arc_r + 0.8, c.y + rad.sin() * arc_r + 0.8)
        })
        .collect();
    p.add(egui::Shape::line(
        shadow_pts,
        Stroke::new(stroke_w, Color32::from_rgba_unmultiplied(10, 14, 34, 150)),
    ));

    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let rad = (start_deg + t * (end_deg - start_deg)).to_radians();
            Pos2::new(c.x + rad.cos() * arc_r, c.y + rad.sin() * arc_r)
        })
        .collect();
    p.add(egui::Shape::line(
        pts,
        Stroke::new(stroke_w, Color32::from_rgb(255, 250, 236)),
    ));

    // Tiny radiant sun orb tucked in the C opening
    p.circle_filled(
        c + vec2(arc_r * 0.72, 0.0),
        (size * 0.085).max(2.0),
        Color32::from_rgb(255, 232, 128),
    );
}

/// Blood Moon 64x64 RGBA icon for the Windows desktop shortcut, taskbar & title bar.
fn make_c_icon() -> egui::IconData {
    let w: u32 = 64;
    let h: u32 = 64;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let cx = 31.5_f32;
    let cy = 31.5_f32;

    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * w + x) * 4) as usize;

            if dist <= 30.5 {
                let a: u8 = if dist > 29.0 {
                    ((30.5 - dist) / 1.5 * 255.0).clamp(0.0, 255.0) as u8
                } else {
                    255
                };

                // Radial Blood Moon gradient: bright crimson-coral core -> deep blood-red -> obsidian edge
                let gx = dx + 6.0;
                let gy = dy + 6.0;
                let gdist = (gx * gx + gy * gy).sqrt() / 36.0;
                let t = gdist.clamp(0.0, 1.0);
                let mut r = (228.0 * (1.0 - t) + 48.0 * t).clamp(0.0, 255.0);
                let mut g = (38.0 * (1.0 - t) + 6.0 * t).clamp(0.0, 255.0);
                let mut b = (34.0 * (1.0 - t) + 14.0 * t).clamp(0.0, 255.0);

                // Subtle lunar craters on the blood moon surface
                let c1 = ((dx + 9.0).powi(2) + (dy - 8.0).powi(2)).sqrt();
                let c2 = ((dx - 11.0).powi(2) + (dy + 11.0).powi(2)).sqrt();
                let c3 = ((dx + 14.0).powi(2) + (dy + 6.0).powi(2)).sqrt();
                if c1 < 5.5 || c2 < 4.5 || c3 < 3.5 {
                    r *= 0.78;
                    g *= 0.72;
                    b *= 0.78;
                }

                // Fiery crimson-gold rim glow
                if (27.4..=29.6).contains(&dist) {
                    r = (r * 0.35 + 255.0 * 0.65).min(255.0);
                    g = (g * 0.35 + 98.0 * 0.65).min(255.0);
                    b = (b * 0.35 + 64.0 * 0.65).min(255.0);
                }

                // Crisp luminous moonlight-ivory geometric 'C' crescent
                let angle = dy.atan2(dx).to_degrees();
                let in_ring = (11.5..=20.2).contains(&dist);
                let in_opening = angle.abs() < 36.0;
                if in_ring && !in_opening {
                    r = 255.0;
                    g = 244.0;
                    b = 236.0;
                }

                // Tiny glowing blood-gold eclipse orb inside the C opening
                let orb = ((dx - 10.5).powi(2) + dy.powi(2)).sqrt();
                if orb <= 3.6 {
                    r = 255.0;
                    g = 196.0;
                    b = 110.0;
                }

                rgba[idx] = r as u8;
                rgba[idx + 1] = g as u8;
                rgba[idx + 2] = b as u8;
                rgba[idx + 3] = a;
            }
        }
    }

    egui::IconData {
        rgba,
        width: w,
        height: h,
    }
}

/// Writes the 64x64 Blood Moon icon as a valid Windows .ico file and updates any Desktop shortcut.
fn ensure_blood_moon_desktop_icon(icon: &egui::IconData) {
    #[cfg(windows)]
    {
        let w = icon.width;
        let h = icon.height;
        if w == 0 || h == 0 || icon.rgba.len() != (w * h * 4) as usize {
            return;
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("CCompiler");
        let _ = fs::create_dir_all(&base);
        let ico_path = base.join("blood_moon.ico");

        let pixel_bytes = (w * h * 4) as u32;
        let mask_row_bytes = ((w + 31) / 32) * 4;
        let mask_bytes = mask_row_bytes * h;
        let dib_size = 40 + pixel_bytes + mask_bytes;

        let mut buf: Vec<u8> = Vec::with_capacity((22 + dib_size) as usize);
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.push(if w >= 256 { 0 } else { w as u8 });
        buf.push(if h >= 256 { 0 } else { h as u8 });
        buf.push(0);
        buf.push(0);
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&32u16.to_le_bytes());
        buf.extend_from_slice(&dib_size.to_le_bytes());
        buf.extend_from_slice(&22u32.to_le_bytes());
        buf.extend_from_slice(&40u32.to_le_bytes());
        buf.extend_from_slice(&(w as i32).to_le_bytes());
        buf.extend_from_slice(&((h * 2) as i32).to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&32u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&pixel_bytes.to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        for y in (0..h).rev() {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                buf.push(icon.rgba[idx + 2]);
                buf.push(icon.rgba[idx + 1]);
                buf.push(icon.rgba[idx]);
                buf.push(icon.rgba[idx + 3]);
            }
        }
        buf.resize(buf.len() + mask_bytes as usize, 0);
        if fs::write(&ico_path, &buf).is_ok() {
            let ico_esc = ico_path.display().to_string().replace('\'', "''");
            let ps = format!(
                "$ico='{ico_esc},0'; $ws=New-Object -ComObject WScript.Shell; \
                 foreach($d in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('CommonDesktopDirectory'))) {{ \
                   if($d -and (Test-Path $d)) {{ \
                     Get-ChildItem -Path $d -Filter '*.lnk' -ErrorAction SilentlyContinue | ForEach-Object {{ \
                       try {{ \
                         $sc=$ws.CreateShortcut($_.FullName); \
                         if($_.BaseName -match '(?i)c\\s*compiler' -or $sc.TargetPath -match '(?i)(rust-ide|c[_\\- ]?compiler)\\.exe$') {{ \
                           if($sc.IconLocation -ne $ico) {{ $sc.IconLocation=$ico; $sc.Save(); }} \
                         }} \
                       }} catch {{}} \
                     }} \
                   }} \
                 }}"
            );
            let _ = new_cmd("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                .output();
        }
    }
    #[cfg(not(windows))]
    let _ = icon;
}

/// Fast non-blocking TCP connectivity check (returns true if internet/GitHub is reachable).
fn check_internet_available() -> bool {
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
    let timeout = Duration::from_secs(2);
    for addr_str in ["1.1.1.1:443", "8.8.8.8:443"] {
        if let Ok(sa) = addr_str.parse::<SocketAddr>() {
            if TcpStream::connect_timeout(&sa, timeout).is_ok() {
                return true;
            }
        }
    }
    if let Ok(addrs) = "github.com:443".to_socket_addrs() {
        for sa in addrs.take(2) {
            if TcpStream::connect_timeout(&sa, timeout).is_ok() {
                return true;
            }
        }
    }
    false
}

// ───────────────────────────── Auto-closing pairs & auto-indent ─────────────────────────────

fn set_editor_cursor(ctx: &egui::Context, eid: egui::Id, char_idx: usize) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, eid) {
        state.cursor.set_char_range(Some(
            egui::text::CCursorRange::one(egui::text::CCursor::new(char_idx)),
        ));
        state.store(ctx, eid);
    }
}

fn handle_auto_pairs_and_indent(
    tab: &mut OpenFile,
    c_idx: usize,
    ctx: &egui::Context,
    eid: egui::Id,
) -> usize {
    let prev_chars: Vec<char> = tab.prev_text.chars().collect();
    let cur_chars: Vec<char> = tab.text.chars().collect();

    // Single character typed
    if cur_chars.len() == prev_chars.len() + 1 && c_idx >= 1 && c_idx <= cur_chars.len() {
        let ch = cur_chars[c_idx - 1];
        let prev_ch = if c_idx >= 2 {
            Some(cur_chars[c_idx - 2])
        } else {
            None
        };
        let next_ch = cur_chars.get(c_idx).copied();

        match ch {
            '\n' => {
                // Compute indentation of the line before the newline
                let mut ls = c_idx - 1;
                while ls > 0 && cur_chars[ls - 1] != '\n' {
                    ls -= 1;
                }
                let mut indent = String::new();
                let mut k = ls;
                while k < c_idx - 1 && (cur_chars[k] == ' ' || cur_chars[k] == '\t') {
                    indent.push(cur_chars[k]);
                    k += 1;
                }
                let line_trimmed: String = cur_chars[ls..c_idx - 1].iter().collect();
                let ends_with_brace = line_trimmed.trim_end().ends_with('{');

                if ends_with_brace && next_ch == Some('}') {
                    // Expand `{|}` into a cleanly indented block
                    let insert = format!("{indent}    \n{indent}");
                    let b = char_to_byte(&tab.text, c_idx);
                    tab.text.insert_str(b, &insert);
                    let new_c = c_idx + indent.chars().count() + 4;
                    set_editor_cursor(ctx, eid, new_c);
                    return new_c;
                } else if ends_with_brace || !indent.is_empty() {
                    let mut insert = indent;
                    if ends_with_brace {
                        insert.push_str("    ");
                    }
                    let added = insert.chars().count();
                    let b = char_to_byte(&tab.text, c_idx);
                    tab.text.insert_str(b, &insert);
                    let new_c = c_idx + added;
                    set_editor_cursor(ctx, eid, new_c);
                    return new_c;
                }
            }
            '(' | '{' | '[' => {
                let closer = match ch {
                    '(' => ')',
                    '{' => '}',
                    '[' => ']',
                    _ => unreachable!(),
                };
                let b = char_to_byte(&tab.text, c_idx);
                tab.text.insert(b, closer);
                let mut final_c = c_idx;

                // If user typed `(` right after a standard C function like `abs(`, auto-add its header!
                if ch == '(' {
                    let is_c_file = tab
                        .path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| matches!(e.to_lowercase().as_str(), "c" | "h"))
                        .unwrap_or(false);
                    if is_c_file {
                        let mut ws = c_idx - 1;
                        while ws > 0
                            && (cur_chars[ws - 1].is_alphanumeric() || cur_chars[ws - 1] == '_')
                        {
                            ws -= 1;
                        }
                        if ws < c_idx - 1 {
                            let ident: String = cur_chars[ws..c_idx - 1].iter().collect();
                            if let Some(hdr) = header_for_c_symbol(&ident) {
                                final_c += ensure_header(&mut tab.text, hdr);
                            }
                        }
                    }
                }

                set_editor_cursor(ctx, eid, final_c);
                return final_c;
            }
            '"' | '\'' => {
                if next_ch == Some(ch) {
                    let bs = char_to_byte(&tab.text, c_idx);
                    let be = char_to_byte(&tab.text, c_idx + 1);
                    tab.text.replace_range(bs..be, "");
                    set_editor_cursor(ctx, eid, c_idx);
                    return c_idx;
                }
                let is_escaped = prev_ch == Some('\\');
                let is_apostrophe =
                    ch == '\'' && prev_ch.map(|p| p.is_alphanumeric()).unwrap_or(false);
                if !is_escaped && !is_apostrophe {
                    let b = char_to_byte(&tab.text, c_idx);
                    tab.text.insert(b, ch);
                    set_editor_cursor(ctx, eid, c_idx);
                    return c_idx;
                }
            }
            ')' | '}' | ']' => {
                if next_ch == Some(ch) {
                    let bs = char_to_byte(&tab.text, c_idx);
                    let be = char_to_byte(&tab.text, c_idx + 1);
                    tab.text.replace_range(bs..be, "");
                    set_editor_cursor(ctx, eid, c_idx);
                    return c_idx;
                }
            }
            _ => {}
        }
    } else if cur_chars.len() + 1 == prev_chars.len() && c_idx < cur_chars.len() {
        let deleted = prev_chars[c_idx];
        let next_ch = cur_chars[c_idx];
        let is_empty_pair = matches!(
            (deleted, next_ch),
            ('(', ')') | ('{', '}') | ('[', ']') | ('"', '"') | ('\'', '\'')
        );
        if is_empty_pair {
            let bs = char_to_byte(&tab.text, c_idx);
            let be = char_to_byte(&tab.text, c_idx + 1);
            tab.text.replace_range(bs..be, "");
            set_editor_cursor(ctx, eid, c_idx);
            return c_idx;
        }
    }

    c_idx
}

fn parse_gcc_error_line(stderr: &str) -> Option<usize> {
    for line in stderr.lines() {
        if line.contains("error:") || line.contains("warning:") {
            // Typical GCC format: `main.c:12:5: error: ...` or `C:\path\main.c:12:5: error:`
            for ext in [".c:", ".cpp:", ".h:", ".cc:"] {
                if let Some(pos) = line.find(ext) {
                    let rest = &line[pos + ext.len()..];
                    let num_str: String =
                        rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(n) = num_str.parse::<usize>() {
                        if n > 0 {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    None
}

// ───────────────────────────── Autocomplete engine ─────────────────────────────

fn extract_token_prefix(text: &str, cursor_char: usize) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    if cursor_char == 0 || cursor_char > chars.len() {
        return None;
    }
    if let Some(&next) = chars.get(cursor_char) {
        if next.is_alphanumeric() || next == '_' {
            return None;
        }
    }
    let mut start = cursor_char;
    while start > 0 {
        let ch = chars[start - 1];
        if ch.is_alphanumeric() || ch == '_' || ch == '#' {
            start -= 1;
            if ch == '#' {
                break;
            }
        } else {
            break;
        }
    }
    if start == cursor_char {
        return None;
    }
    let prefix: String = chars[start..cursor_char].iter().collect();
    if prefix.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((start, prefix))
}

fn cursor_line_col(text: &str, cursor_char: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for ch in text.chars().take(cursor_char) {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn has_header(src: &str, header: &str) -> bool {
    for line in src.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("#include") {
            if rest.trim().starts_with(header) {
                return true;
            }
        }
    }
    false
}

/// Inserts `#include <header>\n` after the last existing `#include` line (or at the top),
/// without ever duplicating an existing header. Returns the number of inserted characters.
fn ensure_header(src: &mut String, header: &str) -> usize {
    if has_header(src, header) {
        return 0;
    }
    let inc_line = format!("#include {header}\n");
    let mut insert_byte = 0usize;
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        offset += line.len();
        if line.trim_start().starts_with("#include") {
            insert_byte = offset;
        }
    }
    src.insert_str(insert_byte, &inc_line);
    inc_line.chars().count()
}

fn header_for_c_symbol(sym: &str) -> Option<&'static str> {
    match sym {
        "printf" | "scanf" | "fprintf" | "fscanf" | "sprintf" | "snprintf" | "puts" | "fgets"
        | "getchar" | "putchar" | "fopen" | "fclose" | "fread" | "fwrite" | "FILE" => {
            Some("<stdio.h>")
        }
        "abs" | "labs" | "llabs" | "malloc" | "calloc" | "realloc" | "free" | "atoi" | "atof"
        | "atol" | "rand" | "srand" | "exit" | "qsort" | "system" => Some("<stdlib.h>"),
        "sqrt" | "pow" | "fabs" | "ceil" | "floor" | "round" | "sin" | "cos" | "tan" | "log"
        | "log10" | "exp" | "fmod" => Some("<math.h>"),
        "strlen" | "strcpy" | "strncpy" | "strcat" | "strncat" | "strcmp" | "strncmp"
        | "strchr" | "strstr" | "memset" | "memcpy" | "memmove" => Some("<string.h>"),
        "isalpha" | "isdigit" | "isalnum" | "isspace" | "isupper" | "islower" | "toupper"
        | "tolower" => Some("<ctype.h>"),
        "bool" | "true" | "false" => Some("<stdbool.h>"),
        "INT_MAX" | "INT_MIN" | "LONG_MAX" | "LONG_MIN" => Some("<limits.h>"),
        "time" | "clock" => Some("<time.h>"),
        _ => None,
    }
}

fn c_snippets() -> Vec<CompletionItem> {
    use CompKind::*;
    let raw: &[(&str, &str, &str, CompKind, Option<&str>, usize)] = &[
        ("#include <stdio.h>", "#include <stdio.h>\n", "Standard I/O", Header, None, 0),
        ("#include <stdlib.h>", "#include <stdlib.h>\n", "General Utilities", Header, None, 0),
        ("#include <string.h>", "#include <string.h>\n", "String Handling", Header, None, 0),
        ("#include <math.h>", "#include <math.h>\n", "Math Library", Header, None, 0),
        ("#include <stdbool.h>", "#include <stdbool.h>\n", "Boolean Type", Header, None, 0),
        ("#include <ctype.h>", "#include <ctype.h>\n", "Char Utilities", Header, None, 0),
        ("#include <limits.h>", "#include <limits.h>\n", "Numeric Limits", Header, None, 0),
        ("#include <time.h>", "#include <time.h>\n", "Time & Random", Header, None, 0),
        ("#define", "#define ", "Macro", Header, None, 0),
        ("main", "int main() {\n    \n    return 0;\n}", "Entry point", Snippet, None, 16),
        ("printf", "printf(\"\");", "printf(fmt, ...)", Function, Some("<stdio.h>"), 3),
        ("scanf", "scanf(\"\", &);", "scanf(fmt, ...)", Function, Some("<stdio.h>"), 6),
        ("fprintf", "fprintf(fp, \"\");", "fprintf(fp, fmt)", Function, Some("<stdio.h>"), 3),
        ("sprintf", "sprintf(buf, \"\");", "sprintf(buf, fmt)", Function, Some("<stdio.h>"), 3),
        ("puts", "puts(\"\");", "puts(str)", Function, Some("<stdio.h>"), 3),
        ("fgets", "fgets(buf, sizeof(buf), stdin);", "fgets(buf, n, in)", Function, Some("<stdio.h>"), 0),
        ("getchar", "getchar()", "int getchar()", Function, Some("<stdio.h>"), 0),
        ("putchar", "putchar()", "int putchar(c)", Function, Some("<stdio.h>"), 1),
        ("fopen", "fopen(\"\", \"r\")", "fopen(path, mode)", Function, Some("<stdio.h>"), 7),
        ("fclose", "fclose();", "fclose(FILE*)", Function, Some("<stdio.h>"), 2),
        ("for", "for (int i = 0; i < n; i++) {\n    \n}", "For loop", Snippet, None, 2),
        ("while", "while () {\n    \n}", "While loop", Snippet, None, 10),
        ("do", "do {\n    \n} while ();", "Do-while loop", Snippet, None, 2),
        ("if", "if () {\n    \n}", "If block", Snippet, None, 10),
        ("else if", "else if () {\n    \n}", "Else-if block", Snippet, None, 10),
        ("else", "else {\n    \n}", "Else block", Snippet, None, 2),
        (
            "switch",
            "switch () {\n    case :\n        break;\n    default:\n        break;\n}",
            "Switch statement",
            Snippet,
            None,
            59,
        ),
        ("return", "return 0;", "Return value", Keyword, None, 0),
        ("struct", "struct  {\n    \n};", "Struct", Type, None, 10),
        ("typedef", "typedef struct {\n    \n} ;", "Typedef struct", Type, None, 1),
        ("sizeof", "sizeof()", "Size in bytes", Keyword, None, 1),
        ("abs", "abs()", "int abs(n)", Function, Some("<stdlib.h>"), 1),
        ("fabs", "fabs()", "double fabs(x)", Function, Some("<math.h>"), 1),
        ("malloc", "malloc(sizeof())", "malloc(size)", Function, Some("<stdlib.h>"), 2),
        ("calloc", "calloc(, sizeof())", "calloc(n, size)", Function, Some("<stdlib.h>"), 11),
        ("realloc", "realloc(, )", "realloc(ptr, sz)", Function, Some("<stdlib.h>"), 3),
        ("free", "free();", "free(ptr)", Function, Some("<stdlib.h>"), 2),
        ("atoi", "atoi()", "int atoi(str)", Function, Some("<stdlib.h>"), 1),
        ("atof", "atof()", "double atof(str)", Function, Some("<stdlib.h>"), 1),
        ("rand", "rand()", "int rand()", Function, Some("<stdlib.h>"), 0),
        ("srand", "srand(time(NULL));", "Seed random", Function, Some("<stdlib.h>"), 0),
        ("exit", "exit(0);", "Exit program", Function, Some("<stdlib.h>"), 0),
        ("strlen", "strlen()", "strlen(str)", Function, Some("<string.h>"), 1),
        ("strcpy", "strcpy(, )", "strcpy(dst, src)", Function, Some("<string.h>"), 3),
        ("strncpy", "strncpy(, , )", "strncpy(d, s, n)", Function, Some("<string.h>"), 5),
        ("strcat", "strcat(, )", "strcat(dst, src)", Function, Some("<string.h>"), 3),
        ("strcmp", "strcmp(, )", "strcmp(a, b)", Function, Some("<string.h>"), 3),
        ("memset", "memset(, 0, sizeof())", "memset(p, v, n)", Function, Some("<string.h>"), 14),
        ("memcpy", "memcpy(, , )", "memcpy(d, s, n)", Function, Some("<string.h>"), 5),
        ("sqrt", "sqrt()", "double sqrt(x)", Function, Some("<math.h>"), 1),
        ("pow", "pow(, )", "pow(base, exp)", Function, Some("<math.h>"), 3),
        ("ceil", "ceil()", "double ceil(x)", Function, Some("<math.h>"), 1),
        ("floor", "floor()", "double floor(x)", Function, Some("<math.h>"), 1),
        ("sin", "sin()", "double sin(x)", Function, Some("<math.h>"), 1),
        ("cos", "cos()", "double cos(x)", Function, Some("<math.h>"), 1),
        ("isalpha", "isalpha()", "isalpha(c)", Function, Some("<ctype.h>"), 1),
        ("isdigit", "isdigit()", "isdigit(c)", Function, Some("<ctype.h>"), 1),
        ("toupper", "toupper()", "toupper(c)", Function, Some("<ctype.h>"), 1),
        ("tolower", "tolower()", "tolower(c)", Function, Some("<ctype.h>"), 1),
        ("break", "break;", "Exit loop", Keyword, None, 0),
        ("continue", "continue;", "Next iteration", Keyword, None, 0),
        ("int", "int ", "Integer", Type, None, 0),
        ("char", "char ", "Character", Type, None, 0),
        ("float", "float ", "Float", Type, None, 0),
        ("double", "double ", "Double", Type, None, 0),
        ("void", "void ", "Void", Type, None, 0),
        ("long", "long ", "Long int", Type, None, 0),
        ("short", "short ", "Short int", Type, None, 0),
        ("unsigned", "unsigned ", "Unsigned", Keyword, None, 0),
        ("signed", "signed ", "Signed", Keyword, None, 0),
        ("const", "const ", "Constant", Keyword, None, 0),
        ("static", "static ", "Static", Keyword, None, 0),
        ("bool", "bool ", "Boolean", Type, Some("<stdbool.h>"), 0),
        ("size_t", "size_t ", "Unsigned size", Type, None, 0),
        ("FILE", "FILE *", "File handle", Type, Some("<stdio.h>"), 0),
        ("NULL", "NULL", "Null pointer", Keyword, None, 0),
        ("true", "true", "Bool true", Keyword, Some("<stdbool.h>"), 0),
        ("false", "false", "Bool false", Keyword, Some("<stdbool.h>"), 0),
        ("INT_MAX", "INT_MAX", "Max int", Keyword, Some("<limits.h>"), 0),
        ("INT_MIN", "INT_MIN", "Min int", Keyword, Some("<limits.h>"), 0),
    ];

    raw.iter()
        .map(|(l, ins, d, k, hdr, back)| CompletionItem {
            label: (*l).to_string(),
            insert: (*ins).to_string(),
            detail: d,
            kind: *k,
            header: *hdr,
            cursor_back: *back,
        })
        .collect()
}

/// Collects identifiers from actual code only (ignoring `//`, `/* ... */` comments and string literals).
fn collect_local_idents(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let c = chars[i];
        // Skip single-line comments
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Skip block comments
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < len && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip string & char literals
        if c == '"' || c == '\'' {
            let q = c;
            i += 1;
            while i < len && chars[i] != q && chars[i] != '\n' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(len);
            continue;
        }
        // Skip #include lines
        if c == '#' {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < len && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            if i - start >= 2 {
                let ident: String = chars[start..i].iter().collect();
                set.insert(ident);
            }
        } else {
            i += 1;
        }
    }
    set
}

fn build_completions(text: &str, prefix: &str) -> Vec<CompletionItem> {
    let pref_low = prefix.to_lowercase();
    let mut seen = BTreeSet::new();
    let mut exact_prefix = vec![];
    let mut contains = vec![];

    for item in c_snippets() {
        let lbl_low = item.label.to_lowercase();
        if lbl_low == pref_low {
            continue;
        }
        if lbl_low.starts_with(&pref_low) {
            seen.insert(item.label.clone());
            exact_prefix.push(item);
        } else if pref_low.len() >= 2 && lbl_low.contains(&pref_low) {
            seen.insert(item.label.clone());
            contains.push(item);
        }
    }

    for ident in collect_local_idents(text) {
        if ident == prefix || seen.contains(&ident) {
            continue;
        }
        let low = ident.to_lowercase();
        if low.starts_with(&pref_low) {
            seen.insert(ident.clone());
            exact_prefix.push(CompletionItem {
                label: ident.clone(),
                insert: ident,
                detail: "local",
                kind: CompKind::Local,
                header: None,
                cursor_back: 0,
            });
        }
    }

    exact_prefix.extend(contains);
    exact_prefix.truncate(8);
    exact_prefix
}

// ───────────────────────────── Persistent config ─────────────────────────────

