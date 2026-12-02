//! ALVR client frontend for the HTC Vive Flow on the VIVE Wave Native SDK.
//! Wave replaces OpenXR here; alvr_client_core is reused unchanged.

mod eyes;
mod ffe;
mod ffi;
mod gl;
mod hands;
mod math;
mod pose;
mod render;
mod reproject;
mod stream;
mod tune;
mod video;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use alvr_client_core::{ClientCapabilities, ClientCoreContext, ClientCoreEvent};
use alvr_common::{
    HEAD_ID,
    glam::{Mat4, UVec2},
};
use alvr_packets::FaceData;

// Hand tracking flickers off for a few hundred ms even with the hand still in view.
// Hold the last skeleton this long so SteamVR doesn't drop the device on every blip.
// Kept short because a held pinch gesture stays pressed while held.
const HOLD_AFTER_LOSS: std::time::Duration = std::time::Duration::from_secs(1);

type Skeleton = [alvr_common::Pose; hands::JOINT_COUNT];

struct HeldHand(Mutex<Option<(Skeleton, std::time::Instant)>>);
impl HeldHand {
    const fn new() -> Self {
        HeldHand(Mutex::new(None))
    }
    fn store(&self, s: Skeleton) {
        if let Ok(mut g) = self.0.lock() {
            *g = Some((s, std::time::Instant::now()));
        }
    }
    fn held(&self) -> Option<Skeleton> {
        let g = self.0.lock().ok()?;
        let (s, t) = g.as_ref()?;
        (t.elapsed() < HOLD_AFTER_LOSS).then_some(*s)
    }
}
static HELD_HAND: [HeldHand; 2] = [HeldHand::new(), HeldHand::new()];
// Set by WaveActivity once the mic permission dialog (granted or denied) resolves.
static PERMISSIONS_GRANTED: AtomicBool = AtomicBool::new(false);

fn flow_capabilities() -> ClientCapabilities {
    // The XR1 decoder can't keep up with a heavy stream at the panel's 75 Hz; a lower
    // advertised rate trades fps for clean frames. Tunable: adb shell setprop debug.alvr.fps
    let fps = tune::read_prop("debug.alvr.fps", 75.0);
    ClientCapabilities {
        default_view_resolution: UVec2::new(1440, 1440),
        refresh_rates: vec![fps],
        foveated_encoding: true,
        encoder_high_profile: true,
        encoder_10_bits: false,
        encoder_av1: false,
        prefer_10bit: false,
        prefer_full_range: true,
        preferred_encoding_gamma: 1.0,
        prefer_hdr: false,
    }
}

/// # Safety
/// Requires the Wave runtime up and hand tracking started.
unsafe fn submit_tracking(
    core: &ClientCoreContext,
    poll_timestamp: std::time::Duration,
    grip_offset: alvr_common::glam::Quat,
    tuning: &tune::Tuning,
) -> Option<Mat4> {
    let mut device_motions = Vec::with_capacity(3);

    // Send the current pose, not a predicted one; the server predicts on its own and
    // predicting on both ends overshoots rotation.
    let head = pose::head_motion(0, tuning.head_vel_gain, tuning.head_vel_cutoff);
    if let Some(head) = head {
        device_motions.push((*HEAD_ID, head));
    }

    let mut hand_skeletons = [None, None];
    let hands = hands::sample(grip_offset);
    for (i, hand) in hands.iter().enumerate() {
        if let Some((skeleton, grip)) = hand {
            // Smooth wrist position only; orientation stays as tracked.
            let mut grip = *grip;
            let raw_pos = grip.pose.position;
            grip.pose.position = hands::smooth_position(
                i,
                raw_pos,
                tuning.hand_min_cutoff,
                tuning.hand_oe_beta,
            );

            // Shift the whole skeleton by the same delta; the server derives the hand pose
            // from it, and pinch distances are unaffected by a uniform shift.
            let delta = grip.pose.position - raw_pos;
            let mut skeleton = *skeleton;
            for joint in &mut skeleton {
                joint.position += delta;
            }
            hand_skeletons[i] = Some(skeleton);

            // Skeleton only, never a controller motion: the server runs pinch gesture
            // emulation only for hands without one, as the OpenXR client does.
            HELD_HAND[i].store(skeleton);
        } else {
            hand_skeletons[i] = HELD_HAND[i].held();
        }
    }

    core.send_tracking(poll_timestamp, device_motions, hand_skeletons, FaceData::default());

    head.map(|h| Mat4::from_rotation_translation(h.pose.orientation, h.pose.position))
}

