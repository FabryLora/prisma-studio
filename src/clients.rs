//! Local OAuth app registrations. Never ship credentials inside a build.
use crate::{
    config::protect,
    oauth::{Client, Result, Service},
    ui::*,
};
use eframe::egui::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

fn location(service: Service) -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("Falta LOCALAPPDATA")?;
    Ok(PathBuf::from(base)
        .join("Prisma Studio")
        .join("OAuth")
        .join(format!("{}.dpapi", service.name())))
}
fn load(path: &Path, service: Service) -> Result<Client> {
    let data = fs::read(path).map_err(|_| "No hay cliente instalado")?;
    let raw = protect(&data, false)?;
    let (provider, client): (String, Client) =
        serde_json::from_slice(&raw).map_err(|_| "Registro dañado")?;
    if provider != service.name() || !client.ready(service) {
        return Err("Registro incorrecto".into());
    }
    Ok(client)
}
fn install(path: &Path, service: Service, client: &Client) -> Result<()> {
    if !client.ready(service) {
        return Err("Faltan datos del cliente".into());
    }
    let raw = serde_json::to_vec(&(service.name(), client)).map_err(|_| "Cliente inválido")?;
    let data = protect(&raw, true)?;
    fs::create_dir_all(path.parent().ok_or("Ruta incorrecta")?)
        .map_err(|_| "No se pudo crear la carpeta")?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, data).map_err(|_| "No se pudo guardar el cliente")?;
    let check = load(&tmp, service)?;
    if check.id != client.id || check.secret != client.secret {
        return Err("Error de verificación".into());
    }
    fs::rename(tmp, path).map_err(|_| "No se pudo instalar el cliente".into())
}
pub fn configured(service: Service) -> Client {
    static CACHE: [OnceLock<Client>; 3] = [const { OnceLock::new() }; 3];
    CACHE[service as usize]
        .get_or_init(|| {
            let env = Client::environment(service);
            if env.ready(service) {
                return env;
            }
            location(service)
                .and_then(|p| load(&p, service))
                .unwrap_or_default()
        })
        .clone()
}

fn parse(input: &str, service: Service) -> Result<Client> {
    let input = input.trim();
    let client = if input.starts_with('{') && service == Service::YouTube {
        Client::google_json(input.as_bytes())?
    } else {
        let mut parts = input.split_whitespace();
        let id = parts.next().unwrap_or_default().to_string();
        let secret = parts.next().unwrap_or_default().to_string();
        if parts.next().is_some() {
            return Err("Revisá el formato".into());
        }
        Client { id, secret }
    };
    if !client.ready(service)
        || (service == Service::Twitch && !client.secret.is_empty())
        || !client
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        || (service == Service::YouTube && !client.id.ends_with(".apps.googleusercontent.com"))
    {
        return Err("Revisá los datos del cliente de aplicación.".into());
    }
    Ok(client)
}

pub fn setup(service: Service, check: bool) -> Result<()> {
    let path = location(service)?;
    if check {
        let local = load(&path, service)?;
        let current = configured(service);
        if current.id != local.id || current.secret != local.secret {
            return Err("Hay otro cliente seleccionado en Windows".into());
        }
        println!("{} · cliente local verificado", service.name());
        return Ok(());
    }
    let mut text = String::new();
    let mut message = String::new();
    let mut done = false;
    let mut replace = false;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([500., 260.])
            .with_resizable(false)
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_simple_native(&format!("Prisma Studio · Configurar {}",service.name()),options,move|ctx,_|{
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(18)).show(ctx,|ui|{
            ui.visuals_mut().override_text_color=Some(TEXT);
            ui.heading(format!("Prisma Studio   /   {}",service.name()));
            ui.add_space(10.);
            if done{
                ui.colored_label(TEAL,"Cliente instalado y verificado en Windows.");
                ui.label("Abrí Prisma Studio y elegí Canales para iniciar sesión.");
                if ui.button("Cerrar").clicked(){ctx.send_viewport_cmd(ViewportCommand::Close)}
                return
            }
            ui.label(match service{
                Service::Twitch=>"Ingresá el Client ID del cliente público de Twitch.",
                Service::Kick=>"Ingresá el Client ID y el secreto de Kick, separados por un espacio.",
                Service::YouTube=>"Ingresá el JSON de escritorio o el ID y el secreto separados por un espacio."
            });
            ui.add_space(7.);
            ui.add_sized([ui.available_width(),32.], TextEdit::singleline(&mut text).password(true).hint_text("Datos del cliente OAuth"));
            ui.label(format!("{} caracteres · Cifrado local para tu usuario de Windows",text.chars().count()));
            if path.exists(){ui.checkbox(&mut replace,"Reemplazar el cliente instalado");}
            if ui.add_enabled(!text.is_empty()&&(!path.exists()||replace),Button::new(RichText::new("Instalar cliente").color(BG)).fill(TEAL).min_size(vec2(150.,30.))).clicked(){
                match parse(&text,service).and_then(|c|install(&path,service,&c)){
                    Ok(())=>{text.clear();done=true;}
                    Err(err)=>message=err
                }
            }
            ui.colored_label(RED,&message);
        });
    }).map_err(|e|e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_is_encrypted_and_provider_bound() {
        let path = std::env::temp_dir().join(format!("prisma-test-{}.dpapi", std::process::id()));
        let c = parse(
            "123-app.apps.googleusercontent.com demo-secret",
            Service::YouTube,
        )
        .unwrap();
        install(&path, Service::YouTube, &c).unwrap();
        assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("demo-secret"));
        assert_eq!(load(&path, Service::YouTube).unwrap().id, c.id);
        assert!(load(&path, Service::Kick).is_err());
        assert!(parse("client secret", Service::Twitch).is_err());
        assert!(parse("client", Service::Kick).is_err());
        fs::remove_file(path).unwrap();
    }
}
