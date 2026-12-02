//! Wave hand tracking to ALVR/SteamVR skeletal mapping.
//!
//! Wave's WVR_HandJoint enum and OpenXR's XR_HAND_JOINT_* share the same 26-joint
//! layout, so the skeleton is a direct index-for-index copy.

use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};
use std::time::Instant;

use alvr_common::{
    DeviceMotion, Pose,
    glam::{Quat, Vec3},
};

static FAIL_COUNT: AtomicU32 = AtomicU32::new(0);

// One Euro filter on the wrist position: cutoff rises with hand speed, so it smooths
// hard at rest and barely filters fast motion.
struct HandFilter {
    xf: Vec3,
    dxf: Vec3,
    last: Instant,
}
static HAND_FILTER: [Mutex<Option<HandFilter>>; 2] = [Mutex::new(None), Mutex::new(None)];

fn oe_alpha(fc: f32, dt: f32) -> f32 {
    let tau = 1.0 / (2.0 * std::f32::consts::PI * fc.max(1e-3));
    1.0 / (1.0 + tau / dt)
}

// Beyond this, snap instead of easing; easing a reacquire reads as slow drift.
const HAND_SNAP_M: f32 = 0.15;

pub fn smooth_position(slot: usize, pos: Vec3, min_cutoff: f32, beta: f32) -> Vec3 {
    if slot >= 2 || !pos.is_finite() {
        return pos;
    }
    let mut guard = match HAND_FILTER[slot].lock() {
        Ok(g) => g,
        Err(_) => return pos,
    };
    let now = Instant::now();
    let f = match guard.as_mut() {
        Some(f) if f.xf.is_finite() => f,
        _ => {
            *guard = Some(HandFilter { xf: pos, dxf: Vec3::ZERO, last: now });
            return pos;
        }
    };
    let dt = (now - f.last).as_secs_f32().clamp(0.001, 0.05);
    f.last = now;

    if (pos - f.xf).length() > HAND_SNAP_M {
        f.xf = pos;
        f.dxf = Vec3::ZERO;
        return pos;
    }

    let dx = (pos - f.xf) / dt;
    f.dxf += oe_alpha(1.0, dt) * (dx - f.dxf);
    let cutoff = min_cutoff + beta * f.dxf.length();
    f.xf += oe_alpha(cutoff, dt) * (pos - f.xf);
    f.xf
}

use crate::{
    ffi::{self, WVR_HandJointData, WVR_Pose, WVR_Vector3f},
    pose::ORIGIN,
};

pub const JOINT_COUNT: usize = 26;

// WVR_HandJoint_Wrist; the whole-hand pose comes from here.
pub const WRIST: usize = 1;

fn vec3(v: &WVR_Vector3f) -> Vec3 {
    Vec3::new(v.v[0], v.v[1], v.v[2])
}

// Wave quaternion is stored (w, x, y, z); glam wants (x, y, z, w).
fn pose(p: &WVR_Pose) -> Pose {
    Pose {
        position: Vec3::new(p.position.v[0], p.position.v[1], p.position.v[2]),
        orientation: Quat::from_xyzw(p.rotation.x, p.rotation.y, p.rotation.z, p.rotation.w),
    }
}

/// # Safety
/// `data.joints` must point to at least `data.jointCount` valid poses.
pub unsafe fn convert(
    data: &WVR_HandJointData,
    grip_offset: Quat,
) -> Option<([Pose; JOINT_COUNT], DeviceMotion)> {
    if !data.isValidPose || (data.jointCount as usize) < JOINT_COUNT || data.joints.is_null() {
        return None;
    }

    let joints = std::slice::from_raw_parts(data.joints, JOINT_COUNT);

    let mut skeleton = [Pose::default(); JOINT_COUNT];
    for (dst, src) in skeleton.iter_mut().zip(joints.iter()) {
        *dst = pose(src);
    }

    // grip_offset rotates the wrist frame into SteamVR's controller-grip frame,
    // right-multiplied so it acts in the wrist-local frame.
    let mut grip_pose = skeleton[WRIST];
    grip_pose.orientation *= grip_offset;
    let grip = DeviceMotion {
        pose: grip_pose,
        linear_velocity: vec3(&data.wristLinearVelocity),
        angular_velocity: vec3(&data.wristAngularVelocity),
    };

    Some((skeleton, grip))
}

pub type Hand = ([Pose; JOINT_COUNT], DeviceMotion);

/// # Safety
/// Requires `WVR_Init` and hand tracking started. Wave writes joints into
/// caller-owned buffers; `joints` must point at `jointCount` poses before the call.
pub unsafe fn sample(grip_offset: Quat) -> [Option<Hand>; 2] {
    let mut left_joints = [WVR_Pose::default(); JOINT_COUNT];
    let mut right_joints = [WVR_Pose::default(); JOINT_COUNT];

    let mut data: ffi::WVR_HandTrackingData = std::mem::zeroed();
    data.left.jointCount = JOINT_COUNT as u32;
    data.left.joints = left_joints.as_mut_ptr();
    data.right.jointCount = JOINT_COUNT as u32;
    data.right.joints = right_joints.as_mut_ptr();

    let result = ffi::WVR_GetHandTrackingData(
        ffi::WVR_HandTrackerType_Natural,
        ffi::WVR_HandModelType_WithoutController,
        ORIGIN,
        &mut data,
        std::ptr::null_mut(),
    );

    if result != ffi::WVR_Success {
        // The tracker can be stopped out from under the app (system hand tracking,
        // focus events). Restart it, throttled to about once a second.
        let n = FAIL_COUNT.fetch_add(1, Ordering::Relaxed);
        if n % 75 == 0 {
            log::warn!("hand tracking not running (err {result}); restarting");
            ffi::WVR_StartHandTracking(ffi::WVR_HandTrackerType_Natural);
        }
        return [None, None];
    }
    FAIL_COUNT.store(0, Ordering::Relaxed);

    // Hands mirror across the sagittal plane, so the left offset is the right one
    // mirrored across X (negate y,z). One set of values then fits both hands.
    let left_offset =
        Quat::from_xyzw(grip_offset.x, -grip_offset.y, -grip_offset.z, grip_offset.w);

    // Order is [left, right] to match ALVR's hand_skeletons indexing.
    [
        convert(&data.left, left_offset),
        convert(&data.right, grip_offset),
    ]
}
