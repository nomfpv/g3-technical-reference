//! Host producer for the Natartos FIFO format in docs/FEATURE-VIDEO-PATH.md §4.
//! Each record is a little-endian u32 JPEG byte count followed by that JPEG.
//! Consume the stream in binary mode and treat EOF within a record as truncated.

use image::{codecs::jpeg::JpegEncoder, ExtendedColorType, ImageError};
use std::{
    collections::VecDeque,
    io::{self, Cursor, Write},
    thread,
    time::{Duration, Instant},
};

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
const RGB_BYTES: usize = (WIDTH * HEIGHT * 3) as usize;

// Receiver payload bound from the size check at fb_receiver 0x400a54–0x400a60.
const MAX_JPEG_BYTES: usize = 4 * 1024 * 1024;
const PREFIX_BYTES: usize = 4;
pub const MAX_FPS: u32 = 100;
const BYTES_PER_SECOND: usize = 40_000_000 / 8;
const ONE_SECOND: Duration = Duration::from_secs(1);

/// Centered aspect fit on the 1080p canvas, returned as (left, top, width, height).
pub fn fit_monitor(width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (width, height) = (u64::from(width), u64::from(height));
    let (fit_width, fit_height) = (u64::from(WIDTH), u64::from(HEIGHT));
    let (width, height) = if width * fit_height >= height * fit_width {
        (WIDTH, (height * fit_width / width).max(1) as u32)
    } else {
        ((width * fit_height / height).max(1) as u32, HEIGHT)
    };
    Some(((WIDTH - width) / 2, (HEIGHT - height) / 2, width, height))
}

/// Capture packed 1080p RGB images and synchronously write framed JPEGs.
/// The callback fills a reusable RGB buffer. A finite limit counts capture attempts,
/// including dropped frames. An output error ends the stream.
pub fn send_frames(
    fps: u32,
    attempts: Option<u64>,
    output: &mut impl Write,
    mut capture: impl FnMut(&mut [u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut budget = Budget::new(fps)?;
    let mut rgb = vec![0; RGB_BYTES];
    let mut scratch = vec![0; PREFIX_BYTES + MAX_JPEG_BYTES];
    for _ in 0..attempts.unwrap_or(u64::MAX) {
        let started = Instant::now();
        capture(&mut rgb)?;
        let Some(frame) = encode_frame(&rgb, &mut scratch)? else {
            thread::sleep(budget.period.saturating_sub(started.elapsed()));
            continue;
        };
        loop {
            let delay = budget.delay(Instant::now(), frame.len());
            if delay.is_zero() {
                break;
            }
            thread::sleep(delay);
        }
        output.write_all(frame)?;
        output.flush()?;
        // A slow write or flush moves the next deadline forward. No catch-up writes.
        budget.record(Instant::now(), frame.len());
    }
    Ok(())
}

fn encode_frame<'a>(rgb: &[u8], scratch: &'a mut [u8]) -> io::Result<Option<&'a [u8]>> {
    let (prefix, payload) = scratch.split_at_mut(PREFIX_BYTES);
    for quality in [75, 50, 25, 10] {
        let mut writer = Cursor::new(&mut *payload);
        match JpegEncoder::new_with_quality(&mut writer, quality)
            .encode(rgb, WIDTH, HEIGHT, ExtendedColorType::Rgb8)
        {
            Ok(()) => {
                let len = writer.position() as u32;
                prefix.copy_from_slice(&len.to_le_bytes());
                return Ok(Some(&scratch[..PREFIX_BYTES + len as usize]));
            }
            // A fixed slice returns WriteZero once the JPEG exceeds its capacity.
            Err(ImageError::IoError(err)) if err.kind() == io::ErrorKind::WriteZero => continue,
            Err(err) => return Err(io::Error::other(err)),
        }
    }
    Ok(None)
}

struct Budget {
    period: Duration,
    recent: VecDeque<(Instant, usize)>,
    recent_bytes: usize,
}

