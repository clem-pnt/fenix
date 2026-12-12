use phoenix_voice::audio::effects::Pcm;

pub const VOICE_LIST: &[&str] = &[
    "deafen",
    "undeafen",
    "mute",
    "unmute",
    "camera_on",
    "camera_off",
    "disconnect",
    "ptt_start",
    "ptt_stop",
    "user_join",
    "user_leave",
    "user_moved",
    "call_calling",
    "stream_started",
    "stream_ended",
    "stream_user_joined",
    "stream_user_left",
    "activity_launch",
    "activity_end",
    "activity_user_join",
    "activity_user_left",
    "reconnect",
];

macro_rules! cues {
    ($($name:literal),+ $(,)?) => {
        pub const TABLE: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!("../assets/sounds/", $name, ".wav")))),+
        ];
    };
}

cues!(
    "activity_end",
    "activity_launch",
    "activity_user_join",
    "activity_user_left",
    "call_calling",
    "call_ringing",
    "camera_off",
    "camera_on",
    "ddr-down",
    "ddr-left",
    "ddr-right",
    "ddr-up",
    "deafen",
    "disconnect",
    "ember_loop",
    "mention1",
    "message1",
    "message2",
    "message3",
    "mute",
    "ptt_start",
    "ptt_stop",
    "reconnect",
    "stream_ended",
    "stream_started",
    "stream_user_joined",
    "stream_user_left",
    "undeafen",
    "unmute",
    "user_join",
    "user_leave",
    "user_moved",
);

pub fn load(name: &str) -> Option<&'static [u8]> {
    TABLE
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, data)| *data)
}

pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    use symphonia::core::{
        audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
        io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
    };
    let mss = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        Default::default(),
    );
    let hint = Hint::new();
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?;
    let tid = track.id;
    let mut dec = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;
    let (mut samples, mut rate, mut channels) = (Vec::new(), 0u32, 0u16);
    while let Ok(pkt) = format.next_packet() {
        if pkt.track_id() != tid {
            continue;
        }
        match dec.decode(&pkt) {
            Ok(buf) => {
                let spec = *buf.spec();
                rate = spec.rate;
                channels = spec.channels.count() as u16;
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                samples.extend_from_slice(sb.samples());
            }
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    (rate > 0 && channels > 0 && !samples.is_empty()).then_some(Pcm {
        rate,
        channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_cues_decode() {
        for (name, data) in super::TABLE {
            assert!(super::decode(data).is_some(), "{name}");
        }
        for name in super::VOICE_LIST {
            assert!(super::load(name).is_some(), "{name}");
        }
    }
}
