//! Local, opt-in JSON subset of obs-websocket v5. Network threads own only
//! sockets and message queues. All libobs operations run on the UI thread.
use crate::app::App;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{
    digest::{digest, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use serde_json::{json, Value};
use std::{
    io::ErrorKind,
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tungstenite::{
    handshake::server::{Request, Response},
    protocol::{frame::coding::CloseCode, CloseFrame, WebSocketConfig},
    Message, WebSocket,
};

fn random_text() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "No se pudo generar la clave")?;
    Ok(STANDARD.encode(bytes))
}
fn authentication(password: &str, salt: &str, challenge: &str) -> String {
    let hash = |s: &str| STANDARD.encode(digest(&SHA256, s.as_bytes()));
    let secret = hash(&format!("{password}{salt}"));
    hash(&format!("{secret}{challenge}"))
}

struct RequestJob {
    data: Value,
    deadline: Instant,
    response: SyncSender<Value>,
}
struct Session {
    running: AtomicBool,
    password: String,
    queue: SyncSender<RequestJob>,
    connected: AtomicUsize,
}
pub struct Server {
    pub port: u16,
    state: Arc<Session>,
    requests: Receiver<RequestJob>,
    listener: Option<thread::JoinHandle<()>>,
}
impl Server {
    pub fn start(port: u16) -> Result<Self, String> {
        let socket =
            TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("Puerto {port}: {e}"))?;
        let port = socket.local_addr().map_err(|e| e.to_string())?.port();
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (queue, requests) = sync_channel(16);
        let state = Arc::new(Session {
            running: AtomicBool::new(true),
            password: random_text()?,
            queue,
            connected: AtomicUsize::new(0),
        });
        let shared = state.clone();
        let listener = thread::spawn(move || {
            let mut clients = Vec::<thread::JoinHandle<()>>::new();
            while shared.running.load(Ordering::Acquire) {
                clients.retain(|client| !client.is_finished());
                if clients.len() < 8 {
                    if let Ok((tcp, _)) = socket.accept() {
                        let state = shared.clone();
                        clients.push(thread::spawn(move || {
                            let _ = serve(tcp, state);
                        }));
                        continue;
                    }
                }
                thread::sleep(Duration::from_millis(40));
            }
        });
        Ok(Self {
            port,
            state,
            requests,
            listener: Some(listener),
        })
    }
    pub fn password(&self) -> &str {
        &self.state.password
    }
    pub fn client_count(&self) -> usize {
        self.state.connected.load(Ordering::Relaxed)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.state.running.store(false, Ordering::Release);
        if let Some(handle) = self.listener.take() {
            let _ = handle.join();
        }
    }
}

