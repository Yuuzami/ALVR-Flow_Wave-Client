//! Draws a decoded frame (AHardwareBuffer) into the Wave eye textures via EGLImage +
//! GL_TEXTURE_EXTERNAL_OES. ALVR packs both views side by side: left u in [0,0.5],
//! right u in [0.5,1].

use std::ffi::{CString, c_char, c_void};

use crate::gl::*;

type EGLDisplay = *mut c_void;
type EGLContext = *mut c_void;
type EGLImageKHR = *mut c_void;
type EGLClientBuffer = *mut c_void;
type EGLenum = u32;
type EGLint = i32;
type EGLBoolean = u32;

const EGL_NO_CONTEXT: EGLContext = std::ptr::null_mut();
const EGL_NATIVE_BUFFER_ANDROID: EGLenum = 0x3140;
const EGL_IMAGE_PRESERVED_KHR: EGLint = 0x30D2;
const EGL_TRUE: EGLint = 1;
const EGL_NONE: EGLint = 0x3038;

extern "C" {
    fn eglGetCurrentDisplay() -> EGLDisplay;
    fn eglGetProcAddress(procname: *const c_char) -> *mut c_void;
}

type FnGetNativeClientBuffer = unsafe extern "C" fn(*const c_void) -> EGLClientBuffer;
type FnCreateImage =
    unsafe extern "C" fn(EGLDisplay, EGLContext, EGLenum, EGLClientBuffer, *const EGLint)
        -> EGLImageKHR;
type FnDestroyImage = unsafe extern "C" fn(EGLDisplay, EGLImageKHR) -> EGLBoolean;
type FnImageTargetTexture = unsafe extern "C" fn(GLenum, EGLImageKHR);

// uTransform maps the FOV-sized quad into the current eye's clip space, so the video
// is world-anchored and reprojects with head motion, matching ALVR's stream shader.
const VERTEX_SRC: &str = "#version 300 es\n\
uniform mat4 uTransform;\n\
out vec2 vUV;\n\
void main() {\n\
    vec2 uv = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));\n\
    vUV = uv;\n\
    gl_Position = uTransform * vec4(uv.x - 0.5, 0.5 - uv.y, 0.0, 1.0);\n\
}\n";

// Optional foveated-encoding de-warp (ALVR stream.wgsl ENABLE_FFE branch), gated by
// uFfe. The side-by-side split is applied last so each eye de-warps within its own half.
const FRAGMENT_SRC: &str = "#version 300 es\n\
#extension GL_OES_EGL_image_external_essl3 : require\n\
precision highp float;\n\
in vec2 vUV;\n\
uniform samplerExternalOES uTex;\n\
uniform float uOffset;\n\
uniform int uFfe;\n\
uniform int uViewIdx;\n\
uniform vec2 uViewSizeRatio;\n\
uniform vec2 uEdgeRatio;\n\
uniform vec2 uC1;\n\
uniform vec2 uC2;\n\
uniform vec2 uLoBound;\n\
uniform vec2 uHiBound;\n\
uniform vec2 uALeft;\n\
uniform vec2 uBLeft;\n\
uniform vec2 uARight;\n\
uniform vec2 uBRight;\n\
uniform vec2 uCRight;\n\
uniform int uFullRange;\n\
out vec4 fragColor;\n\
void main() {\n\
    vec2 uv = vUV;\n\
    if (uFfe == 1) {\n\
        vec2 c = uv;\n\
        if (uViewIdx == 1) c.x = 1.0 - c.x;\n\
        vec2 center = (c - uC1) * uEdgeRatio / uC2;\n\
        vec2 left_edge = (-uBLeft + sqrt(uBLeft * uBLeft + 4.0 * uALeft * c)) / (2.0 * uALeft);\n\
        vec2 right_edge = (-uBRight + sqrt(uBRight * uBRight - 4.0 * (uCRight - uARight * c))) / (2.0 * uARight);\n\
        if (c.x < uLoBound.x) c.x = left_edge.x; else if (c.x > uHiBound.x) c.x = right_edge.x; else c.x = center.x;\n\
        if (c.y < uLoBound.y) c.y = left_edge.y; else if (c.y > uHiBound.y) c.y = right_edge.y; else c.y = center.y;\n\
        c = c * uViewSizeRatio;\n\
        if (uViewIdx == 1) c.x = 1.0 - c.x;\n\
        uv = c;\n\
    }\n\
    vec3 color = texture(uTex, vec2(uv.x * 0.5 + uOffset, uv.y)).rgb;\n\
    // MediaCodec over-expands full-range content on decode; re-compress to counter it.\n\
    if (uFullRange == 1) color = 16.0/255.0 + (219.0/255.0) * color;\n\
    fragColor = vec4(color, 1.0);\n\
}\n";

