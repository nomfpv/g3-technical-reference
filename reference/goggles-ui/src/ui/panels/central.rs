//! Central panel: the only region that scrolls (§4.4). One scroll area.
use crate::app::{App, Route};
use crate::ui::panels::{activity, overview};
use crate::ui::theme::{self, BG, TEXT};
use egui::{CentralPanel, Frame, Margin, RichText, ScrollArea};

pub fn show(app: &mut App, ctx: &egui::Context) {
    CentralPanel::default()
        .frame(Frame::new().fill(BG))
        .show(ctx, |ui| {
            // Activity manages its own panes: a table and three code panes, each a
            // single scroll container, so the page itself must not scroll (§4.4).
            if app.route == Route::Activity {
                Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
                    ui.set_width((ui.available_width()).max(0.0));
                    ui.set_height(ui.available_height());
                    activity::show(app, ui);
                });
                return;
            }
            if app.route == Route::Logs {
                Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
                    super::controls::logs(app, ui);
                });
                return;
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // The frame margin adds to its content width, so size the content explicitly.
                    let w = (ui.available_width() - 2.0 * theme::S6).clamp(0.0, 1040.0);
                    Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
                        ui.set_width(w);
                        match app.route {
                            Route::Setup | Route::Overview => {
                                if app.route == Route::Setup {
                                    super::setup::show(app, ui);
                                } else {
                                    overview::show(app, ui);
                                }
                                super::controls::failure(app, ui, "adb.enable");
                                super::controls::failure(app, ui, "platform.install");
                            }
                            Route::Platform | Route::Plugins | Route::Tools | Route::Settings => {
                                super::controls::show(app, ui)
                            }
                            Route::Activity => {}
                            Route::Logs => {}
                        }
                    });
                });
        });
}

pub fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .font(theme::semibold(theme::FS_15))
            .color(TEXT),
    );
}
