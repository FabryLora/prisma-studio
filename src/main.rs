#![windows_subsystem = "windows"]
mod accounts;
mod app;
mod canvas;
mod channels;
mod chat;
mod clients;
mod config;
mod dock;
mod engine;
mod extras;
mod ffi;
mod files;
mod import;
mod media;
mod migration;
mod multiview;
mod oauth;
mod output;
mod panels;
mod properties;
mod remote;
mod rpc;
mod scene;
mod settings;
mod smoke;
mod starter;
mod strips;
mod studio;
mod ui;
mod vertical;
mod webpanel;

fn run() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("--check-chat") {
        let provider = std::env::args().nth(2).unwrap_or_default();
        if !matches!(provider.as_str(), "Twitch" | "Kick") {
            return Err("Elegí Twitch o Kick".into());
        }
        let project =
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Falta LOCALAPPDATA")?)
                .join("Prisma Studio")
                .join("Estudio.prisma");
        let project = config::Project::load(&project).map_err(|_| "No se pudo abrir el estudio")?;
        return chat::check(
            &project.settings.targets,
            &provider,
            std::env::args().any(|arg| arg == "--extended"),
        );
    }
    if let Some(mode @ ("--install-client" | "--check-client")) = std::env::args().nth(1).as_deref()
    {
        let service = std::env::args()
            .nth(2)
            .and_then(|name| oauth::Service::parse(&name))
            .ok_or("Elegí Twitch, YouTube o Kick")?;
        return clients::setup(service, mode == "--check-client");
    }
    if std::env::args().any(|s| s == "--smoke") {
        return smoke::run();
    }
    let test = std::env::args().any(|s| s == "--ui-test");
    let dir = if test {
        std::env::temp_dir().join("prisma-ui-test")
    } else {
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Falta LOCALAPPDATA")?)
            .join("Prisma Studio")
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("estudio.lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "Ya hay una ventana de Prisma Studio abierta")?;
    if let Some(mode @ ("--migrate-obs" | "--preview-obs" | "--verify-obs" | "--test-obs-output")) =
        std::env::args().nth(1).as_deref()
    {
        return migration::run(&dir, mode);
    }
    let app = app::App::new(dir, test)?;
    let size = if test && std::env::args().any(|a| a == "--small") {
        [1024., 670.]
    } else {
        [1390., 840.]
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([1000., 650.])
            .with_icon(ui::icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Prisma Studio",
        options,
        Box::new(move |cc| {
            ui::theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}
fn main() {
    if let Err(error) = run() {
        if std::env::args().len() > 1 {
            eprintln!("{error}")
        } else {
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Prisma Studio")
                .set_description(error)
                .show();
        }
        std::process::exit(1);
    }
}
