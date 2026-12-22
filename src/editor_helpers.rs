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
    is_dark: bool,
    custom_bg: Option<[u8; 3]>,
    custom_btn: Option<[u8; 3]>,
    ui_compact: bool,
    ui_rounding: f32,
) {
    let r = ui_rounding.clamp(2.0, 12.0);
    let win_r = (r + 3.0).clamp(4.0, 14.0);
    let mut visuals = if is_dark {
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::from_rgb(20, 24, 33);
        v.window_fill = Color32::from_rgb(24, 29, 40);
        v.extreme_bg_color = Color32::from_rgb(13, 17, 23);
        v.faint_bg_color = Color32::from_rgb(27, 33, 45);
        v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(48, 57, 74));
        v.window_rounding = egui::Rounding::same(win_r);
        v.menu_rounding = egui::Rounding::same((r + 2.0).clamp(4.0, 12.0));
        v.selection.bg_fill = Color32::from_rgb(42, 92, 176);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(226, 238, 255));
        v.hyperlink_color = Color32::from_rgb(108, 178, 255);
        v.widgets.noninteractive.bg_fill = Color32::from_rgb(24, 29, 40);
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(20, 24, 33);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(44, 52, 68));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(218, 226, 238));
        v.widgets.noninteractive.rounding = egui::Rounding::same(r);
        v.widgets.inactive.bg_fill = Color32::from_rgb(33, 39, 53);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(28, 34, 46);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 61, 80));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(228, 235, 246));
        v.widgets.inactive.rounding = egui::Rounding::same(r);
        v.widgets.hovered.bg_fill = Color32::from_rgb(43, 52, 70);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 46, 62);
        v.widgets.hovered.bg_stroke = Stroke::new(1.1_f32, Color32::from_rgb(92, 152, 248));
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.hovered.rounding = egui::Rounding::same(r);
        v.widgets.active.bg_fill = Color32::from_rgb(46, 125, 225);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(46, 125, 225);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.active.rounding = egui::Rounding::same(r);
        v.widgets.open.bg_fill = Color32::from_rgb(38, 46, 62);
        v.widgets.open.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(76, 134, 232));
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.open.rounding = egui::Rounding::same(r);
        v
    } else {
        // Studio-grade Light Mode (VS Code Light+ / GitHub Light inspired crisp contrast)
        let mut v = egui::Visuals::light();
        v.panel_fill = Color32::from_rgb(243, 246, 250);
        v.window_fill = Color32::from_rgb(252, 253, 255);
        v.extreme_bg_color = Color32::from_rgb(255, 255, 255);
        v.faint_bg_color = Color32::from_rgb(236, 241, 248);
        v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(198, 208, 224));
        v.window_rounding = egui::Rounding::same(win_r);
        v.menu_rounding = egui::Rounding::same((r + 2.0).clamp(4.0, 12.0));
        // Soft sky-blue selection with crisp dark ink so selected code & text stay 100% legible
        v.selection.bg_fill = Color32::from_rgb(191, 219, 254);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(15, 23, 42));
        v.hyperlink_color = Color32::from_rgb(29, 78, 216);
        v.widgets.noninteractive.bg_fill = Color32::from_rgb(246, 248, 252);
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(243, 246, 250);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(209, 217, 229));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(30, 41, 59));
        v.widgets.noninteractive.rounding = egui::Rounding::same(r);
        // Elevated crisp white idle buttons with clean slate borders & dark ink
        v.widgets.inactive.bg_fill = Color32::from_rgb(255, 255, 255);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(248, 250, 253);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(201, 210, 224));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(24, 34, 48));
        v.widgets.inactive.rounding = egui::Rounding::same(r);
        v.widgets.hovered.bg_fill = Color32::from_rgb(236, 243, 254);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(239, 245, 254);
        v.widgets.hovered.bg_stroke = Stroke::new(1.1_f32, Color32::from_rgb(59, 130, 246));
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(15, 23, 42));
        v.widgets.hovered.rounding = egui::Rounding::same(r);
        v.widgets.active.bg_fill = Color32::from_rgb(37, 99, 235);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(37, 99, 235);
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.active.rounding = egui::Rounding::same(r);
        v.widgets.open.bg_fill = Color32::from_rgb(236, 243, 254);
        v.widgets.open.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(59, 130, 246));
        v.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(15, 23, 42));
        v.widgets.open.rounding = egui::Rounding::same(r);
        v
    };
    if let Some([r_c, g_c, b_c]) = custom_bg {
        let base = Color32::from_rgb(r_c, g_c, b_c);
        let luma = 0.299 * r_c as f32 + 0.587 * g_c as f32 + 0.114 * b_c as f32;
        visuals.panel_fill = base;
        visuals.window_fill = base;
        visuals.extreme_bg_color = if luma < 128.0 {
            Color32::from_rgb(r_c.saturating_sub(6), g_c.saturating_sub(6), b_c.saturating_sub(6))
        } else {
            Color32::from_rgb(
                r_c.saturating_add(6),
                g_c.saturating_add(6),
                b_c.saturating_add(6),
            )
        };
    }
    if let Some(btn_rgb) = custom_btn {
        let accent = Color32::from_rgb(btn_rgb[0], btn_rgb[1], btn_rgb[2]);
        let fg = contrast_fg(accent);
        if is_dark {
            visuals.selection.bg_fill = blend_rgb([20, 24, 33], btn_rgb, 0.55);
            visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        } else {
            visuals.selection.bg_fill = blend_rgb([255, 255, 255], btn_rgb, 0.24);
            visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(15, 23, 42));
        }
        visuals.widgets.active.bg_fill = accent;
        visuals.widgets.active.weak_bg_fill = accent;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, fg);
        let base_surface = if is_dark { [33, 39, 53] } else { [255, 255, 255] };
        let idle_fill = blend_rgb(base_surface, btn_rgb, if is_dark { 0.06 } else { 0.02 });
        let hover_fill = blend_rgb(base_surface, btn_rgb, if is_dark { 0.22 } else { 0.11 });
        visuals.widgets.inactive.bg_fill = idle_fill;
        visuals.widgets.inactive.weak_bg_fill = if is_dark {
            blend_rgb([28, 34, 46], btn_rgb, 0.04)
        } else {
            Color32::from_rgb(248, 250, 253)
        };
        visuals.widgets.inactive.bg_stroke = Stroke::new(
            1.0_f32,
            if is_dark {
                blend_rgb([52, 61, 80], btn_rgb, 0.20)
            } else {
                Color32::from_rgb(201, 210, 224)
            },
        );
        visuals.widgets.hovered.bg_fill = hover_fill;
        visuals.widgets.hovered.weak_bg_fill = hover_fill;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.15_f32, accent);
    }
    ctx.set_visuals(visuals);
    let mut style = (*ctx.style()).clone();
    style.interaction.selectable_labels = false;
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    if ui_compact {
        style.spacing.item_spacing = vec2(5.0, 4.0);
        style.spacing.button_padding = vec2(7.0, 3.0);
        style.spacing.window_margin = Margin::same(10.0);
    } else {
        style.spacing.item_spacing = vec2(7.0, 6.0);
        style.spacing.button_padding = vec2(9.0, 4.5);
        style.spacing.window_margin = Margin::same(14.0);
    }
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(if ui_compact { 13.2 } else { 14.0 }));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(if ui_compact { 12.8 } else { 13.5 }));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(if ui_compact { 11.4 } else { 12.0 }));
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

