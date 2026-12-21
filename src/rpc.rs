use crate::{app::App, ffi::api, output::Kind};
use serde_json::{json, Value};

const REQUESTS: &[&str] = &[
    "GetVersion",
    "GetVideoSettings",
    "GetSceneList",
    "GetCurrentProgramScene",
    "SetCurrentProgramScene",
    "GetCurrentPreviewScene",
    "SetCurrentPreviewScene",
    "GetStudioModeEnabled",
    "SetStudioModeEnabled",
    "TriggerStudioModeTransition",
    "GetSceneItemList",
    "GetSceneItemEnabled",
    "SetSceneItemEnabled",
    "GetSceneItemLocked",
    "SetSceneItemLocked",
    "GetMediaInputStatus",
    "TriggerMediaInputAction",
    "SetMediaInputCursor",
    "OffsetMediaInputCursor",
    "GetInputAudioBalance",
    "SetInputAudioBalance",
    "GetInputAudioSyncOffset",
    "SetInputAudioSyncOffset",
    "GetInputList",
    "GetInputMute",
    "SetInputMute",
    "ToggleInputMute",
    "GetInputVolume",
    "SetInputVolume",
    "GetRecordStatus",
    "StartRecord",
    "StopRecord",
    "ToggleRecord",
    "PauseRecord",
    "ResumeRecord",
    "ToggleRecordPause",
    "SplitRecordFile",
    "GetStreamStatus",
    "StartStream",
    "StopStream",
    "ToggleStream",
    "GetReplayBufferStatus",
    "StartReplayBuffer",
    "StopReplayBuffer",
    "ToggleReplayBuffer",
    "SaveReplayBuffer",
    "GetVirtualCamStatus",
    "StartVirtualCam",
    "StopVirtualCam",
    "ToggleVirtualCam",
];

