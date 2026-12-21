//! One background decoder per live output. Cache immutable PCM once per
//! recording in the selected catalogue. No disk or decoder work on a frame.
use super::{Mix, catalogue::recording};
use rodio::{OutputStreamHandle, Sink, Source};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    sync::{Arc, mpsc},
    time::Duration,
};

type Name = &'static str;
type Clip = Arc<[i16]>;

fn decode(name: &str, ultra: bool) -> Option<Clip> {
    let decoder = rodio::Decoder::new_vorbis(Cursor::new(recording(name, ultra)?)).ok()?;
    if decoder.sample_rate() != 44100 || decoder.channels() != if stereo(name) { 2 } else { 1 } {
        return None;
    }
    let mut samples: Vec<i16> = decoder.collect();
    // Lewton can include the last padded packet. Never loop that padding.
    let frames = match name {
        "wind" | "surf" | "submerged" | "embers" => 6 * 44100,
        "lobby" => 20 * 44100,
        "forest" | "rain" | "stream" | "cave" => 12 * 44100,
        _ => 0,
    };
    if frames > 0 {
        samples.truncate(2 * frames);
    }
    (!samples.is_empty()).then(|| samples.into())
}

fn stereo(name: &str) -> bool {
    matches!(
        name,
        "wind"
            | "surf"
            | "submerged"
            | "embers"
            | "lobby"
            | "woodland"
            | "trials"
            | "cave_music"
            | "forest"
            | "rain"
            | "stream"
            | "cave"
    )
}

