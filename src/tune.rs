//! Debug knobs read from Android system properties, so tuning doesn't need a rebuild.
//! Re-read about once a second in the frame loop.
//!
//!   adb shell setprop debug.alvr.cvg   0.05   # per-eye inward horizontal shift (NDC)
//!   adb shell setprop debug.alvr.zoom  1.0    # uniform scale
//!   adb shell setprop debug.alvr.gx/.gy/.gz   # grip offset, degrees
//!   adb shell setprop debug.alvr.hc/.hb       # wrist One Euro: min cutoff Hz, speed coeff
//!   adb shell setprop debug.alvr.hvg/.hvc     # head velocity gain, low-pass Hz

use std::ffi::{CString, c_char};

extern "C" {
    fn __system_property_get(name: *const c_char, value: *mut c_char) -> i32;
}

pub fn read_prop(name: &str, default: f32) -> f32 {
    let cname = match CString::new(name) {
        Ok(c) => c,
        Err(_) => return default,
    };
    let mut buf = [0i8; 92]; // PROP_VALUE_MAX
    let len = unsafe { __system_property_get(cname.as_ptr(), buf.as_mut_ptr() as *mut c_char) };
    if len <= 0 {
        return default;
    }
    let s = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr() as *const c_char) };
    s.to_str().ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

#[derive(Clone, Copy)]
pub struct Tuning {
    pub cvg: f32,
    pub zoom: f32,
    // Wrist-local rotation (degrees) mapping Wave's wrist pose to SteamVR's grip pose.
    pub grip_deg: [f32; 3],
    pub hand_min_cutoff: f32,
    pub hand_oe_beta: f32,
    // Head velocity conditioning; raw Flow velocity is too noisy for the server's
    // extrapolation. Gain scales it, cutoff low-passes it.
    pub head_vel_gain: f32,
    pub head_vel_cutoff: f32,
}

impl Tuning {
    pub fn read() -> Self {
        Tuning {
            cvg: read_prop("debug.alvr.cvg", 0.0),
            zoom: read_prop("debug.alvr.zoom", 1.0),
            // Dialed in on-device; right hand, left is mirrored in hands.rs.
            grip_deg: [
                read_prop("debug.alvr.gx", 5.0),
                read_prop("debug.alvr.gy", 50.0),
                read_prop("debug.alvr.gz", 90.0),
            ],
            hand_min_cutoff: read_prop("debug.alvr.hc", 2.0),
            hand_oe_beta: read_prop("debug.alvr.hb", 0.5),
            head_vel_gain: read_prop("debug.alvr.hvg", 0.5),
            head_vel_cutoff: read_prop("debug.alvr.hvc", 4.0),
        }
    }
}