type Failure = (u16, &'static str);
type Reply = Result<Value, Failure>;
const INVALID: Failure = (300, "Faltan parámetros o no son válidos");
const FAILED: Failure = (701, "No se pudo completar la operación");
const STOPPED: Failure = (501, "La salida está inactiva");
const UNKNOWN: Failure = (204, "Solicitud no admitida");

impl App {
    fn scene_index(&self, data: &Value) -> Result<usize, Failure> {
        let name = data["sceneName"].as_str();
        let id = data["sceneUuid"].as_str();
        if name.is_none() && id.is_none() {
            return Err(INVALID);
        }
        let mut found = self
            .p
            .scenes
            .iter()
            .enumerate()
            .filter(|(_, s)| id.map_or(name == Some(&s.name), |id| id == s.id));
        let (i, _) = found.next().ok_or((600, "Escena inexistente"))?;
        if found.next().is_some() {
            return Err((601, "Nombre repetido, usá sceneUuid"));
        }
        Ok(i)
    }
    pub fn rpc(&mut self, op: &str, d: &Value) -> Reply {
        if (self.confirm_remove || self.confirm_exit || self.rename.is_some())
            && !op.starts_with("Get")
        {
            return Err((207, "Hay una confirmación pendiente en el estudio"));
        }
        if !REQUESTS.contains(&op) {
            return Err(UNKNOWN);
        }
        let studio = self.studio.is_some();
        if (op.ends_with("PreviewScene") || op == "TriggerStudioModeTransition") && !studio {
            return Err((506, "Activá el modo estudio"));
        }
        let current = &self.p.scenes[self.p.active];
        let preview = &self.p.scenes[self.selected];
        match op {
            "GetVersion" => {
                let v = unsafe { (api().obs_get_version)() };
                let version = format!("{}.{}.{}", v >> 24, (v >> 16) & 255, v & 65535);
                Ok(
                    json!({"obsVersion":version,"obsWebSocketVersion":"5.6.0","rpcVersion":1,
                  "availableRequests":REQUESTS,"supportedImageFormats":["png"],"platform":"windows","platformDescription":"Prisma Studio en Windows"}),
                )
            }
            "GetVideoSettings" => {
                let [w, h] = self.engine.size;
                Ok(
                    json!({"fpsNumerator":self.engine.fps,"fpsDenominator":1,"baseWidth":w,"baseHeight":h,"outputWidth":w,"outputHeight":h}),
                )
            }
            "GetStudioModeEnabled" => Ok(json!({"studioModeEnabled":studio})),
            "SetStudioModeEnabled" => {
                let enable = d["studioModeEnabled"].as_bool().ok_or(INVALID)?;
                if enable != studio {
                    self.toggle_studio()
                }
                if self.studio.is_some() != enable {
                    return Err(FAILED);
                }
                Ok(json!({}))
            }
            "GetSceneList" => {
                let scenes: Vec<_> = self
                    .p
                    .scenes
                    .iter()
                    .enumerate()
                    .map(|(i, s)| json!({"sceneName":s.name,"sceneIndex":i,"sceneUuid":s.id}))
                    .collect();
                Ok(
                    json!({"currentProgramSceneName":current.name,"currentProgramSceneUuid":current.id,
                  "currentPreviewSceneName":studio.then_some(&preview.name),"currentPreviewSceneUuid":studio.then_some(&preview.id),"scenes":scenes}),
                )
            }
            "GetCurrentProgramScene" => Ok(
                json!({"sceneName":current.name,"sceneUuid":current.id,"currentProgramSceneName":current.name,"currentProgramSceneUuid":current.id}),
            ),
            "GetCurrentPreviewScene" => Ok(
                json!({"sceneName":preview.name,"sceneUuid":preview.id,"currentPreviewSceneName":preview.name,"currentPreviewSceneUuid":preview.id}),
            ),
            "SetCurrentProgramScene" | "SetCurrentPreviewScene" => {
                let i = self.scene_index(d)?;
                if studio && op == "SetCurrentProgramScene" {
                    self.program
                        .take(&self.p.scenes[i], self.p.settings.duration);
                    self.p.active = i;
                } else {
                    self.choose_scene(i);
                    if self.selected != i {
                        return Err(FAILED);
                    }
                }
                Ok(json!({}))
            }
            "TriggerStudioModeTransition" => {
                self.take(false);
                Ok(json!({}))
            }
            "GetSceneItemList"
            | "SetSceneItemEnabled"
            | "GetSceneItemEnabled"
            | "GetSceneItemLocked"
            | "SetSceneItemLocked" => {
                let i = self.scene_index(d)?;
                let layers = &mut self.p.scenes[i].layers;
                if op == "GetSceneItemList" {
                    let items:Vec<_>=layers.iter().enumerate().filter(|(_,l)|l.item_id()>=0).map(|(i,l)|json!({
                        "sceneItemId":l.item_id(),"sceneItemIndex":i,"sceneItemEnabled":l.visible,"sceneItemLocked":l.locked,
                        "sourceName":l.name,"sourceUuid":l.source_uuid(),"inputKind":l.kind,"isGroup":false,
                        "sourceType":if l.kind=="scene"{"OBS_SOURCE_TYPE_SCENE"}else{"OBS_SOURCE_TYPE_INPUT"}
                    })).collect();
                    return Ok(json!({"sceneItems":items}));
                }
                let id = d["sceneItemId"]
                    .as_i64()
                    .filter(|i| *i >= 0)
                    .ok_or(INVALID)?;
                let layer = layers
                    .iter_mut()
                    .find(|l| l.item_id() == id)
                    .ok_or((600, "Elemento inexistente"))?;
                if op == "GetSceneItemLocked" {
                    return Ok(json!({"sceneItemLocked":layer.locked}));
                }
                if op == "SetSceneItemLocked" {
                    layer.locked = d["sceneItemLocked"].as_bool().ok_or(INVALID)?;
                    return Ok(json!({}));
                }
                if op == "GetSceneItemEnabled" {
                    return Ok(json!({"sceneItemEnabled":layer.visible}));
                }
                layer.visible = d["sceneItemEnabled"].as_bool().ok_or(INVALID)?;
                layer.transform();
                Ok(json!({}))
            }
            _ if op.contains("Input") => self.input_rpc(op, d),
            _ => self.output_rpc(op),
        }
    }

    fn input_rpc(&mut self, op: &str, d: &Value) -> Reply {
        let inputs = self
            .p
            .global
            .layers
            .iter_mut()
            .chain(self.p.scenes.iter_mut().flat_map(|s| &mut s.layers))
            .filter(|l| l.kind != "scene" && !l.ptr().is_null());
        if op == "GetInputList" {
            let list:Vec<_>=inputs.filter(|l|d["inputKind"].as_str().is_none_or(|s|s==l.kind))
              .map(|l|json!({"inputName":l.name,"inputUuid":l.source_uuid(),"inputKind":l.kind,"unversionedInputKind":l.kind})).collect();
            return Ok(json!({"inputs":list}));
        }
        let uuid = d["inputUuid"].as_str();
        let name = d["inputName"].as_str();
        if name.is_none() && uuid.is_none() {
            return Err(INVALID);
        }
        let mut found =
            inputs.filter(|l| uuid.map_or(name == Some(&l.name), |id| id == l.source_uuid()));
        let l = found.next().ok_or((600, "Fuente inexistente"))?;
        if found.next().is_some() {
            return Err((601, "Nombre repetido, usá inputUuid"));
        }
        if op.contains("MediaInput") {
            if l.flags & 8192 == 0 {
                return Err((605, "La fuente no es multimedia"));
            }
            let p = l.ptr();
            let a = api();
            unsafe {
                let total = (a.obs_source_media_get_duration)(p);
                let pos = (a.obs_source_media_get_time)(p);
                match op {
                    "GetMediaInputStatus" => {
                        let state = match (a.obs_source_media_get_state)(p) {
                            1 => "PLAYING",
                            2 => "OPENING",
                            3 => "BUFFERING",
                            4 => "PAUSED",
                            5 => "STOPPED",
                            6 => "ENDED",
                            7 => "ERROR",
                            _ => "NONE",
                        };
                        return Ok(
                            json!({"mediaState":format!("OBS_MEDIA_STATE_{state}"),"mediaDuration":total,"mediaCursor":pos}),
                        );
                    }
                    "TriggerMediaInputAction" => match d["mediaAction"].as_str() {
                        Some("OBS_WEBSOCKET_MEDIA_INPUT_ACTION_PLAY") => {
                            (a.obs_source_media_play_pause)(p, false)
                        }
                        Some("OBS_WEBSOCKET_MEDIA_INPUT_ACTION_PAUSE") => {
                            (a.obs_source_media_play_pause)(p, true)
                        }
                        Some("OBS_WEBSOCKET_MEDIA_INPUT_ACTION_STOP") => {
                            (a.obs_source_media_stop)(p)
                        }
                        Some("OBS_WEBSOCKET_MEDIA_INPUT_ACTION_RESTART") => {
                            (a.obs_source_media_restart)(p)
                        }
                        _ => return Err(INVALID),
                    },
                    "SetMediaInputCursor" | "OffsetMediaInputCursor" => {
                        if total <= 0 {
                            return Err((604, "Sin duración conocida"));
                        }
                        let ms = if op == "SetMediaInputCursor" {
                            d["mediaCursor"].as_i64().ok_or(INVALID)?
                        } else {
                            pos.saturating_add(d["mediaCursorOffset"].as_i64().ok_or(INVALID)?)
                        };
                        (a.obs_source_media_set_time)(p, ms.clamp(0, total));
                    }
                    _ => return Err(UNKNOWN),
                }
            }
            return Ok(json!({}));
        }
        if !l.audio() {
            return Err((604, "Fuente sin audio"));
        }
        match op {
            "GetInputAudioSyncOffset" => return Ok(json!({"inputAudioSyncOffset":l.sync})),
            "SetInputAudioSyncOffset" => {
                l.sync = d["inputAudioSyncOffset"]
                    .as_i64()
                    .filter(|v| (-950..=20000).contains(v))
                    .ok_or(INVALID)?
            }
            "GetInputAudioBalance" => return Ok(json!({"inputAudioBalance":l.pan})),
            "SetInputAudioBalance" => {
                l.pan = d["inputAudioBalance"]
                    .as_f64()
                    .filter(|v| (0.0..=1.0).contains(v))
                    .ok_or(INVALID)? as f32
            }
            "GetInputMute" => return Ok(json!({"inputMuted":l.muted})),
            "ToggleInputMute" => l.muted = !l.muted,
            "SetInputMute" => l.muted = d["inputMuted"].as_bool().ok_or(INVALID)?,
            "GetInputVolume" => {
                return Ok(
                    json!({"inputVolumeMul":l.volume,"inputVolumeDb":20.*l.volume.max(0.00001).log10()}),
                )
            }
            "SetInputVolume" => {
                let value = match (d["inputVolumeMul"].as_f64(), d["inputVolumeDb"].as_f64()) {
                    (Some(m), None) => m,
                    (None, Some(db)) if (-100.0..=6.0).contains(&db) => 10f64.powf(db / 20.),
                    _ => return Err(INVALID),
                };
                if !(0.0..=2.0).contains(&value) {
                    return Err((402, "Volumen fuera de rango"));
                }
                l.volume = value as f32;
            }
            _ => return Err(UNKNOWN),
        }
        l.mix();
        if op == "ToggleInputMute" {
            Ok(json!({"inputMuted":l.muted}))
        } else {
            Ok(json!({}))
        }
    }

    fn output_rpc(&mut self, op: &str) -> Reply {
        let kind = if op.contains("Record") {
            Kind::Record
        } else if op.contains("Stream") {
            Kind::Stream
        } else if op.contains("ReplayBuffer") {
            Kind::Replay
        } else if op.contains("VirtualCam") {
            Kind::Camera
        } else {
            return Err(UNKNOWN);
        };
        let output = self
            .outputs
            .list
            .iter()
            .find(|o| o.kind == kind && !o.stopping);
        let active = output.is_some();
        if op.starts_with("Get") {
            let mut reply = json!({"outputActive":active});
            if matches!(kind, Kind::Stream | Kind::Record) {
                let frames = output.map_or(0, |o| o.frames().max(0) as u64);
                let ms = frames * 1000 / u64::from(self.engine.fps.max(1));
                reply["outputTimecode"] = json!(format!(
                    "{:02}:{:02}:{:02}.{:03}",
                    ms / 3600000,
                    ms / 60000 % 60,
                    ms / 1000 % 60,
                    ms % 1000
                ));
                reply["outputDuration"] = json!(ms);
                reply["outputBytes"] = json!(output.map_or(0, |o| o.bytes()));
                if kind == Kind::Stream {
                    reply["outputReconnecting"] = json!(output.is_some_and(|o| o.reconnecting()));
                    reply["outputCongestion"] = json!(output.map_or(0., |o| o.congestion()));
                    reply["outputSkippedFrames"] = json!(output.map_or(0, |o| o.dropped()));
                    reply["outputTotalFrames"] = json!(frames);
                } else {
                    reply["outputPaused"] = json!(output.is_some_and(|o| o.paused()));
                }
            }
            return Ok(reply);
        }
        match op {
            "PauseRecord" | "ResumeRecord" | "ToggleRecordPause" => {
                let rec = output.ok_or(STOPPED)?;
                if self.outputs.has(Kind::Stream) || self.outputs.has(Kind::Replay) {
                    return Err((600, "El codificador está compartido"));
                }
                let pause = if op == "ToggleRecordPause" {
                    !rec.paused()
                } else {
                    op == "PauseRecord"
                };
                if pause != rec.paused() && !rec.pause(pause) {
                    return Err(FAILED);
                }
            }
            "SplitRecordFile" => {
                if !output.ok_or(STOPPED)?.command("split_file") {
                    return Err(FAILED);
                }
            }
            "SaveReplayBuffer" => {
                output.ok_or(STOPPED)?;
                self.outputs.save_replay().map_err(|_| FAILED)?
            }
            _ => {
                if op.starts_with("Start") && active {
                    return Err((500, "Salida ya activa"));
                }
                if op.starts_with("Stop") && !active {
                    return Err(STOPPED);
                }
                if !active && self.outputs.has(kind) {
                    return Err((500, "Salida en proceso de cierre"));
                }
                if !active
                    && kind == Kind::Stream
                    && !self.p.settings.targets.iter().any(|t| t.enabled)
                {
                    return Err((504, "Faltan destinos habilitados"));
                }
                let path = output.and_then(|o| o.initial_path.clone());
                self.toggle(kind);
                if !active && !self.outputs.has(kind) {
                    return Err(FAILED);
                }
                if op == "StopRecord" {
                    return Ok(json!({"outputPath":path}));
                }
                if op.starts_with("Toggle") {
                    return Ok(json!({"outputActive":!active}));
                }
            }
        }
        Ok(json!({}))
    }
}
