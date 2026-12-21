use crate::{config::*, engine::Engine, output::*, scene::*};
use serde_json::json;
use std::{thread, time::Duration};

pub fn run() -> Result<(), String> {
    let dir = std::env::temp_dir().join("prisma-test");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut engine = Engine::new(&dir, [1280, 720], 30)?;
    let failure = std::env::args().any(|a| a == "--failure");
    let software = std::env::args().any(|a| a == "--software");
    let mut project = Project::default();
    let extended = std::env::args().any(|a| a == "--extended");
    let s = &mut project.settings;
    s.width = 1280;
    s.folder = dir.clone();
    if !software
        && engine
            .catalog
            .encoders
            .iter()
            .any(|p| p.0 == "obs_nvenc_h264_tex")
    {
        s.encoder = "obs_nvenc_h264_tex".into()
    }
    let mut scene = Scene::new("Prueba");
    scene.open()?;
    scene.add(Layer::new(
        "color_source",
        "Azul",
        json!({"color":4294901760u32,"width":1280,"height":720}),
    ))?;
    let audio = dir.join("prueba.wav");
    if audio.is_file() {
        scene.add(Layer::new(
            "ffmpeg_source",
            "Tono",
            json!({"local_file":audio,"is_local_file":true,"looping":true}),
        ))?;
    }
    let mut second = Scene::new("Corte");
    second.open()?;
    second.add(Layer::new(
        "color_source",
        "Rojo",
        json!({"color":4278190335u32,"width":1280,"height":720}),
    ))?;
    let program = Program::new("fade_transition", &scene, &json!({}))?;
    let studio = crate::studio::Studio::new(second.source(), engine.pixels().size)?;
    let mut demo = crate::starter::create(&dir)?;
    if extended {
        s.tracks = 2;
        scene.layers[0].add_filter("color_filter_v2")?;
        scene.layers[0].remove_filter(0);
        scene.layers[0].blend = 0;
        scene.layers[0].transform();
        scene.reorder(0, 0);
    }
    demo.scenes[0].open()?;
    for l in &demo.scenes[0].layers {
        println!("Fuente {}: {}", l.name, crate::engine::defaults(l.ptr()));
        let _editor = crate::properties::Editor::new(l.ptr());
    }
    let mut outputs = Outputs::default();
    let network = std::env::args().any(|a| a == "--loopback");
    if std::env::args().any(|a| a == "--dual") {
        let mut t = Target::new("Vertical local", "rtmp://127.0.0.1:29475/live");
        t.key = "test".into();
        t.vertical = true;
        outputs.start(Kind::Stream, s, Some(&t))?;
    }
    if failure {
        let mut t = Target::new("Prueba desconectada", "rtmp://127.0.0.1:29473/live");
        t.key = "test".into();
        if let Err(e) = outputs.start(Kind::Stream, s, Some(&t)) {
            println!("Fallo previsto: {e}")
        }
    }
    if network {
        for port in [29471, 29472] {
            let mut t = Target::new(
                &format!("Local {port}"),
                &format!("rtmp://127.0.0.1:{port}/live"),
            );
            t.key = "test".into();
            outputs.start(Kind::Stream, s, Some(&t))?;
        }
    }
    if network {
        s.auto_record = true;
        s.auto_replay = true;
        if let Some(e) = outputs.start_linked(s).pop() {
            return Err(e);
        }
        if !outputs.has(Kind::Record) || !outputs.has(Kind::Replay) {
            return Err("Faltan salidas automáticas".into());
        }
    } else {
        outputs.start(Kind::Record, s, None)?;
        outputs.start(Kind::Replay, s, None)?;
    }
    let late_join = std::env::args().any(|a| a == "--srt");
    for i in 0..60 {
        if late_join && i == 10 {
            let srt = Target::new("SRT local", "srt://127.0.0.1:29474?mode=caller");
            outputs.start(Kind::Stream, s, Some(&srt))?;
        }
        thread::sleep(Duration::from_millis(100));
        if i == 25 {
            program.take(&second, 400)
        }
        if i == 40 {
            program.take(&scene, 0)
        }
        if i == 45 {
            if std::env::args().any(|a| a == "--dual") {
                s.vertical_fit = true;
                outputs.reframe(s);
            }
            outputs.save_replay()?
        }
        if i == 15 || i == 36 {
            let frame = engine.pixels().take().ok_or("Sin vista previa")?;
            let expected = if i == 15 { 2 } else { 0 };
            if frame[expected] < 200 {
                return Err("La escena emitida no coincide".into());
            }
            println!("Pixel {:?}", &frame[..4]);
        } else {
            engine.pixels().take();
        }
        for err in outputs.poll() {
            if failure && err.starts_with("Prueba desconectada") {
                println!("Fallo previsto: {err}")
            } else {
                return Err(err);
            }
        }
    }
    for o in &outputs.list {
        if failure && o.name == "Prueba desconectada" {
            continue;
        }
        println!("{} {} cuadros · {}", o.name, o.frames(), o.stats());
        if o.frames() < 30 {
            return Err(o.name.clone());
        }
    }
    drop(outputs);
    let preview = studio.pixels().take().ok_or("Falta vista de estudio")?;
    if preview[0] < 200 {
        return Err("La vista de estudio no coincide".into());
    }
    println!("Estudio {:?}", &preview[..4]);
    program.take(&demo.scenes[0], 0);
    thread::sleep(Duration::from_millis(400));
    engine.pixels().take();
    thread::sleep(Duration::from_millis(200));
    let pixels = engine.pixels().take().ok_or("Falta inicio")?;
    image::save_buffer(
        dir.join("inicio.png"),
        &pixels,
        960,
        540,
        image::ColorType::Rgba8,
    )
    .map_err(|e| e.to_string())?;
    drop(studio);
    if extended {
        engine.set_video([1920, 1080], 60)?;
        for layer in &demo.scenes[0].layers {
            layer.transform()
        }
        println!("Resolución cambiada a 1080p60");
        engine.request_snapshot();
        thread::sleep(Duration::from_millis(500));
        let (size, rgba) = engine
            .take_snapshot()
            .ok_or("Sin captura a resolución nativa")?;
        if size != [1920, 1080] || rgba.len() != 1920 * 1080 * 4 {
            return Err("Tamaño de captura incorrecto".into());
        }
        image::save_buffer(
            dir.join("programa.png"),
            &rgba,
            size[0],
            size[1],
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
        engine.set_video([1280, 720], 30)?;
        let mut nested = Scene::new("Contenedor");
        nested.open()?;
        nested.add_scene(&scene.id, &scene.name, scene.source())?;
        program.take(&nested, 0);
        thread::sleep(Duration::from_millis(250));
        if scene
            .add_scene(&nested.id, &nested.name, nested.source())
            .is_ok()
        {
            return Err("Se admitió un ciclo".into());
        }
        program.take(&demo.scenes[0], 0);
        let mut more = Outputs::default();
        more.start(Kind::Record, s, None)?;
        thread::sleep(Duration::from_secs(2));
        let rec = &more.list[0];
        if !rec.pause(true) {
            return Err("Falló pausa".into());
        }
        thread::sleep(Duration::from_millis(600));
        if !rec.pause(false) || !rec.command("split_file") {
            return Err("Falló reanudación".into());
        }
        more.list[0].deadline = Some(std::time::Instant::now() + Duration::from_secs(3));
        if !more.poll().is_empty() || more.list[0].stopping {
            return Err("Parada anticipada".into());
        }
        thread::sleep(Duration::from_secs(4));
        if !more.poll().is_empty() || more.list.iter().any(|o| !o.stopping) {
            return Err("Falló el temporizador".into());
        }
        drop(more);
        println!("Prueba de pausa, división y temporizador completa");
    }
    if std::env::args().any(|a| a == "--formats") {
        let mut settings = Settings {
            width: 1280,
            folder: dir.clone(),
            ..Default::default()
        };
        println!("Encoders: {:?}", engine.catalog.encoders);
        for (codec, aspect) in [("av1", Aspect::Portrait), ("hevc", Aspect::Square)] {
            let Some((id, _)) = engine
                .catalog
                .encoders
                .iter()
                .filter(|e| crate::engine::codec(&e.0) == codec)
                .max_by_key(|e| e.0.contains("nvenc"))
            else {
                continue;
            };
            settings.encoder = id.clone();
            settings.aspect = aspect;
            engine.set_video(settings.dimensions(), settings.fps)?;
            for layer in &demo.scenes[0].layers {
                layer.transform()
            }
            let view = crate::studio::Studio::new(demo.scenes[0].source(), engine.pixels().size)?;
            let mut test = Outputs::default();
            test.start(Kind::Record, &settings, None)?;
            thread::sleep(Duration::from_secs(3));
            if !test.poll().is_empty()
                || test.list[0].frames() < 30
                || view.pixels().take().is_none()
            {
                return Err(format!("Falló {codec}"));
            }
            println!(
                "{codec} {:?} · {} cuadros",
                engine.size,
                test.list[0].frames()
            );
        }
        engine.set_video([1280, 720], 30)?;
    }
    if std::env::args().any(|a| a == "--browser") {
        let mut browser = Scene::new("HTML");
        browser.open()?;
        let html = dir.join("pagina.html");
        std::fs::write(&html, "<body style='background:lime'>Prisma</body>")
            .map_err(|e| e.to_string())?;
        browser.add(Layer::new("browser_source","Web",json!({"is_local_file":true,"local_file":html,"width":1280,"height":720,"css":"body {margin:0}"})))?;
        program.take(&browser, 0);
        thread::sleep(Duration::from_secs(3));
        engine.pixels().take();
        thread::sleep(Duration::from_millis(350));
        let mut lock = engine.pixels().frame.lock().unwrap();
        let frame = lock.take().ok_or("Sin vista de navegador")?;
        println!("Navegador {:?}", &frame[960 * 300 * 4..960 * 300 * 4 + 4]);
        if frame[960 * 300 * 4 + 1] < 150 {
            return Err("Navegador sin señal".into());
        }
    }
    if std::env::args().any(|a| a == "--web") {
        crate::webpanel::smoke()?
    }
    project.scenes.push(scene);
    let file = dir.join("prueba.prisma");
    project.save(&file)?;
    let loaded = Project::load(&file)?;
    if loaded.scenes.len() != 1 {
        return Err("Error de persistencia".into());
    }
    println!("Prueba completa en {}", dir.display());
    Ok(())
}

// The UI smoke test uses real WebSocket clients but only ephemeral local servers.
pub fn local_chats() -> crate::chat::Chat {
    let mut targets = vec![];
    let disconnect = std::env::args().any(|a| a == "--chat-drop");
    for (name, user, text) in [
        ("Twitch", "Ana", "¡Buenas! Se escucha muy bien."),
        ("YouTube", "Santi", "¿Hoy hay partida con el chat?"),
        ("Kick", "Ari", "Saludos desde Córdoba"),
        ("Facebook", "Emi", "Listos para arrancar"),
    ] {
        if disconnect && !matches!(name, "Twitch" | "Kick") {
            continue;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut t = Target::new("Local", "");
        t.name = name.to_owned();
        t.channel = format!("ws://{}", listener.local_addr().unwrap());
        t.chat = true;
        targets.push(t);
        thread::spawn(move || {
            let Ok((tcp, _)) = listener.accept() else {
                return;
            };
            let Ok(mut ws) = tungstenite::accept(tcp) else {
                return;
            };
            let (color, roles) = match name {
                "Twitch" => (
                    "#bb81ff",
                    json!([{"type":"broadcaster"},{"type":"subscriber"}]),
                ),
                "Kick" => (
                    "#ff8855",
                    json!([{"type":"subscriber","count":26},{"type":"verified"}]),
                ),
                "YouTube" => ("#75b9ff", json!([{"type":"moderator"}])),
                _ => ("#64ebce", json!([])),
            };
            let message = json!({"id":"1","sender":{"username":user,"identity":{"color":color,"badges":roles}},"text":text}).to_string();
            let _ = ws.send(tungstenite::Message::text(message));
            if disconnect && name == "Twitch" {
                let _ = ws.close(None);
                return;
            }
            thread::sleep(Duration::from_secs(5));
        });
    }
    crate::chat::Chat::start(&targets)
}