unsafe extern "C" fn wave_main(
    _argc: std::os::raw::c_int,
    _argv: *mut *mut std::os::raw::c_char,
) -> std::os::raw::c_int {
    frontend_main();
    0
}

/// # Safety
/// Called by the JVM with valid `JNIEnv` + activity `jobject`.
#[no_mangle]
pub unsafe extern "C" fn Java_life_flow_alvr_WaveActivity_nativeInit(
    env: *mut jni::sys::JNIEnv,
    this: jni::sys::jobject,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("ALVR_WAVE"),
    );
    std::panic::set_hook(Box::new(|info| {
        log::error!("PANIC: {info}");
    }));

    // client_core reaches Android via ndk_context; ALVR's usual android_main is bypassed,
    // so the JavaVM and activity ref must be set here.
    let jenv = jni::JNIEnv::from_raw(env).unwrap();
    let vm = jenv.get_java_vm().unwrap();
    let global = jenv
        .new_global_ref(jni::objects::JObject::from_raw(this))
        .unwrap();
    ndk_context::initialize_android_context(
        vm.get_java_vm_pointer().cast(),
        global.as_raw().cast(),
    );
    std::mem::forget(global); // keep the activity ref alive

    log::info!("nativeInit: skeleton-only hand input revision 2; registering wave_main");
    ffi::WVR_RegisterMain(Some(wave_main));
}

/// # Safety
/// Called by the JVM once the mic permission request resolves.
#[no_mangle]
pub unsafe extern "C" fn Java_life_flow_alvr_WaveActivity_nativeOnPermissionsGranted(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    PERMISSIONS_GRANTED.store(true, Ordering::Release);
}

/// # Safety
/// Requires `ndk_context` to already hold the JavaVM + activity ref (set in `nativeInit`).
unsafe fn request_mic_permission() {
    let ctx = ndk_context::android_context();
    let vm = match jni::JavaVM::from_raw(ctx.vm().cast()) {
        Ok(vm) => vm,
        Err(e) => {
            log::error!("request_mic_permission: failed to get JavaVM: {e:?}");
            return;
        }
    };
    let mut env = match vm.attach_current_thread() {
        Ok(env) => env,
        Err(e) => {
            log::error!("request_mic_permission: failed to attach thread: {e:?}");
            return;
        }
    };
    let activity = jni::objects::JObject::from_raw(ctx.context().cast());
    if let Err(e) = env.call_method(activity, "requestMicPermission", "()V", &[]) {
        log::error!("request_mic_permission: JNI call failed: {e:?}");
    }
}