fn draw_c_logo_at(p: &egui::Painter, c: Pos2, size: f32, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let col = |r: u8, g: u8, b: u8, base_a: u8| -> Color32 {
        Color32::from_rgba_unmultiplied(r, g, b, ((base_a as f32) * a).round() as u8)
    };
    let r = size * 0.48;

    // Night / Moon half: deep cosmic midnight indigo
    p.circle_filled(c, r, col(18, 25, 58, 255));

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
        col(245, 142, 34, 255),
        Stroke::NONE,
    ));

    // Soft golden sun glow inside the right half
    p.circle_filled(
        c + vec2(r * 0.28, -r * 0.08),
        r * 0.42,
        col(255, 214, 74, 155),
    );

    // Subtle twilight sheen + two tiny silver stars on the moon half
    p.circle_filled(
        c + vec2(-r * 0.56, -r * 0.36),
        (size * 0.045).max(1.0),
        col(225, 236, 255, 255),
    );
    p.circle_filled(
        c + vec2(-r * 0.50, r * 0.44),
        (size * 0.035).max(0.9),
        col(185, 205, 255, 255),
    );

    // Luminous golden-moon outer rim
    p.circle_stroke(c, r, Stroke::new((size * 0.045).clamp(1.2_f32, 2.4_f32), col(252, 200, 92, 255)));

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
        Stroke::new(stroke_w, col(10, 14, 34, 150)),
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
        Stroke::new(stroke_w, col(255, 250, 236, 255)),
    ));

    // Tiny radiant sun orb tucked in the C opening
    p.circle_filled(
        c + vec2(arc_r * 0.72, 0.0),
        (size * 0.085).max(2.0),
        col(255, 232, 128, 255),
    );
}

