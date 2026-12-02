use super::*;
use alvr_common::{glam::Vec3, HAND_LEFT_ID, HAND_RIGHT_ID, HEAD_ID};

fn stream_config(multimodal: bool) -> StreamConfigPacket {
    encode_stream_config(
        &SessionConfig::default(),
        &NegotiatedStreamingConfig {
            view_resolution: UVec2::new(1440, 1440),
            refresh_rate_hint: 75.0,
            game_audio_sample_rate: 48000,
            enable_foveated_encoding: true,
            use_multimodal_protocol: multimodal,
            use_full_range: true,
            encoding_gamma: 1.0,
            enable_hdr: false,
            wired: false,
        },
    )
    .unwrap()
}

#[test]
fn hand_protocol_capability_survives_legacy_envelope() {
    for multimodal in [false, true] {
        let caps = VideoStreamingCapabilities {
            default_view_resolution: UVec2::new(1440, 1440),
            supported_refresh_rates: vec![75.0],
            microphone_sample_rate: 48000,
            supports_foveated_encoding: true,
            encoder_high_profile: true,
            encoder_10_bits: false,
            encoder_av1: false,
            multimodal_protocol: multimodal,
            prefer_10bit: false,
            prefer_full_range: true,
            preferred_encoding_gamma: 1.0,
            prefer_hdr: false,
        };
        let encoded = encode_video_streaming_capabilities(&caps).unwrap();
        let bytes = bincode::serialize(&encoded).unwrap();
        let received = bincode::deserialize(&bytes).unwrap();
        let decoded = decode_video_streaming_capabilities(&received).unwrap();

        assert_eq!(decoded.multimodal_protocol, multimodal);
        assert_eq!(decoded.supported_refresh_rates, vec![75.0]);
    }
}

#[test]
fn hand_protocol_negotiation_round_trips() {
    for multimodal in [false, true] {
        let decoded = decode_stream_config(&stream_config(multimodal)).unwrap();
        assert_eq!(decoded.negotiated_config.use_multimodal_protocol, multimodal);
    }
}

#[test]
fn missing_hand_protocol_capability_keeps_legacy_compatibility() {
    let mut packet = stream_config(true);
    let mut negotiated: json::Value = json::from_str(&packet.negotiated).unwrap();
    negotiated.as_object_mut().unwrap().remove("use_multimodal_protocol");
    packet.negotiated = json::to_string(&negotiated).unwrap();

    assert!(!decode_stream_config(&packet).unwrap().negotiated_config.use_multimodal_protocol);
}

#[test]
fn skeleton_only_tracking_does_not_create_controller_motions() {
    let skeleton = std::array::from_fn(|i| Pose {
        position: Vec3::new(i as f32 * 0.01, 1.0, -0.5),
        ..Pose::default()
    });
    let packet = Tracking {
        target_timestamp: Duration::from_secs(1),
        device_motions: vec![(*HEAD_ID, DeviceMotion::default())],
        hand_skeletons: [Some(skeleton), Some(skeleton)],
        face_data: FaceData::default(),
    };
    let bytes = bincode::serialize(&packet).unwrap();
    let decoded: Tracking = bincode::deserialize(&bytes).unwrap();

    assert_eq!(decoded.device_motions.len(), 1);
    assert_eq!(decoded.device_motions[0].0, *HEAD_ID);
    assert!(decoded.device_motions.iter().all(|(id, _)| {
        *id != *HAND_LEFT_ID && *id != *HAND_RIGHT_ID
    }));
    for hand in decoded.hand_skeletons {
        let hand = hand.unwrap();
        for i in [0, 1, 5, 10, 15, 20, 25] {
            assert_eq!(hand[i].position, skeleton[i].position);
        }
    }
}