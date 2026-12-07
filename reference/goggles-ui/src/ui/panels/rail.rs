//! Left rail (§4.4): 200 px, fixed, never scrolls.
//! The route list is drawn by iterating `ROUTES`, so a new route needs no arm
//! here — order comes from that table, not from this file.
//! The selection is `app.route`, compared by equality per row; nothing local
//! is kept. Activity carries an in-flight counter while requests are out.
use crate::app::{App, ROUTES};
use crate::backend::fake::Scenario;
use crate::backend::{Health, Source};
use crate::domain::state::ALL_STATES;
use crate::ui::theme::{self, BG, HOVER, SURFACE_RAISE, TEXT, TEXT_DIM, TEXT_FAINT};
use crate::ui::widgets::Tone;
use egui::{Align2, Frame, Id, Margin, Pos2, Rect, RichText, Sense, SidePanel};

pub fn show(app: &mut App, ctx: &egui::Context) {
    let accent = app.theme.accent;
    SidePanel::left("rail")
        .exact_width(theme::RAIL_W)
        .resizable(false)
        .frame(Frame::new().fill(BG).inner_margin(Margin::same(8)))
        .show(ctx, |ui| {
            let in_flight = app.in_flight();
            for (route, label) in ROUTES {
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), theme::ROW),
                    Sense::click(),
                );
                let selected = app.route == route;
                let p = ui.painter();
                if selected {
                    p.rect_filled(rect, theme::R_CONTROL, SURFACE_RAISE);
                    p.rect_filled(
                        Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
                        0.0,
                        accent,
                    );
                } else if resp.hovered() {
                    p.rect_filled(rect, theme::R_CONTROL, HOVER);
                }
                let font = if selected {
                    theme::semibold(theme::FS_13)
                } else {
                    theme::regular(theme::FS_13)
                };
                let color = if selected || resp.hovered() {
                    TEXT
                } else {
                    TEXT_DIM
                };
                p.text(
                    Pos2::new(rect.left() + theme::S3, rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    font,
                    color,
                );
                if route == crate::app::Route::Activity && in_flight > 0 {
                    p.text(
                        Pos2::new(rect.right() - theme::S3, rect.center().y),
                        Align2::RIGHT_CENTER,
                        in_flight.to_string(),
                        theme::mono(theme::FS_11),
                        accent,
                    );
                }
                if resp.clicked() {
                    app.route = route;
                }
                ui.add_space(-theme::S2 + 2.0);
            }

            // Footer pinned to the bottom: which backend this window talks to,
            // and (dev builds only) the transport switcher.
            let bottom_h = if app.dev_tools { 112.0 } else { 52.0 };
            let avail = ui.available_rect_before_wrap();
            let foot = Rect::from_min_max(
                Pos2::new(avail.left(), avail.bottom() - bottom_h),
                avail.max,
            );
            let mut ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(foot)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            ui.spacing_mut().item_spacing.y = theme::S1;
            if app.dev_tools {
                ui.label(
                    RichText::new("Dev transport")
                        .font(theme::regular(theme::FS_11))
                        .color(TEXT_FAINT),
                );
                let mut pick = app.source.clone();
                let real = match &app.source {
                    Source::Process(p) => Source::Process(p.clone()),
                    Source::Fake(_) => {
                        Source::Process(std::env::var_os("GOGGLES_BACKEND").map(Into::into))
                    }
                };
                egui::ComboBox::from_id_salt(Id::new("dev-source"))
                    .width(ui.available_width())
                    .selected_text(RichText::new(pick.label()).font(theme::regular(theme::FS_12)))
                    .show_ui(&mut ui, |ui| {
                        ui.selectable_value(&mut pick, real.clone(), real.label());
                        for s in ALL_STATES {
                            let src = Source::Fake(Scenario::State(s));
                            let l = src.label();
                            ui.selectable_value(&mut pick, src, l);
                        }
                        let hang = Source::Fake(Scenario::Hang);
                        let l = hang.label();
                        ui.selectable_value(&mut pick, hang, l);
                    });
                if pick != app.source {
                    app.switch_source(pick);
                }
                ui.add_space(theme::S2);
            }
            let tone = match app.health {
                Health::Alive => Tone::Ok,
                Health::Starting => Tone::Active,
                _ => Tone::Bad,
            };
            let short = match &app.health {
                Health::Alive => "running",
                Health::Starting => "starting",
                Health::Missing(_) => "not running",
                Health::Unresponsive { .. } => "unresponsive",
                Health::Exited { .. } => "exited",
            };
            let r = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                crate::ui::widgets::dot(ui, tone, accent);
                ui.label(
                    RichText::new("Backend")
                        .font(theme::medium(theme::FS_12))
                        .color(TEXT_DIM),
                );
                ui.label(
                    RichText::new(short)
                        .font(theme::regular(theme::FS_12))
                        .color(TEXT_FAINT),
                );
            });
            let name = std::path::Path::new(&app.transport_name)
                .file_name()
                .map_or(app.transport_name.clone(), |n| {
                    n.to_string_lossy().into_owned()
                });
            let l = ui.add(
                egui::Label::new(
                    RichText::new(name)
                        .font(theme::mono(theme::FS_11))
                        .color(TEXT_FAINT),
                )
                .truncate(),
            );
            let hover = format!(
                "{}
{}",
                app.health.describe(),
                app.transport_name
            );
            r.response.on_hover_text(hover.clone());
            l.on_hover_text(hover);
        });
}