fn draw_c_logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    draw_c_logo_at(ui.painter(), rect.center(), size, 1.0);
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
/// Locate `assets/icon.ico` relative to the current working directory or executable.
fn find_assets_ico() -> Option<PathBuf> {
    let candidates = [
        Some(PathBuf::from("assets").join("icon.ico")),
        std::env::current_exe().ok().and_then(|exe| {
            exe.parent().map(|d| d.join("assets").join("icon.ico"))
        }),
        std::env::current_exe().ok().and_then(|exe| {
            exe.parent()
                .and_then(|d| d.parent())
                .and_then(|d| d.parent())
                .map(|d| d.join("assets").join("icon.ico"))
        }),
    ];
    for c in candidates.into_iter().flatten() {
        if c.exists() {
            return Some(c);
        }
    }
    None
}

/// Minimal pure-Rust `.ico` loader (supports uncompressed 32-bit BGRA BMP entries).
fn load_assets_icon() -> Option<egui::IconData> {
    let path = find_assets_ico()?;
    let data = fs::read(&path).ok()?;
    if data.len() < 22 {
        return None;
    }
    let reserved = u16::from_le_bytes([data[0], data[1]]);
    let img_type = u16::from_le_bytes([data[2], data[3]]);
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    if reserved != 0 || img_type != 1 || count == 0 || data.len() < 6 + count * 16 {
        return load_icon_via_converter(&path);
    }

    // Pick the largest uncompressed 32-bit BMP entry (skip PNG-compressed frames).
    let mut best: Option<(u32, u32, usize, usize)> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        let w = if data[base] == 0 { 256u32 } else { data[base] as u32 };
        let h = if data[base + 1] == 0 { 256u32 } else { data[base + 1] as u32 };
        let bytes_in_res = u32::from_le_bytes([data[base + 8], data[base + 9], data[base + 10], data[base + 11]]) as usize;
        let offset = u32::from_le_bytes([data[base + 12], data[base + 13], data[base + 14], data[base + 15]]) as usize;
        if offset + bytes_in_res > data.len() || bytes_in_res < 40 {
            continue;
        }
        // Skip PNG signature
        if data[offset..].starts_with(b"\x89PNG") {
            continue;
        }
        let header_size = u32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]]) as usize;
        let bpp = u16::from_le_bytes([data[offset + 14], data[offset + 15]]);
        let compression = u32::from_le_bytes([data[offset + 16], data[offset + 17], data[offset + 18], data[offset + 19]]);
        if header_size < 40 || bpp != 32 || compression != 0 {
            continue;
        }
        let pixel_off = offset + header_size;
        let needed = (w * h * 4) as usize;
        if pixel_off + needed > data.len() {
            continue;
        }
        let replace = match best {
            None => true,
            Some((bw, bh, _, _)) => w * h > bw * bh,
        };
        if replace {
            best = Some((w, h, pixel_off, needed));
        }
    }

    let (w, h, pixel_off, needed) = match best {
        Some(v) => v,
        None => return load_icon_via_converter(&path),
    };
    let mut rgba = vec![0u8; needed];
    for y in 0..h as usize {
        let src_y = h as usize - 1 - y;
        for x in 0..w as usize {
            let si = pixel_off + (src_y * w as usize + x) * 4;
            let di = (y * w as usize + x) * 4;
            rgba[di] = data[si + 2];     // R
            rgba[di + 1] = data[si + 1]; // G
            rgba[di + 2] = data[si];     // B
            rgba[di + 3] = data[si + 3]; // A
        }
    }
    Some(egui::IconData { rgba, width: w, height: h })
}