unsafe fn load<T>(name: &str) -> Option<T> {
    let cname = CString::new(name).ok()?;
    let ptr = eglGetProcAddress(cname.as_ptr());
    if ptr.is_null() {
        log::error!("eglGetProcAddress failed for {name}");
        None
    } else {
        Some(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
    }
}

unsafe fn compile(kind: GLenum, src: &str) -> GLuint {
    let shader = glCreateShader(kind);
    let cstr = CString::new(src).unwrap();
    let ptr = cstr.as_ptr();
    glShaderSource(shader, 1, &ptr, std::ptr::null());
    glCompileShader(shader);
    let mut ok = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut buf = [0 as GLchar; 512];
        glGetShaderInfoLog(shader, 512, std::ptr::null_mut(), buf.as_mut_ptr());
        let msg = std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned();
        log::error!("shader compile failed: {msg}");
    }
    shader
}

struct FfeUniforms {
    ffe: GLint,
    view_idx: GLint,
    view_size_ratio: GLint,
    edge_ratio: GLint,
    c1: GLint,
    c2: GLint,
    lo_bound: GLint,
    hi_bound: GLint,
    a_left: GLint,
    b_left: GLint,
    a_right: GLint,
    b_right: GLint,
    c_right: GLint,
}

pub struct VideoRenderer {
    display: EGLDisplay,
    program: GLuint,
    tex: GLuint,
    vao: GLuint,
    u_offset: GLint,
    u_transform: GLint,
    u_full_range: GLint,
    full_range: bool,
    ffe_u: FfeUniforms,
    // None when the server sends plain (non-foveated) frames.
    ffe: Option<crate::ffe::FfeConstants>,
    // Kept alive so the OES texture stays valid between decodes.
    image: EGLImageKHR,
    has_frame: bool,
    get_native_client_buffer: FnGetNativeClientBuffer,
    create_image: FnCreateImage,
    destroy_image: FnDestroyImage,
    image_target_texture: FnImageTargetTexture,
}

impl VideoRenderer {
    /// # Safety
    /// Wave render thread with a current GL context.
    pub unsafe fn new() -> Option<Self> {
        let get_native_client_buffer = load("eglGetNativeClientBufferANDROID")?;
        let create_image = load("eglCreateImageKHR")?;
        let destroy_image = load("eglDestroyImageKHR")?;
        let image_target_texture = load("glEGLImageTargetTexture2DOES")?;

        let vs = compile(GL_VERTEX_SHADER, VERTEX_SRC);
        let fs = compile(GL_FRAGMENT_SHADER, FRAGMENT_SRC);
        let program = glCreateProgram();
        glAttachShader(program, vs);
        glAttachShader(program, fs);
        glLinkProgram(program);
        let mut ok = 0;
        glGetProgramiv(program, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            log::error!("video program link failed");
            return None;
        }

        let u_tex = glGetUniformLocation(program, c"uTex".as_ptr());
        let u_offset = glGetUniformLocation(program, c"uOffset".as_ptr());
        let u_transform = glGetUniformLocation(program, c"uTransform".as_ptr());
        let u_full_range = glGetUniformLocation(program, c"uFullRange".as_ptr());
        let ffe_u = FfeUniforms {
            ffe: glGetUniformLocation(program, c"uFfe".as_ptr()),
            view_idx: glGetUniformLocation(program, c"uViewIdx".as_ptr()),
            view_size_ratio: glGetUniformLocation(program, c"uViewSizeRatio".as_ptr()),
            edge_ratio: glGetUniformLocation(program, c"uEdgeRatio".as_ptr()),
            c1: glGetUniformLocation(program, c"uC1".as_ptr()),
            c2: glGetUniformLocation(program, c"uC2".as_ptr()),
            lo_bound: glGetUniformLocation(program, c"uLoBound".as_ptr()),
            hi_bound: glGetUniformLocation(program, c"uHiBound".as_ptr()),
            a_left: glGetUniformLocation(program, c"uALeft".as_ptr()),
            b_left: glGetUniformLocation(program, c"uBLeft".as_ptr()),
            a_right: glGetUniformLocation(program, c"uARight".as_ptr()),
            b_right: glGetUniformLocation(program, c"uBRight".as_ptr()),
            c_right: glGetUniformLocation(program, c"uCRight".as_ptr()),
        };
        glUseProgram(program);
        glUniform1i(u_tex, 0);

        let mut tex = 0;
        glGenTextures(1, &mut tex);
        let mut vao = 0;
        glGenVertexArrays(1, &mut vao);

        log::info!("VideoRenderer ready");
        Some(Self {
            display: eglGetCurrentDisplay(),
            program,
            tex,
            vao,
            u_offset,
            u_transform,
            u_full_range,
            full_range: false,
            ffe_u,
            ffe: None,
            image: std::ptr::null_mut(),
            has_frame: false,
            get_native_client_buffer,
            create_image,
            destroy_image,
            image_target_texture,
        })
    }

