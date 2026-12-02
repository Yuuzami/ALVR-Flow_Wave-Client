//! Wave render loop. WVR_RenderInit provides the GLES context on the Wave render
//! thread; each frame binds the next queue texture to an FBO, draws, and submits.

use crate::{ffi, gl, video::VideoRenderer};

pub struct Renderer {
    width: u32,
    height: u32,
    eye_queues: [ffi::WVR_TextureQueueHandle_t; 2],
    fbo: gl::GLuint,
}

impl Renderer {
    /// # Safety
    /// Call on the Wave render thread after `WVR_Init`.
    pub unsafe fn new() -> Option<Self> {
        let mut params: ffi::WVR_RenderInitParams = std::mem::zeroed();
        params.graphicsApi = ffi::WVR_GraphicsApiType_OpenGL;
        params.renderConfig = ffi::WVR_RenderConfig_Default as u64;
        let err = ffi::WVR_RenderInit(&mut params);
        if err != ffi::WVR_RenderError_None {
            log::error!("WVR_RenderInit failed: {err}");
            return None;
        }

        let mut width = 0u32;
        let mut height = 0u32;
        ffi::WVR_GetRenderTargetSize(&mut width, &mut height);
        log::info!("render target {width}x{height} per eye");

        let obtain = || {
            ffi::WVR_ObtainTextureQueue(
                ffi::WVR_TextureTarget_2D,
                ffi::WVR_TextureFormat_RGBA,
                ffi::WVR_TextureType_UnsignedByte,
                width,
                height,
                0,
            )
        };
        let eye_queues = [obtain(), obtain()];

        let mut fbo = 0;
        gl::glGenFramebuffers(1, &mut fbo);

        Some(Self { width, height, eye_queues, fbo })
    }

    /// # Safety
    /// Wave render thread, after [`Renderer::new`].
    pub unsafe fn submit_frame(
        &self,
        hmd_pose: *const ffi::WVR_PoseState,
        video: Option<&VideoRenderer>,
        transforms: Option<&[[f32; 16]; 2]>,
    ) {
        let draw_video =
            video.map(|v| v.has_frame()).unwrap_or(false) && transforms.is_some();

        for (i, eye) in [ffi::WVR_Eye_Left, ffi::WVR_Eye_Right].into_iter().enumerate() {
            let queue = self.eye_queues[i];
            let index = ffi::WVR_GetAvailableTextureIndex(queue);
            let mut tex = ffi::WVR_GetTexture(queue, index);

            gl::glBindFramebuffer(gl::GL_FRAMEBUFFER, self.fbo);
            gl::glFramebufferTexture2D(
                gl::GL_FRAMEBUFFER,
                gl::GL_COLOR_ATTACHMENT0,
                gl::GL_TEXTURE_2D,
                tex.id as usize as gl::GLuint,
                0,
            );
            gl::glViewport(0, 0, self.width as i32, self.height as i32);

            if draw_video {
                // Clear to black first; the reprojected quad may not fill the eye.
                gl::glClearColor(0.0, 0.0, 0.0, 1.0);
                gl::glClear(gl::GL_COLOR_BUFFER_BIT | gl::GL_DEPTH_BUFFER_BIT);
                video
                    .unwrap()
                    .draw_eye(if i == 0 { 0.0 } else { 0.5 }, &transforms.unwrap()[i]);
            } else {
                // Placeholder clear; also keeps frames flowing before streaming starts
                // (Wave's watchdog kills apps that stop submitting).
                gl::glClearColor(0.0, 0.25 + 0.1 * i as f32, 0.55, 1.0);
                gl::glClear(gl::GL_COLOR_BUFFER_BIT | gl::GL_DEPTH_BUFFER_BIT);
            }

            tex.layout.leftLowUVs.v = [0.0, 0.0];
            tex.layout.rightUpUVs.v = [1.0, 1.0];

            ffi::WVR_SubmitFrame(eye, &tex, hmd_pose, ffi::WVR_SubmitExtend_Default);
        }
    }
}
