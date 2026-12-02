//! Head pose sampling from Wave Native.

use std::sync::Mutex;
use std::time::Instant;

use alvr_common::DeviceMotion;

use alvr_common::glam::Vec3;

use crate::{
    ffi,
    math::{mat4_to_pose, vec3},
};

// Floor origin, so head and hand poses share ALVR's play-space frame.
pub const ORIGIN: ffi::WVR_PoseOriginModel = ffi::WVR_PoseOriginModel_OriginOnGround;

static VEL_LP: Mutex<Option<(Vec3, Instant)>> = Mutex::new(None);

fn lp_alpha(fc: f32, dt: f32) -> f32 {
    let tau = 1.0 / (2.0 * std::f32::consts::PI * fc.max(1e-3));
    1.0 / (1.0 + tau / dt)
}

/// # Safety
/// Requires `WVR_Init` to have succeeded.
pub unsafe fn head_motion(predicted_ms: u32, vel_gain: f32, vel_cutoff: f32) -> Option<DeviceMotion> {
    let mut state: ffi::WVR_PoseState = std::mem::zeroed();
    ffi::WVR_GetPoseState(
        ffi::WVR_DeviceType_HMD,
        ORIGIN,
        predicted_ms,
        &mut state,
    );

    if !state.isValidPose {
        return None;
    }

    // Positional prediction only. Wave's angular units don't match ALVR's convention
    // and predicting rotation here overshoots aim; reprojection already timewarps it.
    let raw = vec3(&state.velocity);
    let raw = if raw.is_finite() { raw } else { Vec3::ZERO };
    // Raw velocity is noisy and twitches the server's extrapolation; low-pass then scale.
    let smoothed = if let Ok(mut g) = VEL_LP.lock() {
        let now = Instant::now();
        let s = match *g {
            Some((prev, t)) => {
                let dt = (now - t).as_secs_f32().clamp(0.001, 0.05);
                prev + lp_alpha(vel_cutoff, dt) * (raw - prev)
            }
            None => raw,
        };
        *g = Some((s, now));
        s
    } else {
        raw
    };
    // Clamp so a spike can't fling the head device.
    let linear_velocity = (smoothed * vel_gain).clamp_length_max(6.0);
    Some(DeviceMotion {
        pose: mat4_to_pose(&state.poseMatrix),
        linear_velocity,
        angular_velocity: Vec3::ZERO,
    })
}
