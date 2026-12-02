//! Per-eye reprojection (async timewarp), a 1:1 port of ALVR's stream renderer.
//! The frame is a quad sized by the FOV the server rendered for (the input view
//! params), viewed from the current per-eye pose.
//!
//! The input FOV must come from report_compositor_start, not the raw Flow FOV;
//! send_view_params rewrites the FOV for the OpenVR server, and sizing the quad from
//! the server-returned value is what makes the image line up instead of zooming.

use alvr_common::{
    Fov, ViewParams,
    glam::{Mat4, Vec3, Vec4},
};

use crate::ffi;

pub struct EyeConstants {
    eye_to_head: [Mat4; 2],
    fov: [Fov; 2],
}

// WVR stores matrices row-major; glam wants column-major.
pub fn wvr_mat_to_glam(m: &ffi::WVR_Matrix4f) -> Mat4 {
    let a = &m.m;
    Mat4::from_cols_array(&[
        a[0][0], a[1][0], a[2][0], a[3][0],
        a[0][1], a[1][1], a[2][1], a[3][1],
        a[0][2], a[1][2], a[2][2], a[3][2],
        a[0][3], a[1][3], a[2][3], a[3][3],
    ])
}

// ALVR's projection_from_fov without the wgpu vertical flip: this renders into a GL
// FBO whose NDC is Y-up, so the standard signs stay. Verified on-device to equal
// Wave's own WVR_GetProjection. Only clip x/y/w matter for the single quad.
fn projection_from_fov(fov: Fov) -> Mat4 {
    const NEAR: f32 = 0.1;

    let tanl = fov.left.tan();
    let tanr = fov.right.tan();
    let tanu = fov.up.tan();
    let tand = fov.down.tan();
    let a = 2.0 / (tanr - tanl);
    let b = 2.0 / (tanu - tand);
    let c = (tanr + tanl) / (tanr - tanl);
    let d = (tanu + tand) / (tanu - tand);

    Mat4::from_cols(
        Vec4::new(a, 0.0, c, 0.0),
        Vec4::new(0.0, b, d, 0.0),
        Vec4::new(0.0, 0.0, -1.0, -NEAR),
        Vec4::new(0.0, 0.0, -1.0, 0.0),
    )
    .transpose()
}

/// # Safety
/// Requires `WVR_Init`.
pub unsafe fn eye_constants(fov: [Fov; 2]) -> EyeConstants {
    let e2h = |eye| {
        wvr_mat_to_glam(&ffi::WVR_GetTransformFromEyeToHead(eye, ffi::WVR_NumDoF_6DoF))
    };
    EyeConstants {
        eye_to_head: [e2h(ffi::WVR_Eye_Left), e2h(ffi::WVR_Eye_Right)],
        fov,
    }
}

pub fn output_view_params(c: &EyeConstants, head: Mat4) -> [Mat4; 2] {
    [head * c.eye_to_head[0], head * c.eye_to_head[1]]
}

pub fn output_fov(c: &EyeConstants, eye: usize) -> Fov {
    c.fov[eye]
}

// Places the video quad at quad_depth sized by the render FOV (ALVR's model matrix).
fn model_from_fov(fov: Fov) -> Mat4 {
    let tanl = fov.left.tan();
    let tanr = fov.right.tan();
    let tanu = fov.up.tan();
    let tand = fov.down.tan();
    let width = tanr - tanl;
    let height = tanu - tand;
    let quad_depth = 1000.0f32;

    Mat4::from_translation(Vec3::new(0.0, 0.0, -quad_depth * 0.5))
        * Mat4::from_scale(Vec3::new(quad_depth, quad_depth, quad_depth * 0.5))
        * Mat4::from_translation(Vec3::new(width / 2.0 + tanl, height / 2.0 + tand, -1.0))
        * Mat4::from_scale(Vec3::new(width, height, 1.0))
}

pub fn eye_transform(
    input: &ViewParams,
    output_pose: Mat4,
    output_fov: Fov,
    eye: usize,
    cvg: f32,
    zoom: f32,
) -> [f32; 16] {
    let input_mat4 =
        Mat4::from_translation(input.pose.position) * Mat4::from_quat(input.pose.orientation);
    let view = output_pose.inverse() * input_mat4;
    let transform = projection_from_fov(output_fov) * view * model_from_fov(input.fov);

    // Debug clip-space adjust: uniform zoom + per-eye inward shift. Positive cvg
    // squeezes the eyes together; both are no-ops at defaults (cvg=0, zoom=1).
    let sign = if eye == 0 { 1.0 } else { -1.0 };
    let adjust = Mat4::from_cols(
        Vec4::new(zoom, 0.0, 0.0, 0.0),
        Vec4::new(0.0, zoom, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(sign * cvg, 0.0, 0.0, 1.0),
    );
    (adjust * transform).to_cols_array()
}
