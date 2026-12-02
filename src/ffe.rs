//! Foveated-encoding de-warp constants, ported 1:1 from ALVR's
//! foveated_encoding_shader_constants (graphics/src/stream.rs + stream.wgsl ENABLE_FFE).
//! The fragment shader uses these to map display uv back to encoded-texture uv.

use alvr_common::glam::{UVec2, Vec2};
use alvr_session::FoveatedEncodingConfig;

#[derive(Clone, Copy)]
pub struct FfeConstants {
    pub view_size_ratio: Vec2,
    pub edge_ratio: Vec2,
    pub c1: Vec2,
    pub c2: Vec2,
    pub lo_bound: Vec2,
    pub hi_bound: Vec2,
    pub a_left: Vec2,
    pub b_left: Vec2,
    pub a_right: Vec2,
    pub b_right: Vec2,
    pub c_right: Vec2,
}

pub fn constants(expanded_view_resolution: UVec2, config: &FoveatedEncodingConfig) -> FfeConstants {
    let view_resolution = expanded_view_resolution.as_vec2();

    let center_size = Vec2::new(config.center_size_x, config.center_size_y);
    let center_shift = Vec2::new(config.center_shift_x, config.center_shift_y);
    let edge_ratio = Vec2::new(config.edge_ratio_x, config.edge_ratio_y);

    let edge_size = view_resolution - center_size * view_resolution;
    let center_size_aligned =
        1. - (edge_size / (edge_ratio * 2.)).ceil() * (edge_ratio * 2.) / view_resolution;

    let edge_size_aligned = view_resolution - center_size_aligned * view_resolution;
    let center_shift_aligned = (center_shift * edge_size_aligned / (edge_ratio * 2.)).ceil()
        * (edge_ratio * 2.)
        / edge_size_aligned;

    let c0 = (1. - center_size_aligned) * 0.5;
    let c1 = (edge_ratio - 1.) * c0 * (center_shift_aligned + 1.) / edge_ratio;
    let c2 = (edge_ratio - 1.) * center_size_aligned + 1.;

    let lo_bound = c0 * (center_shift_aligned + 1.);
    let hi_bound = c0 * (center_shift_aligned - 1.) + 1.;
    let lo_bound_c = c0 * (center_shift_aligned + 1.) / c2;
    let hi_bound_c = c0 * (center_shift_aligned - 1.) / c2 + 1.;

    let a_left = c2 * (1. - edge_ratio) / (edge_ratio * lo_bound_c);
    let b_left = (c1 + c2 * lo_bound_c) / lo_bound_c;

    let a_right = c2 * (edge_ratio - 1.) / (edge_ratio * (1. - hi_bound_c));
    let b_right = (c2 - edge_ratio * c1 - 2. * edge_ratio * c2
        + c2 * edge_ratio * (1. - hi_bound_c)
        + edge_ratio)
        / (edge_ratio * (1. - hi_bound_c));
    let c_right = (c2 * edge_ratio - c2) * (c1 - hi_bound_c + c2 * hi_bound_c)
        / (edge_ratio * (1. - hi_bound_c) * (1. - hi_bound_c));

    // The encoded texture's usable region ratio (aligned to 32px on the server).
    let foveation_scale = center_size_aligned + (1. - center_size_aligned) / edge_ratio;
    let optimized_view_resolution = foveation_scale * view_resolution;
    let optimized_view_resolution_aligned = optimized_view_resolution.map(|v| (v / 32.).ceil() * 32.);
    let view_ratio_aligned = optimized_view_resolution / optimized_view_resolution_aligned;

    FfeConstants {
        view_size_ratio: view_ratio_aligned,
        edge_ratio,
        c1,
        c2,
        lo_bound,
        hi_bound,
        a_left,
        b_left,
        a_right,
        b_right,
        c_right,
    }
}
