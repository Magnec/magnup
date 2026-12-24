//! Call diagnostics (4.2.3, docs/SES-SORUNU-4-2-3.md "Tanılama").
//!
//! The SFU keeps a few counters per peer connection: which packets arrive (STUN, DTLS,
//! RTP per SSRC and payload type, RTCP), the media frames that come out of them after
//! decryption, what is forwarded to whom, when ICE and DTLS came up, the address the
//! packets come from and the codecs negotiated. They answer the question a silent call
//! raises — does the server receive the person's audio at all, and does it pass it on —
//! through `voice.diag` (PROTOCOL §10.6) and through one-line `voice:` entries in the log.
//!
//! Everything here is plain counting, done on the media thread; no lock, no allocation per
//! packet once a stream is known.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

/// RTP streams (SSRC, payload type) counted one by one; more are summed in `rtp_more`.
pub(crate) const MAX_STREAMS: usize = 16;
/// How long a participant who may speak and is not muted may send no audio before the
/// log says so.
pub(crate) const SILENCE_WINDOW: Duration = Duration::from_secs(30);

/// What a datagram is, from its first byte (RFC 7983 demultiplexing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PacketKind {
    Stun,
    Dtls,
    Rtp { pt: u8, ssrc: u32 },
    Rtcp,
    Other,
}

pub(crate) fn classify(b: &[u8]) -> PacketKind {
    match b.first().copied() {
        Some(0..=3) => PacketKind::Stun,
        Some(20..=63) => PacketKind::Dtls,
        Some(128..=191) if b.len() >= 12 => {
            // RTCP packet types 192–223 (RFC 5761): the marker bit's place holds their top bit.
            let pt = b[1] & 0x7f;
            if (64..=95).contains(&pt) {
                PacketKind::Rtcp
            } else {
                PacketKind::Rtp { pt, ssrc: u32::from_be_bytes([b[8], b[9], b[10], b[11]]) }
            }
        }
        Some(128..=191) if b.len() >= 8 => PacketKind::Rtcp,
        _ => PacketKind::Other,
    }
}

/// An address with its last part hidden: `203.0.113.x`, `2001:db8:1:2::x`.
pub(crate) fn mask_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            format!("{}.{}.{}.x", o[0], o[1], o[2])
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return mask_ip(IpAddr::V4(v4));
            }
            let s = v.segments();
            format!("{:x}:{:x}:{:x}:{:x}::x", s[0], s[1], s[2], s[3])
        }
    }
}

pub(crate) fn mask_addr(a: SocketAddr) -> String {
    match a.ip() {
        IpAddr::V6(v) if v.to_ipv4_mapped().is_none() => format!("[{}]:{}", mask_ip(a.ip()), a.port()),
        _ => format!("{}:{}", mask_ip(a.ip()), a.port()),
    }
}

/// What kind of network an address belongs to (whether the client reaches the server
/// directly from a public address, from a private network or through carrier NAT).
pub(crate) fn addr_scope(ip: IpAddr) -> &'static str {
    let ip = match ip {
        IpAddr::V6(v) => v.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v)),
        x => x,
    };
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            if v.is_loopback() {
                "loopback"
            } else if v.is_private() {
                "private"
            } else if v.is_link_local() {
                "link-local"
            } else if o[0] == 100 && (64..128).contains(&o[1]) {
                "cgnat"
            } else {
                "public"
            }
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            if v.is_loopback() {
                "loopback"
            } else if s[0] & 0xfe00 == 0xfc00 {
                "private"
            } else if s[0] & 0xffc0 == 0xfe80 {
                "link-local"
            } else {
                "public"
            }
        }
    }
}

