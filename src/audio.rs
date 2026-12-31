use crate::engine::Audio;
use anyhow::{Context, Result, bail, ensure};
use std::{
    ptr,
    sync::mpsc::{Receiver, SyncSender, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::Win32::Media::Audio::*;

const SAMPLES: usize = 512;
const COUNT: usize = 10;
const SIZE: u32 = size_of::<WAVEHDR>() as u32;

pub fn devices() -> Vec<(u32, String)> {
    let mut result = vec![];
    for id in 0..unsafe { waveInGetNumDevs() } {
        let mut caps = WAVEINCAPSW::default();
        if unsafe { waveInGetDevCapsW(id as usize, &mut caps, size_of::<WAVEINCAPSW>() as u32) }
            == 0
        {
            let name = caps.szPname;
            let base = String::from_utf16_lossy(
                &name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())],
            );
            let mut display = base.clone();
            let mut i = 2;
            while result.iter().any(|(_, existing)| existing == &display) {
                display = format!("{base} ({i})");
                i += 1;
            }
            result.push((id, display));
        }
    }
    result
}

#[repr(C, align(8))]
#[derive(Default)]
struct Header(WAVEHDR);

// The driver retains pointers. The boxed arrays stay at stable addresses until reset
// and unprepare return all buffers on this same thread, including on error paths.
struct Mic {
    handle: HWAVEIN,
    headers: Box<[Header; COUNT]>,
    data: Box<[[i16; SAMPLES]; COUNT]>,
    prepared: usize,
}

fn check(code: u32) -> Result<()> {
    ensure!(
        code == 0,
        "Microphone unavailable (Windows audio error {code}). Check the input device and microphone permission."
    );
    Ok(())
}

impl Mic {
    fn open(name: &str) -> Result<Self> {
        let device = if name.is_empty() {
            WAVE_MAPPER
        } else {
            devices()
                .into_iter()
                .find(|(_, n)| n == name)
                .context("Selected microphone disconnected. Choose another input.")?
                .0
        };
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 16_000,
            nAvgBytesPerSec: 32_000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut handle = ptr::null_mut();
        unsafe {
            check(waveInOpen(
                &mut handle,
                device,
                &format,
                0,
                0,
                CALLBACK_NULL,
            ))?;
        }
        let mut mic = Self {
            handle,
            headers: Box::default(),
            data: Box::new([[0; SAMPLES]; COUNT]),
            prepared: 0,
        };
        for i in 0..COUNT {
            let head = &mut mic.headers[i].0;
            head.lpData = mic.data[i].as_mut_ptr().cast();
            head.dwBufferLength = (SAMPLES * 2) as u32;
            unsafe {
                check(waveInPrepareHeader(handle, head, SIZE))?;
                mic.prepared += 1;
                check(waveInAddBuffer(handle, head, SIZE))?;
            }
        }
        unsafe { check(waveInStart(handle))? }
        Ok(mic)
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            waveInReset(self.handle);
            for i in 0..self.prepared {
                waveInUnprepareHeader(self.handle, &mut self.headers[i].0, SIZE);
            }
            waveInClose(self.handle);
        }
    }
}

pub fn capture(
    name: &str,
    stop: Receiver<()>,
    audio: &SyncSender<Audio>,
    mut meter: impl FnMut(f32),
) -> Result<()> {
    let mut mic = Mic::open(name)?;
    let mut index = 0;
    let mut last = Instant::now();
    let mut peak = 0.06_f32;
    let mut ending = false;
    let mut count = 0;
    let mut tick = 0;
    loop {
        match stop.try_recv() {
            Ok(_) if !ending => {
                ending = true;
                // Return the partial tail too, in queue order.
                unsafe { check(waveInReset(mic.handle))? }
            }
            Err(TryRecvError::Disconnected) if !ending => return Ok(()),
            _ => {}
        }
        let head = &raw mut mic.headers[index].0;
        let done = unsafe { ptr::read_volatile(&raw const (*head).dwFlags) & WHDR_DONE != 0 };
        if !done {
            if last.elapsed() > Duration::from_secs(3) {
                bail!("Microphone stopped sending audio. Reconnect it and try again.")
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        last = Instant::now();
        let n = (unsafe { (*head).dwBytesRecorded } as usize / 2).min(SAMPLES);
        if n > 0 {
            let mut frame: Vec<_> = mic.data[index][..n]
                .iter()
                .map(|&v| v as f32 / 32768.)
                .collect();
            peak = frame.iter().fold(peak * 0.965, |a, x| a.max(x.abs()));
            let gain = (0.7 / peak.max(0.001)).clamp(1., 8.);
            for x in &mut frame {
                *x *= gain
            }
            tick += 1;
            if tick % 2 == 0 {
                let rms = (frame.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
                meter((rms * 5.).min(1.));
            }
            if audio.try_send(Audio::Samples(frame)).is_err() {
                bail!("Recognition fell behind. Enable low CPU mode and try again.");
            }
        }
        if ending {
            count += 1;
            if count >= COUNT {
                break;
            }
        } else {
            unsafe { check(waveInAddBuffer(mic.handle, head, SIZE))? }
        }
        index = (index + 1) % COUNT;
    }
    let _ = audio.send(Audio::Stop);
    Ok(())
}
