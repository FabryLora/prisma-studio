//! Independent view of the selected scene. Only the transition on channel
//! zero feeds the encoders. The preview never activates a second audio mix.
use crate::{engine::Pixels, ffi::*};
pub struct Studio(Box<View>);
struct View {
    src: Handle,
    render: Ptr,
    stage: Ptr,
    pixels: Pixels,
    source_size: Option<[usize; 2]>,
}
impl Studio {
    pub fn new(src: Ptr, size: [usize; 2]) -> Result<Self, String> {
        Self::render(src, size, None)
    }
    pub fn browser(src: Ptr, size: [usize; 2]) -> Result<Self, String> {
        Self::render(src, size, Some(size))
    }
    fn render(src: Ptr, size: [usize; 2], source_size: Option<[usize; 2]>) -> Result<Self, String> {
        let a = api();
        unsafe {
            (a.obs_enter_graphics)();
            let render = (a.gs_texrender_create)(3, 0);
            let stage = (a.gs_stagesurface_create)(size[0] as u32, size[1] as u32, 3);
            if render.is_null() || stage.is_null() {
                (a.gs_texrender_destroy)(render);
                (a.gs_stagesurface_destroy)(stage);
                (a.obs_leave_graphics)();
                return Err("Falló la segunda vista de video".into());
            }
            (a.obs_leave_graphics)();
            let src = Handle((a.obs_source_get_ref)(src), a.obs_source_release);
            (a.obs_source_inc_showing)(src.0);
            let mut view = Box::new(View {
                src,
                render,
                stage,
                pixels: Pixels::new(size),
                source_size,
            });
            (a.obs_add_main_render_callback)(render_preview, (&mut *view as *mut View).cast());
            Ok(Self(view))
        }
    }
    pub fn pixels(&self) -> &Pixels {
        &self.0.pixels
    }
}
impl Drop for Studio {
    fn drop(&mut self) {
        unsafe {
            let a = api();
            (a.obs_remove_main_render_callback)(render_preview, (&mut *self.0 as *mut View).cast());
            (a.obs_source_dec_showing)(self.0.src.0);
            (a.obs_enter_graphics)();
            (a.gs_texrender_destroy)(self.0.render);
            (a.gs_stagesurface_destroy)(self.0.stage);
            (a.obs_leave_graphics)();
        }
    }
}
unsafe extern "C" fn render_preview(data: Ptr, w: u32, h: u32) {
    let view = &*data.cast::<View>();
    let Ok(mut pixels) = view.pixels.frame.try_lock() else {
        return;
    };
    if pixels.is_some() {
        return;
    }
    let a = api();
    let [width, height] = view.pixels.size;
    (a.gs_texrender_reset)(view.render);
    if !(a.gs_texrender_begin)(view.render, width as u32, height as u32) {
        return;
    }
    #[repr(align(16))]
    struct Color([f32; 4]);
    (a.gs_clear)(1, Color([0., 0., 0., 1.]).0.as_ptr(), 1., 0);
    let [w, h] = view.source_size.unwrap_or([w as usize, h as usize]);
    (a.gs_ortho)(0., w as f32, 0., h as f32, -100., 100.);
    (a.obs_source_video_render)(view.src.0);
    (a.gs_texrender_end)(view.render);
    (a.gs_stage_texture)(view.stage, (a.gs_texrender_get_texture)(view.render));
    let mut ptr = std::ptr::null_mut();
    let mut stride = 0;
    if (a.gs_stagesurface_map)(view.stage, &mut ptr, &mut stride) {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            rgba.extend_from_slice(std::slice::from_raw_parts(
                ptr.add(y * stride as usize),
                width * 4,
            ));
        }
        (a.gs_stagesurface_unmap)(view.stage);
        *pixels = Some(rgba);
    }
}