type Ws = WebSocket<TcpStream>;
fn close(socket: &mut Ws, code: u16, reason: &'static str) {
    let _ = socket.close(Some(CloseFrame {
        code: CloseCode::Library(code),
        reason: reason.into(),
    }));
}
fn send(socket: &mut Ws, op: u8, data: Value) -> tungstenite::Result<()> {
    socket.send(Message::text(json!({"op":op,"d":data}).to_string()))
}
fn serve(tcp: TcpStream, state: Arc<Session>) -> Result<(), Box<dyn std::error::Error>> {
    tcp.set_nonblocking(false)?;
    tcp.set_read_timeout(Some(Duration::from_secs(4)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(3)))?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(128 * 1024))
        .max_frame_size(Some(128 * 1024));
    let mut ws = tungstenite::accept_hdr_with_config(
        tcp,
        |req: &Request, mut response: Response| {
            if req
                .headers()
                .get("Sec-WebSocket-Protocol")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.split(',').any(|s| s.trim() == "obswebsocket.json"))
            {
                response.headers_mut().insert(
                    "Sec-WebSocket-Protocol",
                    "obswebsocket.json".parse().unwrap(),
                );
            }
            Ok(response)
        },
        Some(config),
    )?;
    let salt = random_text()?;
    let challenge = random_text()?;
    send(
        &mut ws,
        0,
        json!({"obsWebSocketVersion":"5.6.0","rpcVersion":1,"authentication":{"salt":salt,"challenge":challenge}}),
    )?;
    let identify: Value = serde_json::from_str(ws.read()?.to_text()?)?;
    if identify["op"] != 1 {
        close(&mut ws, 4007, "Identify required");
        return Ok(());
    }
    if identify["d"]["rpcVersion"] != 1 {
        close(&mut ws, 4010, "Unsupported RPC version");
        return Ok(());
    }
    let proof = authentication(&state.password, &salt, &challenge);
    let provided = identify["d"]["authentication"].as_str().unwrap_or("");
    if !bool::from(proof.as_bytes().ct_eq(provided.as_bytes())) {
        close(&mut ws, 4009, "Authentication failed");
        return Ok(());
    }
    if !state.running.load(Ordering::Acquire) {
        return Ok(());
    }
    send(&mut ws, 2, json!({"negotiatedRpcVersion":1}))?;
    ws.get_mut()
        .set_read_timeout(Some(Duration::from_millis(300)))?;
    state.connected.fetch_add(1, Ordering::Relaxed);
    let result = receive(&mut ws, &state);
    state.connected.fetch_sub(1, Ordering::Relaxed);
    result
}
fn receive(ws: &mut Ws, state: &Session) -> Result<(), Box<dyn std::error::Error>> {
    while state.running.load(Ordering::Acquire) {
        let msg = match ws.read() {
            Ok(Message::Text(s)) => s,
            Ok(Message::Close(_)) => break,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                continue
            }
            Err(e) => return Err(e.into()),
            _ => continue,
        };
        let data: Value = serde_json::from_str(&msg)?;
        if data["op"] == 3 {
            send(ws, 2, json!({"negotiatedRpcVersion":1}))?;
            continue;
        }
        let batch = data["op"] == 8;
        if !batch && data["op"] != 6 {
            close(ws, 4006, "Expected JSON Request");
            break;
        }
        if batch && !valid_batch(&data["d"]) {
            close(ws, 4003, "Expected 1 to 32 serial requests");
            break;
        }
        if !data["d"]["requestId"].is_string() || !batch && !data["d"]["requestType"].is_string() {
            close(ws, 4003, "Missing request fields");
            break;
        }
        let (response, rx) = sync_channel(1);
        let timeout = Duration::from_secs(5);
        let job = RequestJob {
            data,
            response,
            deadline: Instant::now() + timeout,
        };
        state.queue.try_send(job).map_err(|_| "Busy")?;
        send(ws, if batch { 9 } else { 7 }, rx.recv_timeout(timeout)?)?;
    }
    close(ws, 4011, "Session stopped");
    Ok(())
}