    /// # Safety
    /// Wave render thread.
    pub unsafe fn update_frame(&mut self, ahardware_buffer: *mut c_void) {
        if !self.image.is_null() {
            (self.destroy_image)(self.display, self.image);
        }
        let client_buffer = (self.get_native_client_buffer)(ahardware_buffer);
        let attribs = [EGL_IMAGE_PRESERVED_KHR, EGL_TRUE, EGL_NONE];
        self.image = (self.create_image)(
            self.display,
            EGL_NO_CONTEXT,
            EGL_NATIVE_BUFFER_ANDROID,
            client_buffer,
            attribs.as_ptr(),
        );
        glBindTexture(GL_TEXTURE_EXTERNAL_OES, self.tex);
        (self.image_target_texture)(GL_TEXTURE_EXTERNAL_OES, self.image);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        self.has_frame = true;
    }

    pub fn has_frame(&self) -> bool {
        self.has_frame
    }

    pub fn set_ffe(&mut self, ffe: Option<crate::ffe::FfeConstants>) {
        self.ffe = ffe;
        log::info!("FFE de-warp {}", if self.ffe.is_some() { "ENABLED" } else { "disabled" });
    }

    pub fn set_full_range(&mut self, full_range: bool) {
        self.full_range = full_range;
        log::info!("full-range fix {}", if full_range { "ON" } else { "off" });
    }

    /// # Safety
    /// Wave render thread; a frame FBO must be bound; [`update_frame`] called at least once.
    pub unsafe fn draw_eye(&self, offset: f32, transform: &[f32; 16]) {
        glUseProgram(self.program);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_EXTERNAL_OES, self.tex);
        glUniform1f(self.u_offset, offset);
        glUniformMatrix4fv(self.u_transform, 1, 0, transform.as_ptr());
        glUniform1i(self.u_full_range, if self.full_range { 1 } else { 0 });

        let u = &self.ffe_u;
        glUniform1i(u.view_idx, if offset > 0.25 { 1 } else { 0 });
        if let Some(f) = &self.ffe {
            glUniform1i(u.ffe, 1);
            glUniform2f(u.view_size_ratio, f.view_size_ratio.x, f.view_size_ratio.y);
            glUniform2f(u.edge_ratio, f.edge_ratio.x, f.edge_ratio.y);
            glUniform2f(u.c1, f.c1.x, f.c1.y);
            glUniform2f(u.c2, f.c2.x, f.c2.y);
            glUniform2f(u.lo_bound, f.lo_bound.x, f.lo_bound.y);
            glUniform2f(u.hi_bound, f.hi_bound.x, f.hi_bound.y);
            glUniform2f(u.a_left, f.a_left.x, f.a_left.y);
            glUniform2f(u.b_left, f.b_left.x, f.b_left.y);
            glUniform2f(u.a_right, f.a_right.x, f.a_right.y);
            glUniform2f(u.b_right, f.b_right.x, f.b_right.y);
            glUniform2f(u.c_right, f.c_right.x, f.c_right.y);
        } else {
            glUniform1i(u.ffe, 0);
        }

        glBindVertexArray(self.vao);
        glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    }
}
