//! Video decode wiring. client_core owns the MediaCodec decoder; this just creates it
//! and hands it the NAL callback, then pulls decoded frames.

use std::{sync::Arc, time::Duration};

use alvr_client_core::{
    ClientCoreContext,
    video_decoder::{self, VideoDecoderConfig, VideoDecoderSource},
};
use alvr_session::CodecType;

pub struct StreamDecoder {
    source: VideoDecoderSource,
}

impl StreamDecoder {
    pub fn new(core: &Arc<ClientCoreContext>, codec: CodecType, config_nal: Vec<u8>) -> Self {
        let config = VideoDecoderConfig {
            codec,
            force_software_decoder: false,
            // More buffering than default; reduces drops on the XR1.
            max_buffering_frames: 2.0,
            buffering_history_weight: 0.90,
            options: Vec::new(),
            config_buffer: config_nal,
        };

        let (mut sink, source) = video_decoder::create_decoder(config, {
            let core = Arc::clone(core);
            move |maybe_timestamp| match maybe_timestamp {
                Ok(timestamp) => core.report_frame_decoded(timestamp),
                Err(e) => core.report_fatal_decoder_error(&e.to_string()),
            }
        });

        core.set_decoder_input_callback(Box::new(move |timestamp, buffer| {
            sink.push_nal(timestamp, buffer)
        }));

        Self { source }
    }

    // Returns (target timestamp, AHardwareBuffer).
    pub fn get_frame(&mut self) -> Option<(Duration, *mut std::ffi::c_void)> {
        self.source.get_frame()
    }
}
