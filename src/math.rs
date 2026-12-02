//! Conversions from Wave Native math types to ALVR/glam.
//! Both sides share a right-handed, -Z-forward, +Y-up convention; only storage differs.

use alvr_common::glam::{Mat3, Quat, Vec3};

use crate::ffi::{WVR_Matrix4f, WVR_Vector3f};

pub fn vec3(v: &WVR_Vector3f) -> Vec3 {
    Vec3::new(v.v[0], v.v[1], v.v[2])
}

// WVR_Matrix4f is m[row][col], translation in the last column (verified on-device).
// glam wants columns, so read column-wise out of the row-indexed storage.
pub fn mat4_to_pose(m: &WVR_Matrix4f) -> alvr_common::Pose {
    let m = &m.m;
    let rotation = Mat3::from_cols(
        Vec3::new(m[0][0], m[1][0], m[2][0]),
        Vec3::new(m[0][1], m[1][1], m[2][1]),
        Vec3::new(m[0][2], m[1][2], m[2][2]),
    );

    alvr_common::Pose {
        orientation: Quat::from_mat3(&rotation).normalize(),
        position: Vec3::new(m[0][3], m[1][3], m[2][3]),
    }
}