impl Budget {
    fn new(fps: u32) -> io::Result<Self> {
        if !(1..=MAX_FPS).contains(&fps) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "fps must be in 1..=100",
            ));
        }
        Ok(Self {
            period: Duration::from_nanos(1_000_000_000_u64.div_ceil(u64::from(fps))),
            recent: VecDeque::with_capacity(MAX_FPS as usize),
            recent_bytes: 0,
        })
    }

    fn delay(&mut self, now: Instant, framed_bytes: usize) -> Duration {
        while let Some(&(completed, bytes)) = self.recent.front() {
            if now.duration_since(completed) < ONE_SECOND {
                break;
            }
            self.recent.pop_front();
            self.recent_bytes -= bytes;
        }

        let Some(&(last, _)) = self.recent.back() else {
            return Duration::ZERO;
        };
        // Spread writes according to size, with a sliding window for mixed frame sizes.
        let byte_period = Duration::from_nanos(
            (framed_bytes as u64 * 1_000_000_000).div_ceil(BYTES_PER_SECOND as u64),
        );
        let mut deadline = last + self.period.max(byte_period);
        let mut total = self.recent_bytes + framed_bytes;
        for &(completed, bytes) in &self.recent {
            if total <= BYTES_PER_SECOND {
                break;
            }
            deadline = deadline.max(completed + ONE_SECOND);
            total -= bytes;
        }
        deadline.saturating_duration_since(now)
    }

    fn record(&mut self, completed: Instant, framed_bytes: usize) {
        self.recent.push_back((completed, framed_bytes));
        self.recent_bytes += framed_bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;

    #[test]
    fn framing_round_trips_two_complete_jpegs() {
        let mut stream = Vec::new();
        send_frames(100, Some(2), &mut stream, |pixels| {
            pixels.fill(96);
            Ok(())
        })
        .unwrap();
        let mut unread = stream.as_slice();
        for _ in 0..2 {
            let (prefix, body) = unread.split_at(PREFIX_BYTES);
            let len = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
            assert!((1..=MAX_JPEG_BYTES).contains(&len));
            let (jpeg, tail) = body.split_at(len);
            assert!(jpeg.starts_with(&[0xff, 0xd8]));
            assert!(jpeg.ends_with(&[0xff, 0xd9]));
            let decoded = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (WIDTH, HEIGHT));
            assert_eq!(decoded.to_rgb8().get_pixel(WIDTH / 2, HEIGHT / 2).0, [96; 3]);
            unread = tail;
        }
        assert!(unread.is_empty());
    }

    #[test]
    fn oversize_encoding_drops_the_frame_and_reuses_the_buffer() {
        let mut rgb = vec![0; RGB_BYTES];
        let mut state = 1u32;
        for channel in &mut rgb {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *channel = state as u8;
        }
        let mut scratch = vec![0; 64 * 1024];
        assert!(encode_frame(&rgb, &mut scratch).unwrap().is_none());
        rgb.fill(96);
        let frame = encode_frame(&rgb, &mut scratch).unwrap().unwrap();
        assert!(frame.len() <= 64 * 1024);
        assert_eq!(
            u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize,
            frame.len() - PREFIX_BYTES
        );
    }

    #[test]
    fn fits_landscape_and_portrait_with_centered_bars() {
        assert_eq!(fit_monitor(3840, 2160), Some((0, 0, 1920, 1080)));
        assert_eq!(fit_monitor(2560, 1080), Some((0, 135, 1920, 810)));
        assert_eq!(fit_monitor(1080, 1920), Some((656, 0, 607, 1080)));
        assert_eq!(fit_monitor(0, 1080), None);
    }

    #[test]
    fn budget_bounds_mixed_sizes_and_counts_the_prefix() {
        let mut budget = Budget::new(100).unwrap();
        let first = Instant::now();
        let large = MAX_JPEG_BYTES + PREFIX_BYTES;
        budget.record(first, large);
        let second = first + Duration::from_millis(200);
        let rest = BYTES_PER_SECOND - large;
        assert_eq!(budget.delay(second, rest), Duration::ZERO);
        assert_eq!(budget.delay(second, rest + PREFIX_BYTES), ONE_SECOND - (second - first));
        budget.record(second, rest);
        assert_eq!(budget.delay(second + Duration::from_millis(10), 50000), Duration::from_millis(790));
        assert_eq!(budget.delay(first + ONE_SECOND, 50000), Duration::ZERO);
    }

    #[test]
    fn budget_enforces_rate_from_write_completion() {
        assert!(Budget::new(0).is_err());
        assert!(Budget::new(101).is_err());
        let start = Instant::now();
        let mut budget = Budget::new(100).unwrap();
        let completed = start + Duration::from_secs(2);
        budget.record(completed, 40_000);
        assert_eq!(budget.delay(completed, 40_000), Duration::from_millis(10));
        let mut now = completed;
        for _ in 0..200 {
            now += budget.delay(now, 40_000);
            assert_eq!(budget.delay(now, 40_000), Duration::ZERO);
            budget.record(now, 40_000);
            assert!(budget.recent.len() <= MAX_FPS as usize);
            assert!(budget.recent_bytes <= BYTES_PER_SECOND);
        }
    }

    #[test]
    fn partial_write_failure_stops_capture() {
        struct FailingPipe(Vec<u8>);
        impl Write for FailingPipe {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if self.0.len() == 9 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                let len = buf.len().min(9 - self.0.len());
                self.0.extend_from_slice(&buf[..len]);
                Ok(len)
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut pipe = FailingPipe(Vec::new());
        let mut captured = 0;
        let err = send_frames(100, Some(10), &mut pipe, |pixels| {
            captured += 1;
            pixels.fill(96);
            Ok(())
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(captured, 1);
        assert_eq!(pipe.0.len(), 9);
    }
}