/// The codecs an SDP negotiates, per media kind ("audio: 63 red/48000/2, 111 opus/48000/2;
/// video: 96 VP8/90000"), and whether redundant audio (RED) is among them.
pub(crate) fn sdp_codecs(sdp: &str) -> (String, bool) {
    let mut kind = "";
    let mut by_kind: Vec<(String, Vec<String>)> = Vec::new();
    for line in sdp.lines() {
        let line = line.trim_end();
        if let Some(m) = line.strip_prefix("m=") {
            kind = if m.starts_with("audio") {
                "audio"
            } else if m.starts_with("video") {
                "video"
            } else {
                ""
            };
            continue;
        }
        let Some(map) = line.strip_prefix("a=rtpmap:") else { continue };
        if kind.is_empty() {
            continue;
        }
        let entry = map.to_string();
        match by_kind.iter_mut().find(|(k, _)| k == kind) {
            Some((_, list)) => {
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
            None => by_kind.push((kind.to_string(), vec![entry])),
        }
    }
    let red = by_kind.iter().any(|(k, l)| k == "audio" && l.iter().any(|e| e.to_ascii_lowercase().contains(" red/")));
    let text = by_kind.iter().map(|(k, l)| format!("{k}: {}", l.join(", "))).collect::<Vec<_>>().join("; ");
    (text, red)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Count {
    pub packets: u64,
    pub bytes: u64,
}

impl Count {
    pub fn add(&mut self, bytes: usize) {
        self.packets += 1;
        self.bytes += bytes as u64;
    }
}

/// The counters of one peer connection.
pub(crate) struct Diag {
    created: Instant,
    pub ice_state: String,
    /// How long after the connection was made ICE / DTLS came up (first time).
    pub ice_connected: Option<Duration>,
    pub dtls_connected: Option<Duration>,
    /// Where the latest packet came from (TCP?, address): the selected candidate pair as an
    /// ICE-lite server sees it.
    pub remote: Option<(bool, SocketAddr)>,
    pub stun: u64,
    pub dtls: u64,
    pub rtcp: u64,
    pub other: u64,
    /// Incoming RTP per (SSRC, payload type), at most [`MAX_STREAMS`].
    pub rtp: Vec<(u32, u8, Count)>,
    pub rtp_more: u64,
    /// Media frames that came out of the RTP after decryption, per kind.
    pub audio: Count,
    pub video: Count,
    /// Audio frames not forwarded: no right to speak, or muted.
    pub audio_dropped: u64,
    /// This person's frames forwarded, per viewer: [audio, video].
    pub to_viewers: HashMap<String, [u64; 2]>,
    /// Frames forwarded to this person from the others: [audio, video].
    pub from_server: [u64; 2],
    /// Everything the server sent on this connection (media, RTCP, STUN, DTLS).
    pub sent: Count,
    pub codecs: String,
    pub red: bool,
    window_start: Instant,
    window_audio: u64,
    window_rtp: u64,
    /// Silent windows in a row (see [`Diag::silent_window`]).
    silent_runs: u32,
}

impl Diag {
    pub fn new(now: Instant) -> Diag {
        Diag {
            created: now,
            ice_state: "new".into(),
            ice_connected: None,
            dtls_connected: None,
            remote: None,
            stun: 0,
            dtls: 0,
            rtcp: 0,
            other: 0,
            rtp: Vec::new(),
            rtp_more: 0,
            audio: Count::default(),
            video: Count::default(),
            audio_dropped: 0,
            to_viewers: HashMap::new(),
            from_server: [0, 0],
            sent: Count::default(),
            codecs: String::new(),
            red: false,
            window_start: now,
            window_audio: 0,
            window_rtp: 0,
            silent_runs: 0,
        }
    }

    /// A datagram this connection accepted.
    pub fn note_packet(&mut self, tcp: bool, source: SocketAddr, data: &[u8]) {
        self.remote = Some((tcp, source));
        match classify(data) {
            PacketKind::Stun => self.stun += 1,
            PacketKind::Dtls => self.dtls += 1,
            PacketKind::Rtcp => self.rtcp += 1,
            PacketKind::Other => self.other += 1,
            PacketKind::Rtp { pt, ssrc } => {
                self.window_rtp += 1;
                if let Some(e) = self.rtp.iter_mut().find(|e| e.0 == ssrc && e.1 == pt) {
                    e.2.add(data.len());
                } else if self.rtp.len() < MAX_STREAMS {
                    let mut c = Count::default();
                    c.add(data.len());
                    self.rtp.push((ssrc, pt, c));
                } else {
                    self.rtp_more += 1;
                }
            }
        }
    }

    pub fn note_media(&mut self, audio: bool, bytes: usize) {
        if audio {
            self.audio.add(bytes);
            self.window_audio += 1;
        } else {
            self.video.add(bytes);
        }
    }

    pub fn note_ice(&mut self, state: &str, now: Instant) {
        self.ice_state = state.to_string();
        if self.ice_connected.is_none() && matches!(state, "connected" | "completed") {
            self.ice_connected = Some(now.duration_since(self.created));
        }
    }

    pub fn note_dtls(&mut self, now: Instant) {
        if self.dtls_connected.is_none() {
            self.dtls_connected = Some(now.duration_since(self.created));
        }
    }

    pub fn note_sdp(&mut self, sdp: &str) {
        let (codecs, red) = sdp_codecs(sdp);
        if !codecs.is_empty() {
            self.codecs = codecs;
            self.red = red;
        }
    }

    pub fn forwarded_to(&mut self, viewer: &str, audio: bool) {
        // Bounded by the room size; a name seen once stays for the connection's life.
        let e = self.to_viewers.entry(viewer.to_string()).or_insert([0, 0]);
        e[usize::from(!audio)] += 1;
    }

    pub fn received_forward(&mut self, audio: bool) {
        self.from_server[usize::from(!audio)] += 1;
    }

    pub fn rtp_total(&self) -> u64 {
        self.rtp.iter().map(|e| e.2.packets).sum::<u64>() + self.rtp_more
    }

    /// Called often (housekeeping). Every [`SILENCE_WINDOW`] it closes the current window and
    /// returns the RTP packets of a window in which no audio frame arrived although it was
    /// expected all along (`expect`: may speak, not muted, connection alive). A window in
    /// which `expect` was false once does not count. A long silence (push to talk not
    /// pressed, which the server does not see as muted) is told for its first three
    /// windows, then every tenth (5 minutes).
    pub fn silent_window(&mut self, now: Instant, expect: bool) -> Option<u64> {
        if !expect {
            self.window_start = now;
            self.window_audio = 0;
            self.window_rtp = 0;
            self.silent_runs = 0;
            return None;
        }
        if now.duration_since(self.window_start) < SILENCE_WINDOW {
            return None;
        }
        let silent = self.window_audio == 0;
        let rtp = self.window_rtp;
        self.window_start = now;
        self.window_audio = 0;
        self.window_rtp = 0;
        if !silent {
            self.silent_runs = 0;
            return None;
        }
        self.silent_runs += 1;
        (self.silent_runs <= 3 || self.silent_runs.is_multiple_of(10)).then_some(rtp)
    }

    fn secs(d: Option<Duration>) -> String {
        d.map_or_else(|| "no".to_string(), |d| format!("yes({:.1}s)", d.as_secs_f32()))
    }

    fn candidate(&self) -> String {
        match self.remote {
            Some((tcp, a)) => format!("{}/{}({})", if tcp { "tcp" } else { "udp" }, mask_addr(a), addr_scope(a.ip())),
            None => "none".into(),
        }
    }

    /// The counters in one line for the log (after "voice: user X in room R: …").
    pub fn summary(&self, now: Instant) -> String {
        let streams = self.rtp.iter().map(|(ssrc, pt, c)| format!("{ssrc:08x}/pt{pt}={}", c.packets)).collect::<Vec<_>>().join(",");
        let mut to: Vec<String> = self.to_viewers.iter().map(|(n, c)| format!("{n}:a{}/v{}", c[0], c[1])).collect();
        to.sort();
        format!(
            "age={}s ice={} ice_up={} dtls={} cand={} in: stun={} dtls={} rtp={} [{}] rtcp={} audio={} video={} dropped={} | to_others=[{}] to_you=a{}/v{} sent={} | red={} codecs={}",
            now.duration_since(self.created).as_secs(),
            self.ice_state,
            Self::secs(self.ice_connected),
            Self::secs(self.dtls_connected),
            self.candidate(),
            self.stun,
            self.dtls,
            self.rtp_total(),
            streams,
            self.rtcp,
            self.audio.packets,
            self.video.packets,
            self.audio_dropped,
            to.join(","),
            self.from_server[0],
            self.from_server[1],
            self.sent.packets,
            if self.red { "yes" } else { "no" },
            if self.codecs.is_empty() { "-" } else { &self.codecs },
        )
    }

    /// Everything about one's own connection (`voice.diag` "you"). The address is masked.
    pub fn own_json(&self, now: Instant) -> Value {
        let ms = |d: Option<Duration>| d.map(|d| d.as_millis() as u64);
        let mut to: Vec<Value> = self.to_viewers.iter().map(|(n, c)| json!({"user": n, "audio": c[0], "video": c[1]})).collect();
        to.sort_by(|a, b| a["user"].as_str().cmp(&b["user"].as_str()));
        json!({
            "age_ms": now.duration_since(self.created).as_millis() as u64,
            "ice_state": self.ice_state,
            "ice_connected_ms": ms(self.ice_connected),
            "dtls": self.dtls_connected.is_some(),
            "dtls_connected_ms": ms(self.dtls_connected),
            "candidate": self.remote.map(|(tcp, a)| json!({"protocol": if tcp { "tcp" } else { "udp" }, "address": mask_addr(a), "scope": addr_scope(a.ip())})),
            "packets": {"stun": self.stun, "dtls": self.dtls, "rtp": self.rtp_total(), "rtcp": self.rtcp, "other": self.other},
            "rtp_streams": self.rtp.iter().map(|(ssrc, pt, c)| json!({"ssrc": ssrc, "pt": pt, "packets": c.packets, "bytes": c.bytes})).collect::<Vec<_>>(),
            "audio": {"frames": self.audio.packets, "bytes": self.audio.bytes, "dropped": self.audio_dropped},
            "video": {"frames": self.video.packets, "bytes": self.video.bytes},
            "to_others": to,
            "to_you": {"audio": self.from_server[0], "video": self.from_server[1]},
            "sent": {"packets": self.sent.packets, "bytes": self.sent.bytes},
            "red": self.red,
            "codecs": self.codecs,
        })
    }

    /// What another participant may see of this connection: counts only, no address.
    /// `viewer`: the asking person, whose share of the forwarded frames is given.
    pub fn other_json(&self, viewer: &str) -> Value {
        let to = self.to_viewers.get(viewer).copied().unwrap_or([0, 0]);
        json!({
            "dtls": self.dtls_connected.is_some(),
            "audio_frames": self.audio.packets,
            "video_frames": self.video.packets,
            "to_you": {"audio": to[0], "video": to[1]},
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rtp(pt: u8, ssrc: u32) -> Vec<u8> {
        let mut b = vec![0x80, pt, 0, 1, 0, 0, 0, 0];
        b.extend_from_slice(&ssrc.to_be_bytes());
        b.extend_from_slice(&[0xAA; 20]);
        b
    }

    #[test]
    fn packets_are_told_apart() {
        assert_eq!(classify(&[0, 1, 0, 0]), PacketKind::Stun);
        assert_eq!(classify(&[22, 254, 253]), PacketKind::Dtls);
        assert_eq!(classify(&rtp(111, 0x1234)), PacketKind::Rtp { pt: 111, ssrc: 0x1234 });
        // The marker bit does not change the payload type.
        assert_eq!(classify(&rtp(111 | 0x80, 7)), PacketKind::Rtp { pt: 111, ssrc: 7 });
        // RTCP receiver report (PT 201) and sender report (200).
        assert_eq!(classify(&[0x81, 201, 0, 7, 0, 0, 0, 1, 0, 0, 0, 2]), PacketKind::Rtcp);
        assert_eq!(classify(&[0x80, 200, 0, 6, 0, 0, 0, 1]), PacketKind::Rtcp);
        assert_eq!(classify(&[0xff]), PacketKind::Other);
        assert_eq!(classify(&[]), PacketKind::Other);
    }

    #[test]
    fn addresses_are_masked() {
        assert_eq!(mask_addr("203.0.113.77:5000".parse().unwrap()), "203.0.113.x:5000");
        assert_eq!(mask_addr("[2001:db8:1:2:3:4:5:6]:9".parse().unwrap()), "[2001:db8:1:2::x]:9");
        assert_eq!(mask_addr("[::ffff:198.51.100.9]:9".parse().unwrap()), "198.51.100.x:9");
        assert_eq!(addr_scope("192.168.1.5".parse().unwrap()), "private");
        assert_eq!(addr_scope("100.70.1.5".parse().unwrap()), "cgnat");
        assert_eq!(addr_scope("8.8.8.8".parse().unwrap()), "public");
        assert_eq!(addr_scope("127.0.0.1".parse().unwrap()), "loopback");
    }

    #[test]
    fn codecs_and_red_are_read_from_the_sdp() {
        let sdp = "v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 63 111\r\na=rtpmap:63 red/48000/2\r\na=rtpmap:111 opus/48000/2\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=rtpmap:96 VP8/90000\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=rtpmap:111 opus/48000/2\r\n";
        let (text, red) = sdp_codecs(sdp);
        assert_eq!(text, "audio: 63 red/48000/2, 111 opus/48000/2; video: 96 VP8/90000");
        assert!(red);
        let (_, red) = sdp_codecs("m=audio 9 X 111\r\na=rtpmap:111 opus/48000/2\r\n");
        assert!(!red);
    }

    #[test]
    fn counters_add_up() {
        let t0 = Instant::now();
        let mut d = Diag::new(t0);
        let from: SocketAddr = "198.51.100.20:40000".parse().unwrap();
        d.note_packet(false, from, &[0, 1, 0, 0]);
        d.note_packet(false, from, &[22, 254, 253]);
        for _ in 0..5 {
            d.note_packet(false, from, &rtp(63, 0xabc));
        }
        d.note_packet(false, from, &rtp(96, 0xdef));
        d.note_packet(false, from, &[0x81, 201, 0, 7, 0, 0, 0, 1, 0, 0, 0, 2]);
        for _ in 0..4 {
            d.note_media(true, 60);
        }
        d.note_media(false, 900);
        d.forwarded_to("burak", true);
        d.forwarded_to("burak", true);
        d.forwarded_to("burak", false);
        d.received_forward(true);
        d.note_ice("connected", t0 + Duration::from_millis(300));
        d.note_dtls(t0 + Duration::from_millis(500));
        d.note_dtls(t0 + Duration::from_millis(900));
        assert_eq!((d.stun, d.dtls, d.rtcp, d.rtp_total()), (1, 1, 1, 6));
        assert_eq!(d.rtp[0], (0xabc, 63, Count { packets: 5, bytes: 5 * 32 }));
        assert_eq!(d.audio.packets, 4);
        assert_eq!(d.to_viewers["burak"], [2, 1]);
        assert_eq!(d.dtls_connected, Some(Duration::from_millis(500)));
        let own = d.own_json(t0 + Duration::from_secs(2));
        assert_eq!(own["candidate"]["address"], "198.51.100.x:40000");
        assert_eq!(own["packets"]["rtp"], 6);
        assert_eq!(own["to_you"]["audio"], 1);
        assert!(!own.to_string().contains("198.51.100.20"), "no full address");
        let other = d.other_json("burak");
        assert_eq!(other["to_you"]["audio"], 2);
        assert!(other.get("candidate").is_none() && !other.to_string().contains("198.51.100"), "no address for others");
        let line = d.summary(t0 + Duration::from_secs(2));
        assert!(line.contains("dtls=yes(0.5s)") && line.contains("cand=udp/198.51.100.x:40000(public)") && line.contains("00000abc/pt63=5"), "{line}");
        // Streams beyond the cap are summed.
        for i in 0..40u32 {
            d.note_packet(false, from, &rtp(111, 1000 + i));
        }
        assert_eq!(d.rtp.len(), MAX_STREAMS);
        assert_eq!(d.rtp_total(), 46);
    }

    #[test]
    fn a_silent_window_is_reported_once_per_window() {
        let t0 = Instant::now();
        let mut d = Diag::new(t0);
        let from: SocketAddr = "198.51.100.20:40000".parse().unwrap();
        assert_eq!(d.silent_window(t0 + Duration::from_secs(10), true), None);
        d.note_packet(false, from, &rtp(111, 1));
        assert_eq!(d.silent_window(t0 + Duration::from_secs(31), true), Some(1), "RTP came, no audio frame");
        assert_eq!(d.silent_window(t0 + Duration::from_secs(40), true), None, "new window");
        d.note_media(true, 50);
        assert_eq!(d.silent_window(t0 + Duration::from_secs(62), true), None, "audio arrived");
        // Muted for a moment: the window starts again.
        assert_eq!(d.silent_window(t0 + Duration::from_secs(70), false), None);
        assert_eq!(d.silent_window(t0 + Duration::from_secs(95), true), None);
        assert_eq!(d.silent_window(t0 + Duration::from_secs(101), true), Some(0));
        // A long silence: the first three windows, then every tenth.
        let mut told = Vec::new();
        for i in 2..=20u64 {
            if d.silent_window(t0 + Duration::from_secs(101 + 31 * i), true).is_some() {
                told.push(i);
            }
        }
        assert_eq!(told, vec![2, 3, 10, 20]);
    }
}