fn valid_batch(payload: &Value) -> bool {
    let Some(list) = payload["requests"].as_array() else {
        return false;
    };
    (1..=32).contains(&list.len())
        && payload.get("executionType").is_none_or(|mode| mode == 0)
        && payload.get("haltOnFailure").is_none_or(Value::is_boolean)
        && list.iter().all(|req| {
            req["requestType"].is_string() && req.get("requestId").is_none_or(Value::is_string)
        })
}
impl App {
    fn reply(&mut self, request: &Value) -> Value {
        let op = request["requestType"].as_str().unwrap_or_default();
        let mut answer = json!({"requestType":op});
        if let Some(id) = request.get("requestId") {
            answer["requestId"] = id.clone()
        }
        match self.rpc(op, &request["requestData"]) {
            Ok(payload) => {
                answer["requestStatus"] = json!({"result":true,"code":100});
                answer["responseData"] = payload;
            }
            Err((code, message)) => {
                answer["requestStatus"] = json!({"result":false,"code":code,"comment":message})
            }
        }
        answer
    }
    pub fn process_requests(&mut self) {
        for _ in 0..8 {
            let Some(job) = self
                .remote
                .as_ref()
                .and_then(|s| s.requests.try_recv().ok())
            else {
                break;
            };
            if Instant::now() >= job.deadline {
                continue;
            }
            let request = &job.data["d"];
            let answer = if job.data["op"] == 8 {
                let mut results = vec![];
                let halt = request["haltOnFailure"] == true;
                for item in request["requests"].as_array().into_iter().flatten() {
                    if Instant::now() >= job.deadline {
                        break;
                    }
                    let response = self.reply(item);
                    let failed = response["requestStatus"]["result"] == false;
                    results.push(response);
                    if halt && failed {
                        break;
                    }
                }
                json!({"requestId":request["requestId"],"results":results})
            } else {
                self.reply(request)
            };
            let _ = job.response.send(answer);
        }
    }
    pub fn remote_window(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui::DragValue;
        if !self.remote_open {
            return;
        }
        let mut open = true;
        crate::panels::tool_window(
            ctx,
            "Control local · OBS WebSocket",
            &mut open,
            [450., 310.],
            |ui| {
                ui.label("Controlá escenas, audio y salidas desde otra aplicación de esta PC mediante solicitudes JSON de OBS WebSocket v5.");
                ui.separator();
                if let Some(server) = &self.remote {
                    ui.monospace(format!("ws://127.0.0.1:{}", server.port));
                    ui.label(format!("Clientes conectados · {}", server.client_count()));
                    if ui.button("Copiar contraseña de sesión").clicked() {
                        ctx.copy_text(server.password().to_owned());
                        self.inform("Contraseña copiada");
                    }
                    if ui.button("Detener servidor").clicked() {
                        self.remote = None
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Puerto local");
                        ui.add(DragValue::new(&mut self.remote_port).range(1024..=65535));
                    });
                    ui.label("Se genera una contraseña nueva en cada inicio del servidor.");
                    if ui.button("Iniciar servidor local").clicked() {
                        match Server::start(self.remote_port) {
                            Ok(server) => self.remote = Some(server),
                            Err(e) => self.error(e),
                        }
                    }
                }
            },
        );
        self.remote_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(ws: &mut Ws) -> Value {
        serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap()
    }
    fn connect(port: u16, password: &str) -> Ws {
        let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}"), tcp).unwrap();
        let hello = read(&mut ws);
        assert_eq!(hello["op"], 0);
        let a = &hello["d"]["authentication"];
        let proof = authentication(
            password,
            a["salt"].as_str().unwrap(),
            a["challenge"].as_str().unwrap(),
        );
        send(&mut ws, 1, json!({"rpcVersion":1,"authentication":proof})).unwrap();
        ws
    }
    #[test]
    fn batch_limits() {
        let req = json!({"requestType":"GetSceneList"});
        assert!(valid_batch(&json!({"requests":[req]})));
        assert!(!valid_batch(&json!({"requests":vec![req.clone();33]})));
        assert!(!valid_batch(&json!({"requests":[req],"executionType":2})));
        assert!(!valid_batch(&json!({"requests":[req,{}]})));
    }
    #[test]
    fn rejects_wrong_password() {
        let server = Server::start(0).unwrap();
        let mut ws = connect(server.port, "incorrecta");
        let Message::Close(Some(reason)) = ws.read().unwrap() else {
            panic!("Expected disconnect")
        };
        assert_eq!(u16::from(reason.code), 4009);
        assert_eq!(server.client_count(), 0);
    }
    #[test]
    #[ignore = "Prueba local con libobs y GPU, ejecutar de forma aislada"]
    fn remote_studio() {
        let dir = std::env::temp_dir().join(format!("prisma-remote-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::new(dir.clone(), true).unwrap();
        app.p.settings.folder = dir;
        app.p
            .global
            .add(crate::scene::Layer::new(
                "ffmpeg_source",
                "Audio local",
                json!({"is_local_file":true}),
            ))
            .unwrap();
        let server = Server::start(0).unwrap();
        let (port, password) = (server.port, server.password().to_owned());
        app.remote = Some(server);
        let client = thread::spawn(move || {
            let mut ws = connect(port, &password);
            assert_eq!(read(&mut ws)["op"], 2);
            for halt in [true, false] {
                send(&mut ws,8,json!({"requestId":"multiple","haltOnFailure":halt,"executionType":0,"requests":[
                    {"requestType":"GetSceneList","requestId":"first"},
                    {"requestType":"Unknown"},
                    {"requestType":"GetRecordStatus"}
                ]})).unwrap();
                let batch = read(&mut ws);
                assert_eq!(batch["op"], 9);
                assert_eq!(batch["d"]["requestId"], "multiple");
                let results = batch["d"]["results"].as_array().unwrap();
                assert_eq!(results.len(), if halt { 2 } else { 3 });
                assert_eq!(results[0]["requestId"], "first");
                assert_eq!(results[1]["requestStatus"]["code"], 204);
            }
            let mut request = |name: &str, args: Value, code: u16| {
                send(
                    &mut ws,
                    6,
                    json!({"requestId":"test","requestType":name,"requestData":args}),
                )
                .unwrap();
                let response = read(&mut ws);
                assert_eq!(response["op"], 7);
                let d = &response["d"];
                assert_eq!(d["requestId"], "test");
                assert_eq!(d["requestType"], name);
                assert_eq!(d["requestStatus"]["code"], code, "{response}");
                d["responseData"].clone()
            };
            let empty = json!({});
            request("GetVersion", empty.clone(), 100);
            request("Unknown", empty.clone(), 204);
            request("GetCurrentPreviewScene", empty.clone(), 506);
            request(
                "SetStudioModeEnabled",
                json!({"studioModeEnabled":true}),
                100,
            );
            let list = request("GetSceneList", empty.clone(), 100);
            let next = &list["scenes"][1]["sceneUuid"];
            request("SetCurrentPreviewScene", json!({"sceneUuid":next}), 100);
            assert_eq!(
                request("GetCurrentPreviewScene", empty.clone(), 100)["sceneUuid"],
                *next
            );
            assert_ne!(
                request("GetCurrentProgramScene", empty.clone(), 100)["sceneUuid"],
                *next
            );
            request("TriggerStudioModeTransition", empty.clone(), 100);
            assert_eq!(
                request("GetCurrentProgramScene", empty.clone(), 100)["sceneUuid"],
                *next
            );
            let layers = request("GetSceneItemList", json!({"sceneUuid":next}), 100);
            let item = json!({"sceneUuid":next,"sceneItemId":layers["sceneItems"][0]["sceneItemId"],"sceneItemEnabled":false});
            request("SetSceneItemEnabled", item.clone(), 100);
            assert_eq!(
                request("GetSceneItemEnabled", item, 100)["sceneItemEnabled"],
                false
            );
            let lock = json!({"sceneUuid":next,"sceneItemId":layers["sceneItems"][0]["sceneItemId"],"sceneItemLocked":true});
            request("SetSceneItemLocked", lock.clone(), 100);
            assert_eq!(
                request("GetSceneItemLocked", lock, 100)["sceneItemLocked"],
                true
            );
            request("SetCurrentProgramScene", json!({"sceneName":"Pausa"}), 100);
            let inputs = request("GetInputList", empty.clone(), 100);
            let uuid = &inputs["inputs"][0]["inputUuid"];
            assert!(uuid.is_string());
            request(
                "SetInputVolume",
                json!({"inputUuid":uuid,"inputVolumeMul":0.5}),
                100,
            );
            assert_eq!(
                request("GetInputVolume", json!({"inputName":"Audio local"}), 100)
                    ["inputVolumeMul"],
                0.5
            );
            request(
                "SetInputMute",
                json!({"inputUuid":uuid,"inputMuted":true}),
                100,
            );
            assert_eq!(
                request("GetInputMute", json!({"inputUuid":uuid}), 100)["inputMuted"],
                true
            );
            request("ToggleInputMute", json!({"inputUuid":uuid}), 100);
            request(
                "SetInputAudioSyncOffset",
                json!({"inputUuid":uuid,"inputAudioSyncOffset":72}),
                100,
            );
            assert_eq!(
                request("GetInputAudioSyncOffset", json!({"inputUuid":uuid}), 100)
                    ["inputAudioSyncOffset"],
                72
            );
            request("GetMediaInputStatus", json!({"inputUuid":uuid}), 100);
            request(
                "TriggerMediaInputAction",
                json!({"inputUuid":uuid,"mediaAction":"INVALID"}),
                300,
            );
            assert_eq!(
                request("GetStreamStatus", empty.clone(), 100)["outputActive"],
                false
            );
            request("StartRecord", empty.clone(), 100);
            request("StartRecord", empty.clone(), 500);
            thread::sleep(Duration::from_millis(1250));
            request("PauseRecord", empty.clone(), 100);
            let status = request("GetRecordStatus", empty.clone(), 100);
            assert_eq!(status["outputPaused"], true);
            assert!(status["outputDuration"].as_u64().unwrap() > 0);
            if std::env::var_os("PRISMA_TEST_LONG_PAUSE").is_some() {
                thread::sleep(Duration::from_millis(350));
            }
            request("ResumeRecord", empty.clone(), 100);
            thread::sleep(Duration::from_millis(550));
            let result = request("StopRecord", empty.clone(), 100);
            request("StopRecord", empty, 501);
            std::path::PathBuf::from(result["outputPath"].as_str().unwrap())
        });
        let start = Instant::now();
        while !client.is_finished() || !app.outputs.list.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(20));
            app.process_requests();
            assert!(app.outputs.poll().is_empty());
            thread::sleep(Duration::from_millis(10));
        }
        let path = client.join().unwrap();
        assert!(path.metadata().unwrap().len() > 1000);
        // libobs can only be initialized once per test process.
        crate::extras::media_and_studio(&mut app);
    }
}
