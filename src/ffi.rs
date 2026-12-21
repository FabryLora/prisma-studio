//! libobs 33, Win64. The library stays loaded until process exit. All
//! reference-counted handles are owned by the UI thread.
use libloading::Library;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
    sync::OnceLock,
};
pub type Ptr = *mut c_void;
pub type Str = *const c_char;
pub const NIL: Ptr = std::ptr::null_mut();
pub fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}
pub unsafe fn string(p: Str) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

#[repr(C)]
pub struct VideoInfo {
    pub graphics: Str,
    pub fps: u32,
    pub denominator: u32,
    pub width: u32,
    pub height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub format: i32,
    pub adapter: u32,
    pub gpu: bool,
    pub space: i32,
    pub range: i32,
    pub scale: i32,
}
#[repr(C)]
pub struct Frame {
    pub planes: [*const u8; 8],
    pub stride: [u32; 8],
    pub timestamp: u64,
}
#[repr(C)]
pub struct MouseEvent {
    pub modifiers: u32,
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct KeyEvent {
    pub modifiers: u32,
    pub text: Str,
    pub native_modifiers: u32,
    pub scancode: u32,
    pub key: u32,
}
pub type FrameCallback = unsafe extern "C" fn(Ptr, *const Frame);
pub type MeterCallback = unsafe extern "C" fn(Ptr, *const f32, *const f32, *const f32);
#[repr(C)]
#[derive(Default)]
pub struct CallData {
    pub stack: *mut u8,
    size: usize,
    capacity: usize,
    fixed: bool,
}

macro_rules! bindings {
    ($($name:ident($($arg:ty),*) $(-> $out:ty)?;)+) => {
        pub struct Api {
            $ (pub $name:unsafe extern "C" fn($($arg),*) $(-> $out)?,)+
            _library:Library,
        }
        impl Api {
            pub unsafe fn load(path:&Path)->Result<Self,String> {
                let lib=Library::new(path).map_err(|e|format!("{}: {e}",path.display()))?;
                Ok(Self {
                    $ ($name: *lib.get(concat!(stringify!($name),"\0").as_bytes()).map_err(|e|format!("{}: {e}",stringify!($name)))?,)+
                    _library:lib,
                })
            }
        }
    }
}
bindings! {
    obs_get_version()->u32;
    obs_startup(Str,Str,Ptr)->bool;
    obs_shutdown();
    obs_wait_for_destroy_queue()->bool;
    obs_reset_audio(*const u32)->bool;
    obs_reset_video(*mut VideoInfo)->i32;
    obs_open_module(*mut Ptr,Str,Str)->i32;
    obs_init_module(Ptr)->bool;
    obs_post_load_modules();
    obs_get_audio()->Ptr;
    obs_get_video()->Ptr;
    obs_get_output_source(u32)->Ptr;
    obs_view_create()->Ptr;
    obs_view_destroy(Ptr);
    obs_view_add2(Ptr,*mut VideoInfo)->Ptr;
    obs_view_remove(Ptr);
    obs_view_set_source(Ptr,u32,Ptr);
    obs_enter_graphics();
    obs_leave_graphics();
    obs_add_main_render_callback(unsafe extern "C" fn(Ptr,u32,u32),Ptr);
    obs_remove_main_render_callback(unsafe extern "C" fn(Ptr,u32,u32),Ptr);
    obs_source_get_ref(Ptr)->Ptr;
    obs_source_video_render(Ptr);
    obs_source_inc_showing(Ptr);
    obs_source_send_mouse_click(Ptr,*const MouseEvent,i32,bool,u32);
    obs_source_send_mouse_move(Ptr,*const MouseEvent,bool);
    obs_source_send_mouse_wheel(Ptr,*const MouseEvent,i32,i32);
    obs_source_send_focus(Ptr,bool);
    obs_source_send_key_click(Ptr,*const KeyEvent,bool);
    obs_source_dec_showing(Ptr);
    gs_texrender_create(i32,i32)->Ptr;
    gs_texrender_destroy(Ptr);
    gs_texrender_reset(Ptr);
    gs_texrender_begin(Ptr,u32,u32)->bool;
    gs_texrender_end(Ptr);
    gs_texrender_get_texture(Ptr)->Ptr;
    gs_stagesurface_create(u32,u32,i32)->Ptr;
    gs_stagesurface_destroy(Ptr);
    gs_stage_texture(Ptr,Ptr);
    gs_stagesurface_map(Ptr,*mut *mut u8,*mut u32)->bool;
    gs_stagesurface_unmap(Ptr);
    gs_clear(u32,*const f32,f32,u8);
    gs_ortho(f32,f32,f32,f32,f32,f32);
    obs_property_group_type(Ptr)->i32;
    obs_property_path_type(Ptr)->i32;
    obs_get_video_info(*mut VideoInfo)->bool;
    obs_get_active_fps()->f64;
    obs_get_lagged_frames()->u32;
    obs_add_raw_video_callback2(*const u32,u32,FrameCallback,Ptr);
    obs_remove_raw_video_callback(FrameCallback,Ptr);
    obs_enum_input_types2(usize,*mut Str,*mut Str)->bool;
    obs_enum_filter_types(usize,*mut Str)->bool;
    obs_enum_encoder_types(usize,*mut Str)->bool;
    obs_enum_output_types(usize,*mut Str)->bool;
    obs_enum_transition_types(usize,*mut Str)->bool;
    obs_get_encoder_codec(Str)->Str;
    obs_get_encoder_caps(Str)->u32;
    obs_encoder_get_display_name(Str)->Str;
    obs_get_source_output_flags(Str)->u32;
    obs_get_latest_input_type_id(Str)->Str;
    obs_source_get_display_name(Str)->Str;
    obs_data_create_from_json(Str)->Ptr;
    obs_data_get_json_with_defaults(Ptr)->Str;
    obs_data_release(Ptr);
    obs_set_output_source(u32,Ptr);
    obs_scene_create_private(Str)->Ptr;
    obs_scene_release(Ptr);
    obs_scene_get_source(Ptr)->Ptr;
    obs_scene_add(Ptr,Ptr)->Ptr;
    obs_sceneitem_set_bounds_type(Ptr,i32);
    obs_sceneitem_set_bounds_crop(Ptr,bool);
    obs_sceneitem_set_bounds(Ptr,*const f32);
    obs_sceneitem_set_pos(Ptr,*const f32);
    obs_sceneitem_set_rot(Ptr,f32);
    obs_sceneitem_set_crop(Ptr,*const i32);
    obs_sceneitem_set_visible(Ptr,bool)->bool;
    obs_sceneitem_set_order_position(Ptr,i32);
    obs_sceneitem_set_scale(Ptr,*const f32);
    obs_sceneitem_remove(Ptr);
    obs_sceneitem_get_id(Ptr)->i64;
    obs_source_get_uuid(Ptr)->Str;
    obs_source_create(Str,Str,Ptr,Ptr)->Ptr;
    obs_source_create_private(Str,Str,Ptr)->Ptr;
    obs_source_get_settings(Ptr)->Ptr;
    obs_source_get_output_flags(Ptr)->u32;
    obs_source_release(Ptr);
    obs_source_update(Ptr,Ptr);
    obs_source_set_volume(Ptr,f32);
    obs_source_set_muted(Ptr,bool);
    obs_source_set_balance_value(Ptr,f32);
    obs_source_set_sync_offset(Ptr,i64);
    obs_source_set_monitoring_enabled(Ptr,bool);
    obs_source_get_flags(Ptr)->u32;
    obs_source_set_flags(Ptr,u32);
    obs_sceneitem_set_scale_filter(Ptr,i32);
    obs_sceneitem_set_blending_mode(Ptr,i32);
    obs_source_set_deinterlace_mode(Ptr,i32);
    obs_source_get_width(Ptr)->u32;
    obs_source_get_height(Ptr)->u32;
    obs_source_set_audio_mixers(Ptr,u32);
    obs_source_set_enabled(Ptr,bool);
    obs_source_filter_add(Ptr,Ptr);
    obs_source_filter_remove(Ptr,Ptr);
    obs_source_media_play_pause(Ptr,bool);
    obs_source_media_restart(Ptr);
    obs_source_media_stop(Ptr);
    obs_source_media_get_time(Ptr)->i64;
    obs_source_media_get_duration(Ptr)->i64;
    obs_source_media_get_state(Ptr)->i32;
    obs_source_media_set_time(Ptr,i64);
    obs_transition_set(Ptr,Ptr);
    obs_transition_start(Ptr,i32,u32,Ptr)->bool;
    obs_volmeter_create(i32)->Ptr;
    obs_volmeter_destroy(Ptr);
    obs_volmeter_attach_source(Ptr,Ptr)->bool;
    obs_volmeter_add_callback(Ptr,MeterCallback,Ptr);
    obs_volmeter_remove_callback(Ptr,MeterCallback,Ptr);
    obs_source_properties(Ptr)->Ptr;
    obs_properties_destroy(Ptr);
    obs_properties_first(Ptr)->Ptr;
    obs_properties_apply_settings(Ptr,Ptr);
    obs_property_next(*mut Ptr)->bool;
    obs_property_name(Ptr)->Str;
    obs_property_description(Ptr)->Str;
    obs_property_get_type(Ptr)->i32;
    obs_property_visible(Ptr)->bool;
    obs_property_enabled(Ptr)->bool;
    obs_property_int_min(Ptr)->i32;
    obs_property_int_max(Ptr)->i32;
    obs_property_float_min(Ptr)->f64;
    obs_property_float_max(Ptr)->f64;
    obs_property_group_content(Ptr)->Ptr;
    obs_property_list_format(Ptr)->i32;
    obs_property_list_item_count(Ptr)->usize;
    obs_property_list_item_name(Ptr,usize)->Str;
    obs_property_list_item_int(Ptr,usize)->i64;
    obs_property_list_item_string(Ptr,usize)->Str;
    obs_property_list_item_float(Ptr,usize)->f64;
    obs_property_list_item_bool(Ptr,usize)->bool;
    obs_property_text_type(Ptr)->i32;
    obs_property_button_clicked(Ptr,Ptr)->bool;
    obs_video_encoder_create(Str,Str,Ptr,Ptr)->Ptr;
    obs_audio_encoder_create(Str,Str,Ptr,usize,Ptr)->Ptr;
    obs_encoder_set_video(Ptr,Ptr);
    obs_encoder_set_audio(Ptr,Ptr);
    obs_encoder_release(Ptr);
    obs_service_create_private(Str,Str,Ptr)->Ptr;
    obs_service_release(Ptr);
    obs_output_create(Str,Str,Ptr,Ptr)->Ptr;
    obs_output_release(Ptr);
    obs_output_set_service(Ptr,Ptr);
    obs_output_set_reconnect_settings(Ptr,i32,i32);
    obs_output_set_delay(Ptr,u32,u32);
    obs_output_set_video_encoder(Ptr,Ptr);
    obs_output_set_audio_encoder(Ptr,Ptr,usize);
    obs_output_get_video_encoder(Ptr)->Ptr;
    obs_output_get_audio_encoder(Ptr,usize)->Ptr;
    obs_output_set_media(Ptr,Ptr,Ptr);
    obs_output_start(Ptr)->bool;
    obs_output_stop(Ptr);
    obs_output_paused(Ptr)->bool;
    obs_output_pause(Ptr,bool)->bool;
    obs_output_force_stop(Ptr);
    obs_output_active(Ptr)->bool;
    obs_output_reconnecting(Ptr)->bool;
    obs_output_get_congestion(Ptr)->f32;
    obs_output_get_total_bytes(Ptr)->u64;
    obs_output_get_signal_handler(Ptr)->Ptr;
    signal_handler_connect(Ptr,Str,unsafe extern "C" fn(Ptr,*mut CallData),Ptr);
    signal_handler_disconnect(Ptr,Str,unsafe extern "C" fn(Ptr,*mut CallData),Ptr);
    obs_enum_audio_monitoring_devices(unsafe extern "C" fn(Ptr,Str,Str)->bool,Ptr);
    obs_set_audio_monitoring_device(Str,Str)->bool;
    obs_get_average_frame_time_ns()->u64;
    obs_output_get_frames_dropped(Ptr)->i32;
    obs_output_get_total_frames(Ptr)->i32;
    obs_output_get_last_error(Ptr)->Str;
    obs_output_get_proc_handler(Ptr)->Ptr;
    proc_handler_call(Ptr,Str,*mut CallData)->bool;
    bfree(Ptr);
}
pub static API: OnceLock<Api> = OnceLock::new();
pub fn api() -> &'static Api {
    API.get().expect("libobs sin inicializar")
}
pub struct Handle(pub Ptr, pub unsafe extern "C" fn(Ptr));
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { (self.1)(self.0) }
        }
    }
}
impl Handle {
    pub fn checked(self, kind: &str) -> Result<Self, String> {
        if self.0.is_null() {
            Err(format!("No se pudo crear {kind}"))
        } else {
            Ok(self)
        }
    }
    pub fn data(settings: &serde_json::Value) -> Self {
        unsafe {
            Self(
                (api().obs_data_create_from_json)(c(&settings.to_string()).as_ptr()),
                api().obs_data_release,
            )
        }
    }
}
