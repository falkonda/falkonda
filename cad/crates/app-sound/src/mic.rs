//! A voice through the microphone.
use ecad_say::{Said, say};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Default)]
struct Kept { samples: Vec<f32>, /** The loudest since somebody asked. */ peak: f32 }
type Room = Arc<Mutex<Kept>>;
/// Nobody speaks longer, in seconds.
const LONGEST: usize = 1200;

/// Records from the usual microphone, from the first sample it gives until this is dropped or taken.
pub struct Recorder { room: Room, rate: u32, keeps: Option<Sender<()>>, done: Option<std::thread::JoinHandle<()>>, news: Receiver<Result<u32, Said>> }
impl Recorder {
    pub fn start() -> Self {
        let room = Room::default();
        let ((keeps, ends), (tell, news)) = (channel::<()>(), channel());
        let own = room.clone();
        let done = std::thread::spawn(move || listen(own, &tell, &ends));
        Self { room, rate: 0, keeps: Some(keeps), done: Some(done), news }
    }
    /// Whether it records by now, or why it cannot.
    pub fn ready(&mut self) -> Result<bool, Said> {
        match self.news.try_recv() { Ok(Ok(r)) => self.rate = r, Ok(Err(e)) => return Err(e), Err(_) => {} }
        Ok(self.rate > 0)
    }
    /// So many seconds are recorded.
    pub fn long(&self) -> f64 { if self.rate == 0 { 0.0 } else { self.lock().samples.len() as f64 / f64::from(self.rate) } }
    /// How loud it was since the last time, 0 to 1.
    pub fn loud(&self) -> f32 { std::mem::take(&mut self.lock().peak) }
    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> { self.room.lock().unwrap_or_else(PoisonError::into_inner) }
    /// Ends it: how many samples a second, and the samples.
    pub fn take(mut self) -> (u32, Vec<f32>) {
        let _ = self.ready();
        self.keeps = None;
        if let Some(d) = self.done.take() { let _ = d.join(); }
        let l = std::mem::take(&mut self.lock().samples);
        (self.rate, l)
    }
}
fn keep(room: &Room, rate: u32, new: impl Iterator<Item = f32>) {
    let mut k = room.lock().unwrap_or_else(PoisonError::into_inner);
    for v in new { let v = if v.is_finite() { v } else { 0.0 }; k.peak = k.peak.max(v.abs()); if k.samples.len() < LONGEST * rate as usize { k.samples.push(v); } }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn listen(room: Room, tell: &Sender<Result<u32, Said>>, ends: &Receiver<()>) {
    use pulseaudio::protocol::{self, SampleFormat, SampleSpec, stream::BufferAttr};
    const RATE: u32 = 48_000;
    let mut left: Vec<u8> = vec![];
    let sink = move |d: &[u8]| {
        left.extend(d);
        let whole = left.len() / 4 * 4;
        keep(&room, RATE, left[..whole].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
        left.drain(..whole);
    };
    let params = protocol::RecordStreamParams {
        source_name: Some(protocol::DEFAULT_SOURCE.to_owned()),
        sample_spec: SampleSpec { format: SampleFormat::Float32Le, channels: 1, sample_rate: RATE },
        channel_map: protocol::ChannelMap::mono(),
        cvolume: Some(protocol::ChannelVolume::norm(1)),
        // 20 ms each time
        buffer_attr: BufferAttr { max_length: u32::MAX, target_length: u32::MAX, pre_buffering: u32::MAX, minimum_request_length: u32::MAX, fragment_size: RATE / 50 * 4 },
        // else a server gathers up to two seconds before it gives any
        flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
        ..Default::default()
    };
    let open = || { let to = pulseaudio::socket_path_from_env().ok_or(pulseaudio::ClientError::ServerUnavailable)?; let c = pulseaudio::Client::new_unix(c"Falkonda", std::os::unix::net::UnixStream::connect(to)?, Some(crate::cookie()))?; let s = pollster::block_on(c.create_record_stream(params, sink))?; Ok::<_, pulseaudio::ClientError>((c, s)) };
    match open() {
        Ok((_c, s)) => { let _ = tell.send(Ok(RATE)); let _ = ends.recv(); let _ = pollster::block_on(s.delete()); }
        Err(pulseaudio::ClientError::ServerUnavailable) => drop(tell.send(Err(say!("no sound server is running")))),
        Err(e) => drop(tell.send(Err(say!("there is no microphone, or it cannot be used ({e})")))),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn listen(room: Room, tell: &Sender<Result<u32, Said>>, ends: &Receiver<()>) {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let open = || {
        let device = cpal::default_host().default_input_device().ok_or(say!("no microphone was found"))?;
        let own = device.default_input_config().map_err(|e| e.to_string())?;
        let config = cpal::StreamConfig::from(own);
        let (ways, rate) = (usize::from(config.channels).max(1), config.sample_rate);
        // all ways together, as many microphones give one voice on two
        let stream = match own.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(config, move |d: &[f32], _: &cpal::InputCallbackInfo| keep(&room, rate, d.chunks_exact(ways).map(|c| c.iter().sum::<f32>() / ways as f32)), |_| {}, None),
            cpal::SampleFormat::I16 => device.build_input_stream(config, move |d: &[i16], _: &cpal::InputCallbackInfo| keep(&room, rate, d.chunks_exact(ways).map(|c| c.iter().map(|v| f32::from(*v) / 32768.0).sum::<f32>() / ways as f32)), |_| {}, None),
            f => return Err(say!("a microphone that speaks {f} is not known here")),
        }.map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((stream, rate))
    };
    match open() { Ok((_kept, rate)) => { let _ = tell.send(Ok(rate)); let _ = ends.recv(); } Err(e) => drop(tell.send(Err(e))) }
}
