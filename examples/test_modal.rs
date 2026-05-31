use eframe::egui;

#[derive(Default)]
struct MyApp {
    show_modal: bool,
}

impl eframe::App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Main Window");
            if ui.button("Open Settings").clicked() {
                self.show_modal = true;
            }
        });

        if self.show_modal {
            // The backdrop
            egui::Area::new(egui::Id::new("backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::ZERO)
                .show(ctx, |ui| {
                    let screen_rect = ctx.screen_rect();
                    ui.painter().rect_filled(screen_rect, 0.0, egui::Color32::from_black_alpha(150));
                    let response = ui.allocate_response(screen_rect.size(), egui::Sense::click());
                    if response.clicked() {
                        self.show_modal = false;
                    }
                });

            let mut show = self.show_modal;
            let mut closed_by_button = false;
            egui::Window::new("Settings")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .open(&mut show)
                .show(ctx, |ui| {
                    ui.label("This is the settings window.");
                    if ui.button("Close").clicked() {
                        closed_by_button = true;
                    }
                });
            self.show_modal = show && !closed_by_button;
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native("Modal Test", options, Box::new(|_| Box::<MyApp>::default()))
}