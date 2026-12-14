//! Just enough MPEG audio (Layer III) to join TTS pieces into one file.
//!
//! Both TTS providers return MP3. Pieces of the same format can be joined
//! frame by frame, but each piece may start with an ID3 tag and a Xing/Info
//! frame that states *that piece's* length; left in, players show the length
//! of the first sentence for the whole file. And Eleven v3/v4 do not accept SSML
//! breaks, so pauses between segments are made here: silent frames in the
//! pieces' own format (all-zero side info and main data decode to silence).
//! No encoder, no decoder, no new dependency.

/// What a frame header says, as far as joining needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameInfo {
    /// The four header bytes of the frame this was read from.
    header: [u8; 4],
    mpeg1: bool,
    mono: bool,
    pub sample_rate: u32,
    bitrate_kbps: u32,
    padding: bool,
}

const BITRATES_V1_L3: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const BITRATES_V2_L3: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

impl FrameInfo {
    pub fn parse(b: &[u8]) -> Option<FrameInfo> {
        if b.len() < 4 || b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            return None;
        }
        let version = (b[1] >> 3) & 0b11; // 00 = 2.5, 10 = 2, 11 = 1
        let layer = (b[1] >> 1) & 0b11; // 01 = Layer III
        if version == 0b01 || layer != 0b01 {
            return None;
        }
        let bitrate_index = (b[2] >> 4) as usize;
        let rate_index = ((b[2] >> 2) & 0b11) as usize;
        if bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
            return None;
        }
        let mpeg1 = version == 0b11;
        let bitrate_kbps = if mpeg1 {
            BITRATES_V1_L3[bitrate_index]
        } else {
            BITRATES_V2_L3[bitrate_index]
        };
        let base = [44_100, 48_000, 32_000][rate_index];
        let sample_rate = match version {
            0b11 => base,
            0b10 => base / 2,
            _ => base / 4,
        };
        Some(FrameInfo {
            header: [b[0], b[1], b[2], b[3]],
            mpeg1,
            mono: b[3] >> 6 == 0b11,
            sample_rate,
            bitrate_kbps,
            padding: (b[2] >> 1) & 1 == 1,
        })
    }

    pub fn samples(&self) -> u32 {
        if self.mpeg1 {
            1152
        } else {
            576
        }
    }

    pub fn len(&self) -> usize {
        let coef = if self.mpeg1 { 144 } else { 72 };
        (coef * self.bitrate_kbps * 1000 / self.sample_rate) as usize + usize::from(self.padding)
    }

    fn side_info_len(&self) -> usize {
        match (self.mpeg1, self.mono) {
            (true, true) => 17,
            (true, false) => 32,
            (false, true) => 9,
            (false, false) => 17,
        }
    }
}

/// Removes a leading ID3v2 tag and a trailing ID3v1 tag.
pub fn strip_tags(mut b: &[u8]) -> &[u8] {
    if b.len() >= 10 && &b[..3] == b"ID3" {
        let size = b[6..10]
            .iter()
            .fold(0usize, |acc, &x| (acc << 7) | usize::from(x & 0x7F));
        let footer = if b[5] & 0x10 != 0 { 10 } else { 0 };
        let skip = (10 + size + footer).min(b.len());
        b = &b[skip..];
    }
    if b.len() >= 128 && &b[b.len() - 128..b.len() - 125] == b"TAG" {
        b = &b[..b.len() - 128];
    }
    b
}

