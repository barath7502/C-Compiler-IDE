// ───────────────────────────── Shared UI Helpers & Components ─────────────────────────────

const INVALID_FILENAME_MSG: &str = "Name cannot contain \\ / : * ? \" < > |";

fn has_invalid_filename_chars(name: &str) -> bool {
    name.chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

fn show_modal_backdrop(ctx: &egui::Context, id: &str, alpha: u8) -> bool {
    let screen = ctx.screen_rect();
    let mut clicked = false;
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, alpha));
            clicked = resp.clicked();
        });
    clicked
}

fn ui_card_frame(fill: Color32, border: Color32, margin: f32) -> egui::Frame {
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(8.0)
        .inner_margin(Margin::same(margin))
}


fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Default)]
struct GithubModalActions {
    do_auth: bool,
    do_gh_disconnect: bool,
    do_refresh_repos: bool,
    do_publish: bool,
    do_select_publish: bool,
    do_publish_selected: Option<Vec<PathBuf>>,
    browse_dest: bool,
    select_detected_repo: Option<PathBuf>,
    clone_remote_url: Option<String>,
}

#[derive(Default)]
struct SetupModalActions {
    open_folder: bool,
    open_single_file: bool,
    do_install_compiler: bool,
    do_install_git: bool,
    do_install_git_portable: bool,
    do_browser_auth_now: bool,
}

impl App {
    /// Renders a polished 2.2s startup splash screen with the app logo and a smooth
    /// cubic ease-out fade transition into the main workspace.
    fn draw_splash_overlay(&mut self, ctx: &egui::Context, is_dark: bool) {
        if self.splash_done {
            return;
        }
        const HOLD_SECS: f32 = 2.15;
        const FADE_SECS: f32 = 0.50;
        const TOTAL_SECS: f32 = HOLD_SECS + FADE_SECS;

        let elapsed = self.splash_started.elapsed().as_secs_f32();
        if elapsed >= TOTAL_SECS {
            self.splash_done = true;
            return;
        }

        // Allow instant smooth skip on click or Escape/Enter/Space
        let skip_key = ctx.input(|i| {
            i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)
        });
        if skip_key && elapsed < HOLD_SECS {
            self.splash_started = Instant::now() - Duration::from_secs_f32(HOLD_SECS);
        }

        // Smooth ease-in (0.0..0.42s) and smooth cubic ease-out fade (2.15..2.65s)
        let fade_in = (elapsed / 0.42).clamp(0.0, 1.0);
        let ease_in = 1.0 - (1.0 - fade_in).powi(3);

        let overlay_alpha = if elapsed < HOLD_SECS {
            1.0_f32
        } else {
            let p = ((elapsed - HOLD_SECS) / FADE_SECS).clamp(0.0, 1.0);
            let ease_out = 1.0 - (1.0 - p).powi(3);
            (1.0 - ease_out).clamp(0.0, 1.0)
        };
        let content_alpha = (ease_in * overlay_alpha).clamp(0.0, 1.0);

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("startup_splash_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                if resp.clicked() && elapsed < HOLD_SECS {
                    self.splash_started = Instant::now() - Duration::from_secs_f32(HOLD_SECS);
                }
                let p = ui.painter();
                let bg_a = (255.0 * overlay_alpha).round() as u8;
                let bg_col = if is_dark {
                    Color32::from_rgba_unmultiplied(15, 18, 25, bg_a)
                } else {
                    Color32::from_rgba_unmultiplied(246, 248, 252, bg_a)
                };
                p.rect_filled(screen, 0.0, bg_col);

                let center = screen.center();
                let drift_y = (1.0 - ease_in) * 10.0 - (1.0 - overlay_alpha) * 12.0;
                let logo_center = Pos2::new(center.x, center.y - 36.0 + drift_y);
                let logo_scale = 0.88 + 0.12 * ease_in + (1.0 - overlay_alpha) * 0.04;
                let logo_size = 96.0 * logo_scale;

                // Subtle luminous ambient halo behind logo
                let pulse = 0.5 + 0.5 * (elapsed * 2.6).sin();
                let glow_r = logo_size * (0.64 + 0.04 * pulse);
                let glow_a = ((if is_dark { 34.0 } else { 28.0 }) * content_alpha).round() as u8;
                p.circle_filled(
                    logo_center,
                    glow_r,
                    Color32::from_rgba_unmultiplied(245, 166, 56, glow_a),
                );
                let ring_a = ((if is_dark { 75.0 } else { 65.0 }) * content_alpha).round() as u8;
                p.circle_stroke(
                    logo_center,
                    logo_size * 0.56,
                    Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(96, 152, 245, ring_a)),
                );

                // Crisp vector C Compiler logo
                draw_c_logo_at(p, logo_center, logo_size, content_alpha);

                // App title & tagline
                let title_a = (255.0 * content_alpha).round() as u8;
                let sub_a = (185.0 * content_alpha).round() as u8;
                let title_col = if is_dark {
                    Color32::from_rgba_unmultiplied(240, 244, 252, title_a)
                } else {
                    Color32::from_rgba_unmultiplied(22, 28, 40, title_a)
                };
                let sub_col = if is_dark {
                    Color32::from_rgba_unmultiplied(158, 170, 192, sub_a)
                } else {
                    Color32::from_rgba_unmultiplied(88, 98, 118, sub_a)
                };

                p.text(
                    Pos2::new(center.x, logo_center.y + 72.0),
                    Align2::CENTER_CENTER,
                    APP_NAME,
                    FontId::proportional(24.0),
                    title_col,
                );
                p.text(
                    Pos2::new(center.x, logo_center.y + 98.0),
                    Align2::CENTER_CENTER,
                    "Modern Desktop C Development Environment",
                    FontId::proportional(13.0),
                    sub_col,
                );

                // Smooth progress bar
                let bar_w = 180.0_f32;
                let bar_h = 3.5_f32;
                let bar_y = logo_center.y + 122.0;
                let bar_rect = egui::Rect::from_center_size(
                    Pos2::new(center.x, bar_y),
                    vec2(bar_w, bar_h),
                );
                let track_a = ((if is_dark { 55.0 } else { 45.0 }) * content_alpha).round() as u8;
                p.rect_filled(
                    bar_rect,
                    2.0,
                    if is_dark {
                        Color32::from_rgba_unmultiplied(255, 255, 255, track_a)
                    } else {
                        Color32::from_rgba_unmultiplied(30, 41, 59, track_a)
                    },
                );
                let prog = (elapsed / HOLD_SECS).clamp(0.0, 1.0);
                let smooth_prog = 1.0 - (1.0 - prog).powi(2);
                let fill_rect = egui::Rect::from_min_size(
                    bar_rect.min,
                    vec2((bar_w * smooth_prog).max(4.0), bar_h),
                );
                p.rect_filled(
                    fill_rect,
                    2.0,
                    Color32::from_rgba_unmultiplied(
                        56,
                        139,
                        253,
                        (245.0 * content_alpha).round() as u8,
                    ),
                );
            });

        ctx.request_repaint();
    }
}
