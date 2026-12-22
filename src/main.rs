#![windows_subsystem = "windows"]

mod app;
mod i18n;
mod mapdata;
mod quake;
mod settings;
mod sound;
mod tts;
mod fe;

pub fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/raspalert_icon.png")).expect("icon").to_rgba8();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

fn main() -> eframe::Result {
    let (s, bad) = settings::load();
    let Ok(_lock) = settings::lock() else {
        // Linuxではzenityが無いとダイアログが出ない
        eprintln!("{}", i18n::tr(&s.lang, "already"));
        rfd::MessageDialog::new().set_title("RaspAlert").set_description(i18n::tr(&s.lang, "already")).show();
        return Ok(());
    };
    let w = if s.list { 1300.0 } else { 1300.0 - app::SIDE_W - 10.0 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([w, 840.0])
            .with_min_inner_size([620.0, 520.0])
            .with_title("RaspAlert")
            .with_app_id("raspalert")
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native("RaspAlert", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, s, bad)))))
}