/// The audio frames of one piece: tags removed, and a leading Xing/Info/VBRI
/// frame (which describes the piece's own length) dropped. Bytes before the
/// first frame sync are skipped too.
pub fn audio_frames(b: &[u8]) -> (&[u8], Option<FrameInfo>) {
    let b = strip_tags(b);
    let Some(start) = (0..b.len().saturating_sub(3)).find(|&i| FrameInfo::parse(&b[i..]).is_some())
    else {
        return (b, None);
    };
    let b = &b[start..];
    let Some(first) = FrameInfo::parse(b) else {
        return (b, None);
    };
    let len = first.len().min(b.len());
    let body = &b[(4 + first.side_info_len()).min(len)..len];
    let is_info = [b"Xing", b"Info", b"VBRI"]
        .iter()
        .any(|tag| body.windows(4).take(40).any(|w| w == *tag));
    if is_info {
        let rest = &b[len..];
        let next = FrameInfo::parse(rest).or(Some(first));
        (rest, next)
    } else {
        (b, Some(first))
    }
}

/// Silence of about `ms` milliseconds in the format of `like`.
pub fn silence(like: &FrameInfo, ms: u32) -> Vec<u8> {
    if ms == 0 {
        return Vec::new();
    }
    let mut header = like.header;
    header[1] |= 0x01; // protection bit set: no CRC follows
    header[2] &= !0x02; // no padding
    let frame = FrameInfo {
        header,
        padding: false,
        ..*like
    };
    let len = frame.len();
    let per_frame = u64::from(frame.samples());
    let wanted = u64::from(ms) * u64::from(frame.sample_rate) / 1000;
    let count = wanted.div_ceil(per_frame) as usize;
    let mut out = vec![0u8; len * count];
    for chunk in out.chunks_mut(len) {
        chunk[..4].copy_from_slice(&header);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MPEG-1 Layer III, 128 kbit/s, 44.1 kHz, mono, no CRC, no padding.
    const HEADER: [u8; 4] = [0xFF, 0xFB, 0x90, 0xC4];

    fn frame(fill: u8) -> Vec<u8> {
        let info = FrameInfo::parse(&HEADER).unwrap();
        let mut f = vec![fill; info.len()];
        f[..4].copy_from_slice(&HEADER);
        f
    }

    #[test]
    fn parses_the_elevenlabs_default_format() {
        let info = FrameInfo::parse(&HEADER).unwrap();
        assert_eq!(info.sample_rate, 44_100);
        assert_eq!(info.bitrate_kbps, 128);
        assert!(info.mono);
        assert_eq!(info.len(), 417);
        assert_eq!(info.samples(), 1152);
    }

    #[test]
    fn rejects_non_layer3_and_garbage() {
        assert!(FrameInfo::parse(&[0, 0, 0, 0]).is_none());
        // Layer II
        assert!(FrameInfo::parse(&[0xFF, 0xFD, 0x90, 0xC4]).is_none());
    }

    #[test]
    fn silence_has_the_right_length_and_valid_frames() {
        let info = FrameInfo::parse(&HEADER).unwrap();
        let s = silence(&info, 1000);
        // 1 s at 44.1 kHz = 38.3 frames of 1152 samples -> 39 frames.
        assert_eq!(s.len(), 39 * 417);
        for f in s.chunks(417) {
            let h = FrameInfo::parse(f).unwrap();
            assert_eq!(h.len(), 417);
            assert!(f[4..].iter().all(|&b| b == 0));
        }
        assert!(silence(&info, 0).is_empty());
    }

    #[test]
    fn strips_id3_and_info_frame() {
        let mut piece = b"ID3\x04\x00\x00\x00\x00\x00\x05hello".to_vec();
        let mut info_frame = frame(0);
        info_frame[4 + 17..4 + 21].copy_from_slice(b"Info");
        piece.extend_from_slice(&info_frame);
        let audio = frame(7);
        piece.extend_from_slice(&audio);
        piece.extend_from_slice(b"TAG");
        piece.extend_from_slice(&[0u8; 125]);
        let (frames, first) = audio_frames(&piece);
        assert_eq!(frames, &audio[..]);
        assert_eq!(first.unwrap().sample_rate, 44_100);
    }

    #[test]
    fn keeps_a_plain_first_frame() {
        let audio = [frame(7), frame(9)].concat();
        let (frames, _) = audio_frames(&audio);
        assert_eq!(frames.len(), audio.len());
    }
}