fn frontend_main() {
    unsafe {
        let err = ffi::WVR_Init(ffi::WVR_AppType_VRContent);
        if err != ffi::WVR_InitError_None {
            log::error!("WVR_Init failed: {err}");
            return;
        }
        log::info!("WVR_Init OK");

        // Only now does WVROverlayService have a VR context to draw the dialog into;
        // triggering this from Java's onCreate instead races WVR_Init on Wave's own thread.
        request_mic_permission();

        ffi::WVR_StartHandTracking(ffi::WVR_HandTrackerType_Natural);

        // Must be set after WVR_Init and before WVR_RenderInit. Wave's default overfill
        // crops during ATW, which magnifies the video; at 1.0 the video fills the eye 1:1.
        // Per-frame reprojection below supplies the timewarp the margin was for.
        ffi::WVR_SetOverfillRatio(1.0, 1.0);

        let renderer = match render::Renderer::new() {
            Some(r) => r,
            None => {
                ffi::WVR_Quit();
                return;
            }
        };
        let mut video_renderer = video::VideoRenderer::new();
        if video_renderer.is_none() {
            log::error!("VideoRenderer init failed; will show placeholder only");
        }

        // Keep submitting frames while waiting; Wave's watchdog kills apps that stop,
        // and WVROverlayService needs a live VR frame to draw the permission dialog into.
        if !PERMISSIONS_GRANTED.load(Ordering::Acquire) {
            log::info!("waiting for mic permission before starting connection");
            while !PERMISSIONS_GRANTED.load(Ordering::Acquire) {
                let mut pairs: [ffi::WVR_DevicePosePair; 16] = std::mem::zeroed();
                ffi::WVR_GetSyncPose(pose::ORIGIN, pairs.as_mut_ptr(), pairs.len() as u32);
                renderer.submit_frame(&pairs[0].pose as *const ffi::WVR_PoseState, None, None);
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            log::info!("permission request resolved, starting connection");
        }

        let core = Arc::new(ClientCoreContext::new(flow_capabilities()));
        core.resume();
        log::info!("entering frame loop");

        let flow_fov = eyes::flow_view_params();
        let eye_consts = reproject::eye_constants([flow_fov[0].fov, flow_fov[1].fov]);

        let mut decoder: Option<stream::StreamDecoder> = None;
        // View params the server rendered the current frame for. These size the
        // reprojection quad; the server's FOV differs from the raw Flow FOV.
        let mut current_input_views: Option<[alvr_common::ViewParams; 2]> = None;

        let start = std::time::Instant::now();
        let mut frame: u64 = 0;
        let mut decoded: u64 = 0;
        let mut tuning = tune::Tuning::read();
        loop {
            if frame % 75 == 0 {
                tuning = tune::Tuning::read();
            }
            while let Some(event) = core.poll_event() {
                match event {
                    ClientCoreEvent::StreamingStarted(config) => {
                        let res = config.negotiated_config.view_resolution;
                        log::info!(
                            "streaming started: negotiated view_resolution {}x{}  refresh={}Hz  FFE={}  full_range={}  gamma={}",
                            res.x, res.y,
                            config.negotiated_config.refresh_rate_hint,
                            config.negotiated_config.enable_foveated_encoding,
                            config.negotiated_config.use_full_range,
                            config.negotiated_config.encoding_gamma,
                        );
                        let vp = eyes::flow_view_params();
                        log::info!(
                            "eye fov L: l={:.3} r={:.3} u={:.3} d={:.3}  ipd={:.3}",
                            vp[0].fov.left, vp[0].fov.right, vp[0].fov.up, vp[0].fov.down,
                            (vp[0].pose.position - vp[1].pose.position).length(),
                        );
                        core.send_view_params(vp);

                        if let Some(controllers) = config.settings.headset.controllers.as_option() {
                            log::info!(
                                "hand settings: tracked={}, skeleton={}, steamvr_input_2_0={}, gestures={}, only_touch={}",
                                controllers.tracked,
                                controllers.hand_skeleton.enabled(),
                                controllers.hand_skeleton.as_option().is_some_and(|s| s.steamvr_input_2_0),
                                controllers.hand_tracking_interaction.enabled(),
                                controllers.hand_tracking_interaction.as_option().is_some_and(|g| g.only_touch),
                            );
                        }

                        let ffe = config
                            .negotiated_config
                            .enable_foveated_encoding
                            .then(|| config.settings.video.foveated_encoding.as_option().cloned())
                            .flatten()
                            .map(|cfg| {
                                ffe::constants(config.negotiated_config.view_resolution, &cfg)
                            });
                        if let Some(vr) = &mut video_renderer {
                            vr.set_ffe(ffe);
                            vr.set_full_range(config.negotiated_config.use_full_range);
                        }
                    }
                    ClientCoreEvent::StreamingStopped => {
                        log::info!("streaming stopped");
                        decoder = None;
                    }
                    ClientCoreEvent::DecoderConfig { codec, config_nal } => {
                        // Repeats are ignored until reconnection, per client_core docs.
                        if decoder.is_none() {
                            log::info!("creating decoder: {codec:?}");
                            decoder = Some(stream::StreamDecoder::new(&core, codec, config_nal));
                        }
                    }
                    _ => {}
                }
            }

            // Same origin as tracking so the poses share a frame.
            let mut pairs: [ffi::WVR_DevicePosePair; 16] = std::mem::zeroed();
            ffi::WVR_GetSyncPose(pose::ORIGIN, pairs.as_mut_ptr(), pairs.len() as u32);
            let hmd_pose = &pairs[0].pose as *const ffi::WVR_PoseState;
            // The synced pose is predicted to photon time; using it as the reprojection
            // output is what removes head-rotation lag.
            let synced_head = if pairs[0].pose.isValidPose {
                Some(reproject::wvr_mat_to_glam(&pairs[0].pose.poseMatrix))
            } else {
                None
            };

            // Resend periodically; sending only at StreamingStarted can be too late and
            // the driver latches a default FOV, which shows up as zoom.
            if frame % 75 == 0 {
                core.send_view_params(eyes::flow_view_params());
            }

            let now = start.elapsed();
            let g = tuning.grip_deg;
            let grip_offset = alvr_common::glam::Quat::from_euler(
                alvr_common::glam::EulerRot::XYZ,
                g[0].to_radians(),
                g[1].to_radians(),
                g[2].to_radians(),
            );
            let tracked_head = submit_tracking(&core, now, grip_offset, &tuning);
            let output_head = synced_head.or(tracked_head);

            let mut submit_ts = None;
            if let Some(dec) = &mut decoder {
                if let Some((timestamp, buffer)) = dec.get_frame() {
                    let iv = core.report_compositor_start(timestamp);
                    current_input_views = Some(iv);
                    if let Some(vr) = &mut video_renderer {
                        vr.update_frame(buffer);
                    }
                    submit_ts = Some(timestamp);
                    decoded += 1;
                    if decoded % 300 == 0 {
                        log::info!("decoded {decoded} frames");
                    }
                }
            }

            // Reproject the retained frame every display frame, including between decodes.
            let transforms = match (
                video_renderer.as_ref().map(|v| v.has_frame()).unwrap_or(false),
                current_input_views,
                output_head,
            ) {
                (true, Some(input), Some(out)) => {
                    if frame % 150 == 0 {
                        let in_rot = input[0].pose.orientation;
                        let out_rot = out.to_scale_rotation_translation().1;
                        let deg = in_rot.angle_between(out_rot).to_degrees();
                        log::info!("timewarp delta {deg:.1} deg");
                    }
                    let out_poses = reproject::output_view_params(&eye_consts, out);
                    Some([
                        reproject::eye_transform(
                            &input[0],
                            out_poses[0],
                            reproject::output_fov(&eye_consts, 0),
                            0,
                            tuning.cvg,
                            tuning.zoom,
                        ),
                        reproject::eye_transform(
                            &input[1],
                            out_poses[1],
                            reproject::output_fov(&eye_consts, 1),
                            1,
                            tuning.cvg,
                            tuning.zoom,
                        ),
                    ])
                }
                _ => None,
            };

            renderer.submit_frame(hmd_pose, video_renderer.as_ref(), transforms.as_ref());

            if let Some(timestamp) = submit_ts {
                core.report_submit(timestamp, std::time::Duration::ZERO);
            }
            frame += 1;
        }
    }
}
