//! Per-eye view parameters (FOV + eye-to-head offset) read from the Wave SDK.
//! Sent to the server so it renders each eye for the Flow's actual optics.

use alvr_common::{Fov, ViewParams};

use crate::{ffi, math::mat4_to_pose};

unsafe fn eye_params(eye: ffi::WVR_Eye) -> ViewParams {
    // Wave gives frustum boundary tangents; ALVR's Fov wants radians.
    let (mut left, mut right, mut top, mut bottom) = (0f32, 0f32, 0f32, 0f32);
    ffi::WVR_GetClippingPlaneBoundary(eye, &mut left, &mut right, &mut top, &mut bottom);
    let fov = Fov {
        left: left.atan(),
        right: right.atan(),
        up: top.atan(),
        down: bottom.atan(),
    };

    let eye_to_head = ffi::WVR_GetTransformFromEyeToHead(eye, ffi::WVR_NumDoF_6DoF);

    ViewParams {
        pose: mat4_to_pose(&eye_to_head),
        fov,
    }
}

/// # Safety
/// Requires `WVR_Init`.
pub unsafe fn flow_view_params() -> [ViewParams; 2] {
    [eye_params(ffi::WVR_Eye_Left), eye_params(ffi::WVR_Eye_Right)]
}