struct Playback {
    clip: Clip,
    cursor: usize,
    looping: bool,
    stereo: bool,
    pan: [f32; 2],
    echo: bool,
}
impl Iterator for Playback {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let index = if self.stereo {
            self.cursor
        } else {
            self.cursor / 2
        };
        if index >= self.clip.len() + if self.echo { 8048 } else { 0 } {
            if !self.looping {
                return None;
            }
            self.cursor = 0;
        }
        let value = if self.echo {
            // Different early reflections at either ear. A two-tap low pass
            // takes the edge off the second reflection without a delay buffer.
            let delay = 4380 + (self.cursor % 2) * 520;
            let sample = |offset: usize| {
                index
                    .checked_sub(offset)
                    .and_then(|i| self.clip.get(i))
                    .copied()
                    .unwrap_or(0) as f32
            };
            (sample(0) + sample(delay) * 0.13 + (sample(8046) + sample(8047)) * 0.034) / 32768.
        } else {
            self.clip[if self.looping && index >= self.clip.len() {
                0
            } else {
                index
            }] as f32
                / 32768.
        };
        let gain = self.pan[self.cursor % 2];
        self.cursor += 1;
        Some(value * gain)
    }
}
impl Source for Playback {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        44100
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

struct Bank {
    request: mpsc::SyncSender<Name>,
    ready: mpsc::Receiver<(Name, Option<Clip>)>,
    asked: HashSet<Name>,
    pcm: HashMap<Name, Clip>,
}
impl Bank {
    fn new(ultra: bool) -> Option<Self> {
        let (request, jobs) = mpsc::sync_channel(64);
        let (results, ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("sound-decoder".into())
            .spawn(move || {
                while let Ok(name) = jobs.recv() {
                    if results.send((name, decode(name, ultra))).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            request,
            ready,
            asked: Default::default(),
            pcm: Default::default(),
        })
    }
    fn clip(&mut self, name: Name) -> Option<Clip> {
        while let Ok((key, result)) = self.ready.try_recv() {
            if let Some(pcm) = result {
                self.pcm.insert(key, pcm);
            }
        }
        if !self.asked.contains(name) && self.request.try_send(name).is_ok() {
            self.asked.insert(name);
        }
        self.pcm.get(name).cloned()
    }
}

struct Voice {
    sink: Sink,
    level: f32,
    ambient: bool,
}
#[derive(Default)]
pub(super) struct Pack {
    bank: Option<Bank>,
    beds: HashMap<Name, Sink>,
    shots: Vec<Voice>,
    quality: u8,
    #[cfg(test)]
    capture: Option<Capture>,
}
impl Pack {
    pub(super) fn configure(&mut self, mix: Mix) {
        if mix.quality != self.quality {
            *self = Self {
                quality: mix.quality,
                ..Self::default()
            };
            if mix.quality > 0 {
                self.bank = Bank::new(mix.quality == 2);
                if let Some(bank) = &mut self.bank {
                    for &name in super::catalogue::SHORT {
                        bank.clip(name);
                    }
                }
            }
        }
        if mix.master == 0. {
            self.silence();
            return;
        }
        self.shots.retain(|v| !v.sink.empty());
        for v in &self.shots {
            v.sink.set_volume(
                v.level * mix.master * if v.ambient { mix.ambience } else { mix.effects },
            );
        }
    }
    pub(super) fn silence(&mut self) {
        self.beds.clear();
        self.shots.clear();
    }
    pub(super) fn procedural(
        &mut self,
        handle: &OutputStreamHandle,
        source: rodio::buffer::SamplesBuffer<f32>,
        gain: f32,
        level: f32,
        sound: super::Sound,
    ) {
        self.shots.retain(|v| !v.sink.empty());
        if self.shots.len()
            >= if matches!(sound, super::Sound::Thunder | super::Sound::GenesisBlock) {
                20
            } else {
                17
            }
        {
            return;
        }
        if let Ok(sink) = Sink::try_new(handle) {
            sink.set_volume(gain);
            sink.append(source);
            self.shots.push(Voice {
                sink,
                level,
                ambient: matches!(
                    sound,
                    super::Sound::Insects
                        | super::Sound::Birdsong
                        | super::Sound::BirdsongWhistle
                        | super::Sound::BirdsongTrill
                ),
            });
        }
    }
    pub(super) fn available(&self) -> bool {
        self.bank.is_some()
    }

    fn shot_sink(&mut self, handle: Option<&OutputStreamHandle>) -> Option<Sink> {
        #[cfg(test)]
        if let Some(capture) = &mut self.capture {
            let (sink, output) = Sink::new_idle();
            capture.outputs.push(output);
            return Some(sink);
        }
        Sink::try_new(handle?).ok()
    }

    pub(super) fn play(
        &mut self,
        handle: Option<&OutputStreamHandle>,
        mix: Mix,
        name: Name,
        level: f32,
        pan: f32,
        rate: f32,
    ) -> bool {
        let Some(bank) = self.bank.as_mut() else {
            return false;
        };
        let Some(clip) = bank.clip(name) else {
            return false;
        };
        self.shots.retain(|v| !v.sink.empty());
        // Leave headroom for warnings and the end of a Trial.
        let priority = matches!(name, "hurt" | "win" | "fail" | "find" | "checkpoint");
        if self.shots.len() >= if priority { 20 } else { 17 } {
            return true;
        }
        let Some(sink) = self.shot_sink(handle) else {
            return false;
        };
        let ambient = super::mix::is_animal(name);
        let level = level / (1. + self.shots.len() as f32 * 0.44).sqrt();
        sink.set_volume(level * mix.master * if ambient { mix.ambience } else { mix.effects });
        sink.set_speed(rate);
        sink.append(Playback {
            clip,
            cursor: 0,
            looping: false,
            stereo: false,
            echo: !ambient && self.beds.contains_key("cave") && !matches!(name, "ui" | "confirm"),
            pan: [(1. - pan.max(0.)).sqrt(), (1. + pan.min(0.)).sqrt()],
        });
        self.shots.push(Voice {
            sink,
            level,
            ambient,
        });
        true
    }
    pub(super) fn bed(&mut self, handle: &OutputStreamHandle, name: Name, gain: f32) -> bool {
        if gain <= 0.0 {
            self.beds.remove(name);
            return false;
        }
        if let Some(sink) = self.beds.get(name) {
            sink.set_volume(gain);
            return true;
        }
        let Some(clip) = self.bank.as_mut().and_then(|b| b.clip(name)) else {
            return false;
        };
        let Ok(sink) = Sink::try_new(handle) else {
            return false;
        };
        sink.set_volume(gain);
        sink.append(Playback {
            clip,
            cursor: 0,
            stereo: true,
            echo: false,
            looping: !matches!(name, "woodland" | "trials" | "cave_music"),
            pan: [1.; 2],
        });
        self.beds.insert(name, sink);
        true
    }
}

/// The test controls when a requested clip becomes ready and reads the
/// actual stereo mix through rodio, with neither a device nor a worker race.
#[cfg(test)]
struct Capture {
    jobs: mpsc::Receiver<Name>,
    results: mpsc::Sender<(Name, Option<Clip>)>,
    outputs: Vec<rodio::queue::SourcesQueueOutput<f32>>,
}

#[cfg(test)]
impl super::AudioEngine {
    pub(crate) fn test_cold_output(&mut self) {
        assert!(self.stream_handle.is_none());
        let (request, jobs) = mpsc::sync_channel(1);
        let (results, ready) = mpsc::channel();
        let pack = self.pack.get_mut();
        pack.bank = Some(Bank {
            request,
            ready,
            asked: Default::default(),
            pcm: Default::default(),
        });
        pack.capture = Some(Capture {
            jobs,
            results,
            outputs: Vec::new(),
        });
    }

    pub(crate) fn test_decode_next(&mut self, expected: Name) {
        let capture = self.pack.get_mut().capture.as_mut().unwrap();
        let name = capture.jobs.try_recv().unwrap();
        assert_eq!(name, expected);
        capture.results.send((name, decode(name, false))).unwrap();
    }

    pub(crate) fn test_take_shots(&mut self) -> Vec<Vec<f32>> {
        let capture = self.pack.get_mut().capture.as_mut().unwrap();
        capture
            .outputs
            .drain(..)
            .map(|out| out.take(88200).collect())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_decodes_within_pcm_budget() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tools/sites/game/static/audio/v1/manifest.json"
        ))
        .unwrap();
        for (quality, ultra) in [("standard", false), ("ultra", true)] {
            let mut bytes = 0;
            for name in manifest[quality].as_object().unwrap().keys() {
                let clip = decode(name, ultra).unwrap_or_else(|| panic!("failed decoding {name}"));
                assert!(clip.iter().any(|&s| s != 0));
                bytes += clip.len() * 2;
            }
            assert!(bytes < 40 * 1024 * 1024, "{bytes}");
        }
    }
    #[test]
    fn mono_output_and_loop_boundary_are_frame_aligned() {
        let mut s = Playback {
            clip: vec![1024, -2048].into(),
            cursor: 0,
            looping: true,
            stereo: false,
            echo: false,
            pan: [0., 1.],
        };
        assert_eq!(
            s.by_ref().take(6).collect::<Vec<_>>(),
            [0., 0.03125, 0., -0.0625, 0., 0.03125]
        );
    }
}
