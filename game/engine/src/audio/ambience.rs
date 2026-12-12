//! Rain in the open and under shelter, plus one shared water wheel.
//! Each mono loop is synthesised on first audible use only.

pub(super) const RATE: u32 = 16_000;

fn rain(roof: bool) -> Vec<f32> {
    // Unequal periods keep the two textures from marching together
    // when one player is under the eaves and another is outside.
    let len = if roof { 99_200 } else { 84_800 };
    let seam = 1_600;
    let mut pcm = Vec::with_capacity(len + seam);
    let mut seed = if roof { 0x1764_8139_u32 } else { 0x7253_5543 };
    let mut unit = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    // Two low passes form a band of diffuse rain. Under the roof lose
    // the bright spray, leaving a softer tap with a longer wooden ring.
    let (fast, slow, wash, decay, density) = if roof {
        (0.14, 0.04, 0.023, 0.995, 13.0)
    } else {
        (0.61, 0.09, 0.033, 0.989, 37.0)
    };
    let (mut bright, mut low) = (0.0, 0.0);
    let (mut tap, mut velocity) = (0.0, 0.0);
    let (mut cosine, mut sine) = (1.0, 0.0);
    for _ in 0..len + seam {
        let white = unit() * 2.0 - 1.0;
        bright += fast * (white - bright);
        low += slow * (white - low);
        if unit() < density / RATE as f32 {
            let hz = if roof {
                270.0 + unit() * 380.0
            } else {
                810.0 + unit() * 1_750.0
            };
            (sine, cosine) = (std::f32::consts::TAU * hz / RATE as f32).sin_cos();
            velocity += (0.3 + unit() * 0.7) * if roof { 0.016 } else { 0.026 };
        }
        // A damped oscillator. The random impulse changes velocity, so
        // a second drop during the first one's decay makes no click.
        (tap, velocity) = (
            decay * (cosine * tap + sine * velocity),
            decay * (cosine * velocity - sine * tap),
        );
        pcm.push((bright - low) * wash + tap);
    }
    // Equal-power overlap. The sample immediately after the end becomes
    // the first sample of the loop, with no silence at the join.
    for i in 0..seam {
        let t = i as f32 / seam as f32;
        pcm[i] = pcm[len + i] * (1.0 - t).sqrt() + pcm[i] * t.sqrt();
    }
    pcm.truncate(len);
    pcm
}

#[derive(Default)]
pub(super) struct Player {
    tracks: [Track; 3],
}

#[derive(Default)]
struct Track {
    clip: Option<backend::Clip>,
    voice: Option<backend::Voice>,
    level: f32,
    failed: bool,
}

impl Player {
    pub(super) fn set(&mut self, output: Option<backend::Output<'_>>, levels: [f32; 3]) {
        for (i, (track, level)) in self.tracks.iter_mut().zip(levels).enumerate() {
            let Some(output) = output.filter(|_| level.is_finite() && level > 0.0) else {
                track.voice = None;
                continue;
            };
            if let Some(voice) = &track.voice {
                if track.level != level {
                    voice.volume(level);
                }
            } else if !track.failed {
                if track.clip.is_none() {
                    let samples = match i {
                        0 => rain(false),
                        1 => rain(true),
                        _ => super::wheel::render(),
                    };
                    track.clip = backend::clip(output, samples);
                }
                track.voice = track
                    .clip
                    .as_ref()
                    .and_then(|clip| backend::start(output, clip, level));
                // A failed output must never make the render thread
                // synthesise or allocate sources again every frame.
                track.failed = track.voice.is_none();
            }
            track.level = level;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use rodio::Source;

    pub(super) type Output<'a> = &'a rodio::OutputStreamHandle;
    pub(super) type Clip = rodio::source::Repeat<rodio::buffer::SamplesBuffer<f32>>;
    pub(super) struct Voice(rodio::Sink);

    pub(super) fn clip(_: Output<'_>, pcm: Vec<f32>) -> Option<Clip> {
        Some(rodio::buffer::SamplesBuffer::new(1, super::RATE, pcm).repeat_infinite())
    }

    pub(super) fn start(output: Output<'_>, clip: &Clip, level: f32) -> Option<Voice> {
        // Repeat shares its buffered samples. Dropping the sink stops it.
        let sink = rodio::Sink::try_new(output).ok()?;
        sink.set_volume(level);
        sink.append(clip.clone());
        Some(Voice(sink))
    }

    impl Voice {
        pub(super) fn volume(&self, level: f32) {
            self.0.set_volume(level);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    pub(super) type Output<'a> = (&'a web_sys::AudioContext, &'a web_sys::GainNode);
    pub(super) type Clip = web_sys::AudioBuffer;
    pub(super) struct Voice {
        source: web_sys::AudioBufferSourceNode,
        gain: web_sys::GainNode,
    }

    pub(super) fn clip((ctx, _): Output<'_>, pcm: Vec<f32>) -> Option<Clip> {
        let buffer = ctx
            .create_buffer(1, pcm.len() as u32, super::RATE as f32)
            .ok()?;
        buffer.copy_to_channel(&pcm, 0).ok()?;
        Some(buffer)
    }

    pub(super) fn start((ctx, master): Output<'_>, clip: &Clip, level: f32) -> Option<Voice> {
        let source = ctx.create_buffer_source().ok()?;
        let gain = ctx.create_gain().ok()?;
        source.set_buffer(Some(clip));
        source.set_loop(true);
        gain.gain().set_value(level);
        let voice = Voice { source, gain };
        voice.source.connect_with_audio_node(&voice.gain).ok()?;
        voice.gain.connect_with_audio_node(master).ok()?;
        voice.source.start().ok()?;
        Some(voice)
    }

    impl Voice {
        pub(super) fn volume(&self, level: f32) {
            self.gain.gain().set_value(level);
        }
    }

    impl Drop for Voice {
        fn drop(&mut self) {
            let scheduled: &web_sys::AudioScheduledSourceNode = &self.source;
            let _ = scheduled.stop();
            let _ = self.source.disconnect();
            let _ = self.gain.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(roof: bool) -> (f32, f32) {
        let pcm = rain(roof);
        assert_eq!(pcm, rain(roof), "the rain texture must be repeatable");
        assert!(pcm.len() < RATE as usize * 7);
        assert!(pcm.iter().all(|x| x.is_finite() && x.abs() < 0.06));
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt();
        // First differences give a simple measure of high-frequency
        // content. The loop boundary must be an ordinary step too.
        let diff = (pcm
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).powi(2))
            .sum::<f32>()
            / (pcm.len() - 1) as f32)
            .sqrt();
        assert!((pcm[0] - pcm[pcm.len() - 1]).abs() < diff * 3.0);
        (rms, diff / rms)
    }

    #[test]
    fn the_porch_is_quieter_and_loses_the_bright_spray() {
        let (outdoors, spray) = levels(false);
        let (sheltered, patter) = levels(true);
        assert!((0.008..0.018).contains(&outdoors));
        assert!((0.002..0.006).contains(&sheltered));
        assert!(sheltered < outdoors * 0.5);
        assert!(patter < spray * 0.6);
    }

    #[test]
    fn no_output_never_synthesises_or_latches_a_failure() {
        let mut player = Player::default();
        for levels in [[1.0, 0.0, 0.0], [0.5, 0.5, 0.7], [0.0, 1.0, 0.0], [0.0; 3]] {
            player.set(None, levels);
        }
        for track in player.tracks {
            assert!(track.clip.is_none() && track.voice.is_none() && !track.failed);
        }
    }
}
