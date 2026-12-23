//! A host Pause/Resume heard through the real render ring.

use crate::audio::RENDER_CHANNELS;
use crate::domain::MonotonicMillis;

use super::{HOST_START_MS, PACKET_DURATION_MS, SAMPLES_PER_PACKET, datagram, paced_pump};

/// Shaped like the A54 run of 2026-11-20, where every resume lost ~0.97 s:
/// the host sends 1 s ahead, pauses for 4.1 s, and its first packets after the
/// resume overtake the resume message. Every packet must be heard once, in
/// order, with silence only while paused.
#[test]
fn a_long_pause_loses_no_audio_and_adds_no_gap() {
    /// Packets due by the end; the host is still sending beyond them.
    const PACKETS: u64 = 200;
    const SEND_AHEAD_MS: u64 = 1_000;
    const PAUSE_AT_MS: u64 = HOST_START_MS + 1_500;
    const PAUSE_MS: u64 = 4_114;
    const RESUME_AT_MS: u64 = PAUSE_AT_MS + PAUSE_MS;
    /// How far the resume message trails the audio sent after it.
    const RESUME_DELAY_MS: u64 = 30;

    let packet_ms = u64::from(PACKET_DURATION_MS);
    let (mut pump, consumer) = paced_pump();
    let mut next_sequence = 0;
    let mut heard: Vec<f32> = Vec::new();
    let mut heard_while_paused = 0;
    let end_ms = HOST_START_MS + PACKETS * packet_ms + PAUSE_MS;
    for now_ms in HOST_START_MS..end_ms {
        if now_ms == PAUSE_AT_MS {
            assert!(pump.pause_output() > 0, "sent-ahead audio is held");
        }
        if now_ms == RESUME_AT_MS + RESUME_DELAY_MS {
            pump.reanchor_presentation_time(HOST_START_MS + PAUSE_MS);
        }
        let host_paused = (PAUSE_AT_MS..RESUME_AT_MS).contains(&now_ms);
        let offset_ms = if now_ms < PAUSE_AT_MS { 0 } else { PAUSE_MS };
        while !host_paused
            && HOST_START_MS + next_sequence * packet_ms + offset_ms <= now_ms + SEND_AHEAD_MS
        {
            let value = i16::try_from(next_sequence + 1).expect("small value") * 100;
            let mut packet = datagram(next_sequence, value);
            packet.host_presentation_time_ms =
                MonotonicMillis::new(packet.host_presentation_time_ms.get() + offset_ms);
            pump.submit_packet(packet)
                .expect("no packet is refused around a pause");
            next_sequence += 1;
        }
        for _ in 0..64 {
            pump.tick(now_ms);
        }
        let mut output = [0.0_f32; 48 * RENDER_CHANNELS];
        let outcome = consumer.read_frames(&mut output);
        heard.extend(&output[..outcome.frames_supplied * RENDER_CHANNELS]);
        if (PAUSE_AT_MS..RESUME_AT_MS).contains(&now_ms) {
            heard_while_paused += outcome.frames_supplied;
        }
    }

    assert_eq!(heard_while_paused, 0);
    let diagnostics = pump.diagnostics();
    assert_eq!(diagnostics.packets_accepted, next_sequence);
    assert_eq!(diagnostics.sequences_skipped, 0);
    assert_eq!(diagnostics.concealed_packets, 0);
    assert_eq!(diagnostics.buffered_duration_rejections, 0);
    // The middle of each packet, away from the fades at its edges, carries
    // that packet's own value: nothing missing, repeated or displaced. The
    // resume message's own delay is all the output may trail by.
    let packet_samples = usize::try_from(SAMPLES_PER_PACKET).expect("fits") * RENDER_CHANNELS;
    let whole_packets = heard.len() / packet_samples;
    assert!(whole_packets >= usize::try_from(PACKETS).expect("fits") - 2);
    for (index, packet) in heard.chunks_exact(packet_samples).enumerate() {
        let value = i16::try_from(index + 1).expect("small value") * 100;
        assert_eq!(
            packet[packet_samples / 2],
            f32::from(value) / 32_768.0,
            "packet {index}"
        );
    }
}
