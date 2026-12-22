// Two-Pane IntelliSense Autocomplete Popup (Suggestion List + Live Explanation & Preview Drawer).
//
// Renders a non-intrusive floating completion popup positioned strictly below or above
// the active typing line, with a smooth virtual windowed list, custom scrollbar thumb,
// keyboard/mouse selection, and a live documentation/code-preview drawer.

impl App {
    fn draw_autocomplete_popup(
        &mut self,
        ctx: &egui::Context,
        is_dark: bool,
        eid: egui::Id,
        row_h: f32,
        accept_ac: &mut Option<(egui::Id, usize)>,
    ) {
                    // Two-Pane IntelliSense Popup (Suggestion List + Live Explanation & Code Preview)
                    if self.ac.open
                        && self.ac.show_popup
                        && !self.ac.items.is_empty()
                        && accept_ac.is_none()
                    {
                        let screen = ctx.screen_rect();
                        let list_w = 304.0_f32;
                        let doc_w = 262.0_f32;
                        let pane_gap = 6.0_f32;
                        let show_doc_pane = screen.width() > 640.0;
                        let total_w = if show_doc_pane {
                            list_w + pane_gap + doc_w
                        } else {
                            list_w
                        };

                        let visible_rows = self.ac.items.len().min(8);
                        let row_item_h = 26.0_f32;
                        let list_scroll_h = visible_rows as f32 * row_item_h + 4.0;
                        // Exact total popup height: header(24) + list_scroll_h + footer(24) + margins(14)
                        let actual_h = 24.0 + list_scroll_h + 24.0 + 14.0;

                        // Compute exact cursor line bounds so the popup NEVER covers active typing
                        let anchor_x = self.ac.popup_pos.x;
                        let cur_bot_y = self.ac.popup_pos.y;
                        let cur_top_y = cur_bot_y - row_h;

                        let mut x = anchor_x + 18.0;
                        if x + total_w > screen.right() - 12.0 {
                            x = (screen.right() - total_w - 12.0).max(screen.left() + 12.0);
                        }
                        // Prefer strictly BELOW the active line; if near bottom edge, flip strictly ABOVE
                        // with a guaranteed 12px clearance above the active typing line!
                        let y = if cur_bot_y + 10.0 + actual_h <= screen.bottom() - 28.0 {
                            cur_bot_y + 10.0
                        } else {
                            (cur_top_y - actual_h - 12.0).max(screen.top() + 12.0)
                        };
                        let pos = Pos2::new(x, y);

                        let (
                            pop_bg,
                            pop_border,
                            header_bg,
                            sel_bg,
                            sel_border,
                            hover_bg,
                            lbl_col,
                            match_col,
                            detail_col,
                            foot_bg,
                            foot_col,
                            code_bg,
                            code_fg,
                        ) = if is_dark {
                            (
                                Color32::from_rgb(20, 24, 33),
                                Color32::from_rgb(52, 62, 82),
                                Color32::from_rgb(25, 30, 42),
                                Color32::from_rgb(31, 66, 114),
                                Color32::from_rgb(76, 148, 255),
                                Color32::from_rgb(32, 38, 52),
                                Color32::from_rgb(232, 238, 248),
                                Color32::from_rgb(104, 198, 255),
                                Color32::from_rgb(138, 150, 170),
                                Color32::from_rgb(16, 19, 27),
                                Color32::from_rgb(122, 134, 154),
                                Color32::from_rgb(13, 16, 23),
                                Color32::from_rgb(206, 222, 242),
                            )
                        } else {
                            (
                                Color32::from_rgb(255, 255, 255),
                                Color32::from_rgb(204, 214, 228),
                                Color32::from_rgb(243, 246, 252),
                                Color32::from_rgb(225, 238, 255),
                                Color32::from_rgb(37, 99, 235),
                                Color32::from_rgb(241, 245, 251),
                                Color32::from_rgb(24, 30, 40),
                                Color32::from_rgb(22, 92, 204),
                                Color32::from_rgb(98, 110, 128),
                                Color32::from_rgb(246, 248, 252),
                                Color32::from_rgb(105, 116, 132),
                                Color32::from_rgb(245, 247, 251),
                                Color32::from_rgb(30, 40, 56),
                            )
                        };

                        let ac_font = self.editor_font_style.font_id(13.0);
                        let pref_low = self.ac.prefix.to_lowercase();
                        let mut hovered_idx: Option<usize> = None;

                        let area_resp = egui::Area::new(egui::Id::new("autocomplete_popup"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(pos)
                            .show(ctx, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = pane_gap;

                                    // ── Left Pane: Suggestion List ──
                                    egui::Frame::popup(ui.style())
                                        .fill(pop_bg)
                                        .stroke(Stroke::new(1.0_f32, pop_border))
                                        .rounding(9.0)
                                        .inner_margin(Margin::same(0.0))
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                            ui.set_width(list_w);
                                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                                            // Sleek header bar
                                            egui::Frame::none()
                                                .fill(header_bg)
                                                .rounding(egui::Rounding {
                                                    nw: 8.5,
                                                    ne: 8.5,
                                                    sw: 0.0,
                                                    se: 0.0,
                                                })
                                                .inner_margin(Margin::symmetric(10.0, 5.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(list_w - 20.0);
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Suggestions")
                                                                .size(11.0)
                                                                .strong()
                                                                .color(detail_col),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{} matches",
                                                                        self.ac.items.len()
                                                                    ))
                                                                    .size(10.5)
                                                                    .color(foot_col),
                                                                );
                                                            },
                                                        );
                                                    });
                                                });

                                            // Silky-smooth virtual windowed list (zero clunky scrollbar, zero scroll-snap fighting)
                                            let total_items = self.ac.items.len();
                                            let max_top = total_items.saturating_sub(visible_rows);
                                            let scroll_id = egui::Id::new("ac_win_scroll_top");
                                            let last_sel_id = egui::Id::new("ac_win_last_sel");
                                            let mut scroll_top: usize = ctx
                                                .data(|d| d.get_temp(scroll_id))
                                                .unwrap_or(0)
                                                .min(max_top);
                                            let last_sel: usize = ctx
                                                .data(|d| d.get_temp(last_sel_id))
                                                .unwrap_or(usize::MAX);
                                            if self.ac.selected != last_sel {
                                                if self.ac.selected < scroll_top {
                                                    scroll_top = self.ac.selected;
                                                } else if self.ac.selected >= scroll_top + visible_rows {
                                                    scroll_top = self
                                                        .ac
                                                        .selected
                                                        .saturating_sub(visible_rows - 1);
                                                }
                                            }
                                            let saved_list_rect: Option<egui::Rect> = ctx
                                                .data(|d| d.get_temp(egui::Id::new("ac_last_combined_rect")));
                                            let pointer_over_list = saved_list_rect
                                                .and_then(|r| {
                                                    ctx.input(|i| i.pointer.hover_pos().map(|p| r.contains(p)))
                                                })
                                                .unwrap_or(false);
                                            if pointer_over_list && max_top > 0 {
                                                let dy = ctx.input(|i| i.raw_scroll_delta.y);
                                                if dy < -4.0 {
                                                    scroll_top = (scroll_top + 1).min(max_top);
                                                } else if dy > 4.0 {
                                                    scroll_top = scroll_top.saturating_sub(1);
                                                }
                                            }
                                            scroll_top = scroll_top.min(max_top);
                                            ctx.data_mut(|d| {
                                                d.insert_temp(scroll_id, scroll_top);
                                                d.insert_temp(last_sel_id, self.ac.selected);
                                            });

                                            let list_frame = egui::Frame::none()
                                                .inner_margin(Margin::symmetric(5.0, 4.0))
                                                .show(ui, |ui| {
                                                    ui.vertical(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                vec2(0.0, 2.0);
                                                            let inner_row_w = if max_top > 0 {
                                                                list_w - 18.0
                                                            } else {
                                                                list_w - 10.0
                                                            };
                                                            let end_idx = (scroll_top + visible_rows).min(total_items);
                                                            for i in scroll_top..end_idx {
                                                                let item = &self.ac.items[i];
                                                                let selected =
                                                                    i == self.ac.selected;
                                                                let (row_rect, row_resp) = ui
                                                                    .allocate_exact_size(
                                                                        vec2(
                                                                            inner_row_w,
                                                                            row_item_h - 2.0,
                                                                        ),
                                                                        Sense::click(),
                                                                    );
                                                                let hovered = row_resp.hovered();
                                                                if hovered {
                                                                    hovered_idx = Some(i);
                                                                    ui.ctx().set_cursor_icon(
                                                                        egui::CursorIcon::PointingHand,
                                                                    );
                                                                }
                                                                let p = ui.painter();

                                                                if selected {
                                                                    p.rect_filled(
                                                                        row_rect, 5.5, sel_bg,
                                                                    );
                                                                    let accent =
                                                                        egui::Rect::from_min_size(
                                                                            row_rect.min
                                                                                + vec2(1.5, 3.5),
                                                                            vec2(
                                                                                2.6,
                                                                                row_rect.height()
                                                                                    - 7.0,
                                                                            ),
                                                                        );
                                                                    p.rect_filled(
                                                                        accent, 1.5, sel_border,
                                                                    );
                                                                } else if hovered {
                                                                    p.rect_filled(
                                                                        row_rect, 5.5, hover_bg,
                                                                    );
                                                                }

                                                                // Crisp kind badge
                                                                let (badge_txt, badge_col) =
                                                                    item.kind.badge();
                                                                let badge_rect =
                                                                    egui::Rect::from_center_size(
                                                                        Pos2::new(
                                                                            row_rect.left() + 16.0,
                                                                            row_rect.center().y,
                                                                        ),
                                                                        vec2(17.0, 17.0),
                                                                    );
                                                                p.rect_filled(
                                                                    badge_rect,
                                                                    4.5,
                                                                    Color32::from_rgba_unmultiplied(
                                                                        badge_col.r(),
                                                                        badge_col.g(),
                                                                        badge_col.b(),
                                                                        if is_dark { 44 } else { 34 },
                                                                    ),
                                                                );
                                                                p.text(
                                                                    badge_rect.center(),
                                                                    Align2::CENTER_CENTER,
                                                                    badge_txt,
                                                                    FontId::monospace(11.0),
                                                                    badge_col,
                                                                );

                                                                // Label with matched prefix highlighted (cleanly capped so it never touches right kind tag)
                                                                let disp_lbl: String =
                                                                    if item.label.chars().count()
                                                                        > 23
                                                                    {
                                                                        format!(
                                                                            "{}…",
                                                                            item.label
                                                                                .chars()
                                                                                .take(22)
                                                                                .collect::<String>()
                                                                        )
                                                                    } else {
                                                                        item.label.clone()
                                                                    };
                                                                let mut lbl_job =
                                                                    LayoutJob::default();
                                                                let lbl_low =
                                                                    disp_lbl.to_lowercase();
                                                                if !pref_low.is_empty()
                                                                    && lbl_low
                                                                        .starts_with(&pref_low)
                                                                {
                                                                    let split_at = disp_lbl
                                                                        .char_indices()
                                                                        .nth(
                                                                            self.ac
                                                                                .prefix
                                                                                .chars()
                                                                                .count(),
                                                                        )
                                                                        .map(|(b, _)| b)
                                                                        .unwrap_or(disp_lbl.len());
                                                                    lbl_job.append(
                                                                        &disp_lbl[..split_at],
                                                                        0.0,
                                                                        TextFormat {
                                                                            font_id: ac_font
                                                                                .clone(),
                                                                            color: match_col,
                                                                            ..Default::default()
                                                                        },
                                                                    );
                                                                    lbl_job.append(
                                                                        &disp_lbl[split_at..],
                                                                        0.0,
                                                                        TextFormat {
                                                                            font_id: ac_font
                                                                                .clone(),
                                                                            color: lbl_col,
                                                                            ..Default::default()
                                                                        },
                                                                    );
                                                                } else {
                                                                    lbl_job.append(
                                                                        &disp_lbl,
                                                                        0.0,
                                                                        TextFormat {
                                                                            font_id: ac_font
                                                                                .clone(),
                                                                            color: lbl_col,
                                                                            ..Default::default()
                                                                        },
                                                                    );
                                                                }
                                                                let galley = ui
                                                                    .fonts(|f| f.layout_job(lbl_job));
                                                                p.galley(
                                                                    Pos2::new(
                                                                        row_rect.left() + 31.0,
                                                                        row_rect.center().y
                                                                            - galley.size().y * 0.5,
                                                                    ),
                                                                    galley,
                                                                    lbl_col,
                                                                );

                                                                // Clean right-aligned kind tag (never collides with label!)
                                                                p.text(
                                                                    Pos2::new(
                                                                        row_rect.right() - 8.0,
                                                                        row_rect.center().y,
                                                                    ),
                                                                    Align2::RIGHT_CENTER,
                                                                    item.kind.kind_name(),
                                                                    FontId::proportional(10.5),
                                                                    if selected {
                                                                        match_col
                                                                    } else {
                                                                        foot_col
                                                                    },
                                                                );

                                                                if row_resp.clicked() {
                                                                    *accept_ac = Some((eid, i));
                                                                    ctx.memory_mut(|m| {
                                                                        m.request_focus(eid)
                                                                    });
                                                                }
                                                            }
                                                    });
                                                });
                                            // Sleek 3.5px minimal scroll indicator pill when > 8 matches
                                            if max_top > 0 {
                                                let lr = list_frame.response.rect;
                                                let track_top = lr.top() + 5.0;
                                                let track_h = (lr.height() - 10.0).max(20.0);
                                                let thumb_h = (track_h
                                                    * (visible_rows as f32 / total_items as f32))
                                                    .clamp(22.0, track_h);
                                                let frac = scroll_top as f32 / max_top as f32;
                                                let thumb_y = track_top + (track_h - thumb_h) * frac;
                                                let thumb_rect = egui::Rect::from_min_size(
                                                    Pos2::new(lr.right() - 5.5, thumb_y),
                                                    vec2(3.5, thumb_h),
                                                );
                                                ui.painter().rect_filled(
                                                    thumb_rect,
                                                    2.0,
                                                    if is_dark {
                                                        Color32::from_rgba_unmultiplied(140, 160, 192, 130)
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(100, 118, 148, 120)
                                                    },
                                                );
                                            }

                                            // Sleek recessed footer
                                            egui::Frame::none()
                                                .fill(foot_bg)
                                                .rounding(egui::Rounding {
                                                    nw: 0.0,
                                                    ne: 0.0,
                                                    sw: 8.5,
                                                    se: 8.5,
                                                })
                                                .inner_margin(Margin::symmetric(10.0, 5.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(list_w - 20.0);
                                                    ui.label(
                                                        RichText::new(
                                                            "Up/Down Move · Tab/Enter Insert · Esc Close",
                                                        )
                                                        .size(10.5)
                                                        .color(foot_col),
                                                    );
                                                });
                                            });
                                        });

                                    // ── Right Pane: Live Explanation & Code Preview Drawer ──
                                    if show_doc_pane {
                                        let preview_idx = hovered_idx
                                            .unwrap_or(self.ac.selected)
                                            .min(self.ac.items.len().saturating_sub(1));
                                        if let Some(active_item) = self.ac.items.get(preview_idx) {
                                            let (_, b_col) = active_item.kind.badge();
                                            egui::Frame::popup(ui.style())
                                                .fill(pop_bg)
                                                .stroke(Stroke::new(1.0_f32, pop_border))
                                                .rounding(9.0)
                                                .inner_margin(Margin::same(10.0))
                                                .show(ui, |ui| {
                                                    ui.vertical(|ui| {
                                                    ui.set_width(doc_w - 20.0);
                                                    ui.spacing_mut().item_spacing.y = 6.0;

                                                    // Top pill row: Kind + Auto-Header badge
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            vec2(5.0, 4.0);
                                                        egui::Frame::none()
                                                            .fill(Color32::from_rgba_unmultiplied(
                                                                b_col.r(),
                                                                b_col.g(),
                                                                b_col.b(),
                                                                if is_dark { 42 } else { 30 },
                                                            ))
                                                            .rounding(5.0)
                                                            .inner_margin(Margin::symmetric(
                                                                6.0, 2.0,
                                                            ))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(
                                                                        active_item.kind.kind_name(),
                                                                    )
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .color(b_col),
                                                                );
                                                            });

                                                        if let Some(hdr) = active_item.header {
                                                            let needs_hdr =
                                                                self.tabs.get(self.active).map(|t| !has_header(&t.text, hdr)).unwrap_or(false);
                                                            let hdr_col = if needs_hdr {
                                                                Color32::from_rgb(52, 211, 153)
                                                            } else {
                                                                detail_col
                                                            };
                                                            egui::Frame::none()
                                                                .fill(header_bg)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32, pop_border,
                                                                ))
                                                                .rounding(5.0)
                                                                .inner_margin(Margin::symmetric(
                                                                    6.0, 2.0,
                                                                ))
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new(if needs_hdr {
                                                                            format!("+{hdr}")
                                                                        } else {
                                                                            hdr.to_string()
                                                                        })
                                                                        .size(10.5)
                                                                        .color(hdr_col),
                                                                    );
                                                                });
                                                        }
                                                    });

                                                    // Full symbol / snippet title
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&active_item.label)
                                                                .font(FontId::monospace(12.2))
                                                                .strong()
                                                                .color(lbl_col),
                                                        )
                                                        .wrap(),
                                                    );

                                                    // Full explanation text
                                                    if !active_item.detail.trim().is_empty() {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&active_item.detail)
                                                                    .size(11.8)
                                                                    .color(detail_col),
                                                            )
                                                            .wrap(),
                                                        );
                                                    }

                                                    // Live Code Preview Card (up to 7 lines)
                                                    let raw_lines: Vec<&str> =
                                                        active_item.insert.lines().collect();
                                                    if !raw_lines.is_empty() {
                                                        let max_prev = 7usize;
                                                        let mut prev = raw_lines
                                                            .iter()
                                                            .take(max_prev)
                                                            .copied()
                                                            .collect::<Vec<_>>()
                                                            .join("\n");
                                                        if raw_lines.len() > max_prev {
                                                            prev.push_str(&format!(
                                                                "\n// +{} more lines",
                                                                raw_lines.len() - max_prev
                                                            ));
                                                        }
                                                        egui::Frame::none()
                                                            .fill(code_bg)
                                                            .stroke(Stroke::new(
                                                                1.0_f32, pop_border,
                                                            ))
                                                            .rounding(6.0)
                                                            .inner_margin(Margin::symmetric(
                                                                8.0, 6.0,
                                                            ))
                                                            .show(ui, |ui| {
                                                                ui.vertical(|ui| {
                                                                ui.set_width(doc_w - 36.0);
                                                                ui.label(
                                                                    RichText::new("Preview")
                                                                        .size(10.0)
                                                                        .color(foot_col),
                                                                );
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(prev)
                                                                            .font(FontId::monospace(
                                                                                11.2,
                                                                            ))
                                                                            .color(code_fg),
                                                                    )
                                                                    .wrap(),
                                                                );
                                                                });
                                                            });
                                                    }
                                                    });
                                                });
                                        }
                                    }
                                });
                            });
                        ctx.data_mut(|d| {
                            d.insert_temp(
                                egui::Id::new("ac_last_combined_rect"),
                                area_resp.response.rect,
                            )
                        });
                    }

    }
}