/// Converts any `.ico` (including PNG-compressed 256x256 `.ico`) or `.png` to raw 128x128 RGBA bytes on Linux/macOS.
fn load_icon_via_converter(path: &Path) -> Option<egui::IconData> {
    #[cfg(unix)]
    {
        let out_raw = std::env::temp_dir().join("c_compiler_ide_icon_128.rgba");
        let size = 128u32;
        let expected = (size * size * 4) as usize;
        let src = path.to_string_lossy().to_string();
        let dst = format!("rgba:{}", out_raw.display());
        let ok = new_cmd("magick")
            .args([&format!("{src}[0]"), "-resize", "128x128!", "-depth", "8", &dst])
            .status()
            .map(|st| st.success())
            .unwrap_or(false)
            || new_cmd("convert")
                .args([&format!("{src}[0]"), "-resize", "128x128!", "-depth", "8", &dst])
                .status()
                .map(|st| st.success())
                .unwrap_or(false)
            || new_cmd("ffmpeg")
                .args(["-y", "-i", &src, "-vf", "scale=128:128", "-f", "rawvideo", "-pix_fmt", "rgba", &out_raw.to_string_lossy()])
                .status()
                .map(|st| st.success())
                .unwrap_or(false)
            || new_cmd("python3")
                .args([
                    "-c",
                    "import sys; from PIL import Image; open(sys.argv[2],'wb').write(Image.open(sys.argv[1]).convert('RGBA').resize((128,128)).tobytes())",
                    &src,
                    &out_raw.to_string_lossy(),
                ])
                .status()
                .map(|st| st.success())
                .unwrap_or(false);
        if ok {
            if let Ok(bytes) = fs::read(&out_raw) {
                if bytes.len() == expected {
                    return Some(egui::IconData {
                        rgba: bytes,
                        width: size,
                        height: size,
                    });
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    None
}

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
    #[cfg(target_os = "linux")]
    {
        let _ = icon;
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        const EMBEDDED_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
        let apps_dir = home.join(".local/share/applications");
        let hicolor_dir = home.join(".local/share/icons/hicolor/256x256/apps");
        let pixmaps_dir = home.join(".local/share/pixmaps");
        let _ = fs::create_dir_all(&apps_dir);
        let _ = fs::create_dir_all(&hicolor_dir);
        let _ = fs::create_dir_all(&pixmaps_dir);
        let png_dest = hicolor_dir.join("c-compiler-ide.png");
        let pixmap_dest = pixmaps_dir.join("c-compiler-ide.png");

        let _ = fs::write(&png_dest, EMBEDDED_ICON_PNG);
        let _ = fs::write(&pixmap_dest, EMBEDDED_ICON_PNG);

        if let Ok(exe) = std::env::current_exe() {
            let desktop = format!(
                "[Desktop Entry]\nType=Application\nName=C Compiler IDE\nGenericName=C IDE\nComment=Lightweight native Rust C Compiler IDE\nExec={}\nIcon={}\nTerminal=false\nCategories=Development;IDE;TextEditor;\nStartupWMClass=c-compiler-ide\n",
                exe.display(),
                png_dest.display()
            );
            let desktop_path = apps_dir.join("c-compiler-ide.desktop");
            let _ = fs::write(&desktop_path, &desktop);
            let desktop_dir = home.join("Desktop");
            if desktop_dir.is_dir() {
                let _ = fs::write(desktop_dir.join("c-compiler-ide.desktop"), &desktop);
            }
            let _ = new_cmd("gtk-update-icon-cache")
                .args(["-f", "-t", &home.join(".local/share/icons/hicolor").to_string_lossy()])
                .status();
            let _ = new_cmd("update-desktop-database")
                .arg(&apps_dir)
                .status();
            let _ = new_cmd("kbuildsycoca6").arg("--noincremental").status();
        }
    }
    #[cfg(all(not(windows), not(target_os = "linux")))]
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
    auto_close_pairs: bool,
    tab_size: u8,
) -> usize {
    let tab_spaces = " ".repeat(tab_size.clamp(2, 8) as usize);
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
                    let insert = format!("{indent}{tab_spaces}\n{indent}");
                    let b = char_to_byte(&tab.text, c_idx);
                    tab.text.insert_str(b, &insert);
                    let new_c = c_idx + indent.chars().count() + tab_spaces.len();
                    set_editor_cursor(ctx, eid, new_c);
                    return new_c;
                } else if ends_with_brace || !indent.is_empty() {
                    let mut insert = indent;
                    if ends_with_brace {
                        insert.push_str(&tab_spaces);
                    }
                    let added = insert.chars().count();
                    let b = char_to_byte(&tab.text, c_idx);
                    tab.text.insert_str(b, &insert);
                    let new_c = c_idx + added;
                    set_editor_cursor(ctx, eid, new_c);
                    return new_c;
                }
            }
            '(' | '{' | '[' if auto_close_pairs => {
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
                    let is_c_file = is_c_header_or_source(&tab.path);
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
            '"' | '\'' if auto_close_pairs => {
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

fn extract_token_prefix(
    text: &str,
    cursor_char: usize,
    manual_trigger: bool,
) -> Option<(usize, String)> {
    use c_intellisense::CursorContext;
    let total_chars = text.chars().count();
    if cursor_char > total_chars {
        return None;
    }
    // Never pop up mid-identifier when typing before existing word characters
    if !manual_trigger {
        if let Some(next) = text.chars().nth(cursor_char) {
            if next.is_alphanumeric() || next == '_' {
                return None;
            }
        }
    }

    match c_intellisense::classify_cursor_context(text, cursor_char) {
        CursorContext::InsideComment | CursorContext::InsideCharLiteral => None,
        CursorContext::InsideString {
            in_format_fn,
            after_percent,
            after_backslash,
            ..
        } => {
            if (in_format_fn && after_percent) || after_backslash {
                // `CompletionEngine` emits only the remaining tail for format/escape specs
                Some((cursor_char, String::new()))
            } else {
                None
            }
        }
        CursorContext::PreprocessorDirective { prefix } => {
            let pchars = prefix.chars().count();
            let before = cursor_char.saturating_sub(pchars);
            let start = if before > 0 && text.chars().nth(before - 1) == Some('#') {
                before - 1
            } else {
                before
            };
            Some((start, format!("#{prefix}")))
        }
        CursorContext::IncludeHeader { prefix, .. }
        | CursorContext::MemberAccess { prefix, .. }
        | CursorContext::TagPosition { prefix, .. } => {
            let start = cursor_char.saturating_sub(prefix.chars().count());
            Some((start, prefix))
        }
        CursorContext::CallArgument { prefix, .. } | CursorContext::Normal { prefix, .. } => {
            if prefix.is_empty() && !manual_trigger {
                return None;
            }
            if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let start = cursor_char.saturating_sub(prefix.chars().count());
            Some((start, prefix))
        }
    }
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
    c_intellisense::C_STD_CATALOG
        .iter()
        .find(|s| s.name == sym)
        .map(|s| s.header)
}

fn symbol_kind_to_comp(kind: c_intellisense::CSymbolKind) -> CompKind {
    use c_intellisense::CSymbolKind;
    match kind {
        CSymbolKind::Function => CompKind::Function,
        CSymbolKind::Snippet => CompKind::Snippet,
        CSymbolKind::Keyword => CompKind::Keyword,
        CSymbolKind::Struct
        | CSymbolKind::Union
        | CSymbolKind::Enum
        | CSymbolKind::Typedef => CompKind::Type,
        CSymbolKind::Header | CSymbolKind::Preprocessor => CompKind::Header,
        CSymbolKind::Field => CompKind::Field,
        CSymbolKind::Macro => CompKind::Macro,
        CSymbolKind::Constant | CSymbolKind::EnumMember | CSymbolKind::FormatSpec => {
            CompKind::Constant
        }
        CSymbolKind::Variable | CSymbolKind::Parameter => CompKind::Local,
    }
}

fn build_completions(
    engine: &c_intellisense::CompletionEngine,
    text: &str,
    cursor_char: usize,
    current_dir: Option<&Path>,
    smart_context: bool,
) -> Vec<CompletionItem> {
    let mut result: Vec<CompletionItem> = Vec::new();
    let mut seen_labels: std::collections::HashSet<String> = std::collections::HashSet::new();

    if smart_context {
        if let Some((_, pref)) = extract_token_prefix(text, cursor_char, false) {
            for item in smart_ai_c_completions(text, cursor_char, &pref) {
                if seen_labels.insert(item.label.clone()) {
                    result.push(item);
                }
            }
        }
    }

    let candidates = if smart_context {
        engine.complete_with_dir(text, cursor_char, current_dir)
    } else {
        let mut cfg = c_intellisense::CompletionConfig::default();
        cfg.smart_context = false;
        let basic = c_intellisense::CompletionEngine::new(cfg);
        basic.complete_with_dir(text, cursor_char, current_dir)
    };

    for c in candidates {
        if result.len() >= 12 {
            break;
        }
        if seen_labels.insert(c.label.clone()) {
            result.push(CompletionItem {
                label: c.label,
                insert: c.insert_text,
                detail: c.detail,
                kind: symbol_kind_to_comp(c.kind),
                header: c.required_header,
                cursor_back: c.cursor_back,
            });
        }
    }

    result
}
