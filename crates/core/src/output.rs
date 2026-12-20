//! How far the sound lags the decoder. librespot reports the position it has
//! decoded to, and the audio backend holds a queue of samples ahead of the
//! speakers, so after a track change or a seek the reported position runs
//! early by whatever is queued. This wraps the backend and measures it.

use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::{NUM_CHANNELS, SAMPLE_RATE};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// A queue longer than this is a measuring error, not a buffer.
const MAX_QUEUED: Duration = Duration::from_secs(3);

/// The queued audio in milliseconds, readable from anywhere.
#[derive(Clone, Default)]
pub struct Queued(Arc<AtomicU32>);

impl Queued {
    pub fn ms(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, queued: Duration) {
        self.0
            .store(queued.min(MAX_QUEUED).as_millis() as u32, Ordering::Relaxed);
    }
}

/// Audio handed to the backend against the time it has had to play it.
#[derive(Default)]
struct Meter {
    since: Option<Instant>,
    written: Duration,
}

impl Meter {
    /// Records `length` of audio just accepted and returns what is still queued.
    fn wrote(&mut self, length: Duration, now: Instant) -> Duration {
        let since = *self.since.get_or_insert(now);
        let played = now.saturating_duration_since(since);
        self.written += length;
        // The queue ran dry at some point: count from here again.
        if played > self.written {
            self.since = Some(now);
            self.written = length;
            return length;
        }
        self.written - played
    }
}

pub struct Metered {
    sink: Box<dyn Sink>,
    meter: Meter,
    queued: Queued,
}

impl Metered {
    pub fn new(sink: Box<dyn Sink>, queued: Queued) -> Self {
        Self {
            sink,
            meter: Meter::default(),
            queued,
        }
    }
}

impl Sink for Metered {
    fn start(&mut self) -> SinkResult<()> {
        self.sink.start()
    }

    fn stop(&mut self) -> SinkResult<()> {
        // The backend plays out its queue before stopping.
        let stopped = self.sink.stop();
        self.meter = Meter::default();
        self.queued.set(Duration::ZERO);
        stopped
    }

    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        let frames = packet
            .samples()
            .map_or(0, |s| s.len() / NUM_CHANNELS as usize);
        // Returns once the backend has room, so the queue is at its fullest.
        self.sink.write(packet, converter)?;
        let length = Duration::from_secs_f64(frames as f64 / SAMPLE_RATE as f64);
        self.queued.set(self.meter.wrote(length, Instant::now()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACKET: Duration = Duration::from_millis(100);

    #[test]
    fn what_is_queued_is_what_was_written_less_what_had_time_to_play() {
        let mut meter = Meter::default();
        let start = Instant::now();
        for i in 0..5 {
            assert_eq!(meter.wrote(PACKET, start), PACKET * (i + 1));
        }
        assert_eq!(meter.wrote(PACKET, start + PACKET * 2), PACKET * 4);
    }

    #[test]
    fn a_queue_that_ran_dry_is_counted_afresh() {
        let mut meter = Meter::default();
        let start = Instant::now();
        meter.wrote(PACKET, start);
        let later = start + Duration::from_secs(10);
        assert_eq!(meter.wrote(PACKET, later), PACKET);
        assert_eq!(meter.wrote(PACKET, later), PACKET * 2);
    }

    /// Plays three seconds of silence on the default output and prints the
    /// queue: `cargo test -p anacrusis-core queue_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "opens the audio device"]
    fn queue_probe() {
        use librespot_playback::{audio_backend, config::AudioFormat};
        let backend = audio_backend::find(None).expect("backend");
        let queued = Queued::default();
        let mut sink = Metered::new(backend(None, AudioFormat::default()), queued.clone());
        let mut converter = Converter::new(None);
        sink.start().expect("start");
        let begun = Instant::now();
        let mut packets = 0;
        while begun.elapsed() < Duration::from_secs(3) {
            sink.write(AudioPacket::Samples(vec![0.0; 2048]), &mut converter)
                .expect("write");
            packets += 1;
            if packets % 20 == 0 {
                println!("{:?}: {} ms queued", begun.elapsed(), queued.ms());
            }
        }
        sink.stop().expect("stop");
    }
}
