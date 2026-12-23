//! A listener's own pause holds the buffered audio and releases nothing. A
//! resume continues with the first packet the listener has not yet played.

use super::test_support::{HOST_START_MS, datagram, frame_at};
use super::{PlaybackScheduler, SchedulerPoll};
use crate::domain::MonotonicMillis;
use crate::protocol::AudioDatagram;

/// Test packets are 20 ms each, so sequence N is due at `HOST_START_MS` + 20 * N.
const PACKET_MS: u64 = 20;

fn playing_scheduler() -> PlaybackScheduler {
    let mut scheduler = super::test_support::buffered_scheduler(30, 1);
    match scheduler.poll(HOST_START_MS) {
        SchedulerPoll::Frame { frame, .. } => assert_eq!(frame.sequence, 0),
        other => panic!("expected the first frame, got {other:?}"),
    }
    scheduler
}

#[test]
fn pausing_holds_the_buffered_packets_and_releases_nothing() {
    let mut scheduler = playing_scheduler();

    // Sequence 0 has played; sequences 1..30 are still buffered and held.
    assert_eq!(scheduler.pause(), 29);

    // Even well past their deadlines, nothing is released while paused.
    for offset_ms in [PACKET_MS, 500, 5_000] {
        assert!(matches!(
            scheduler.poll(HOST_START_MS + offset_ms),
            SchedulerPoll::Waiting { .. }
        ));
    }
    assert!(scheduler.is_paused());
}

#[test]
fn resuming_continues_with_the_first_unplayed_packet_on_the_shifted_timeline() {
    let mut scheduler = playing_scheduler();
    scheduler.pause();

    // The host resumes 1000 ms later and re-anchors its timeline by that pause.
    let shifted_start = HOST_START_MS + 1_000;
    scheduler.set_host_start_time_ms(shifted_start);
    scheduler.resume();
    assert!(!scheduler.is_paused());

    match scheduler.poll(shifted_start + PACKET_MS) {
        SchedulerPoll::Frame { frame, .. } => assert_eq!(frame.sequence, 1),
        other => panic!("expected sequence 1 on resume, got {other:?}"),
    }
}

#[test]
fn a_resume_without_a_pause_changes_nothing() {
    let mut scheduler = playing_scheduler();
    scheduler.resume();
    assert!(!scheduler.is_paused());
    match scheduler.poll(HOST_START_MS + PACKET_MS) {
        SchedulerPoll::Frame { frame, .. } => assert_eq!(frame.sequence, 1),
        other => panic!("expected sequence 1, got {other:?}"),
    }
}

/// A packet the host sends after a pause of `pause_ms`: the same sequence and
/// sample index as before, with its presentation time moved by the pause.
fn datagram_after_pause(sequence: u64, pause_ms: u64) -> AudioDatagram {
    let mut packet = datagram(sequence, 1);
    packet.host_presentation_time_ms =
        MonotonicMillis::new(packet.host_presentation_time_ms.get() + pause_ms);
    packet
}

/// Regression, A54 device matrix 2026-11-20: every Pause/Resume lost ~0.97 s.
/// The held packets keep the presentation times they were sent with, so after
/// a pause longer than the buffer bound every new packet measured as too far
/// ahead of them and was refused until the held audio had drained.
#[test]
fn audio_sent_after_a_long_pause_is_accepted_behind_the_held_audio() {
    const PAUSE_MS: u64 = 4_114;
    let mut scheduler = playing_scheduler();
    scheduler.pause();

    // Audio bypasses the control path, so some arrives before the resume does.
    for sequence in 30..35 {
        scheduler
            .submit_packet(datagram_after_pause(sequence, PAUSE_MS))
            .expect("audio that overtakes the resume is accepted");
    }
    let shifted_start = HOST_START_MS + PAUSE_MS;
    scheduler.set_host_start_time_ms(shifted_start);
    scheduler.resume();
    for sequence in 35..60 {
        scheduler
            .submit_packet(datagram_after_pause(sequence, PAUSE_MS))
            .expect("audio sent after the resume is accepted");
    }
    // The pause is not buffered audio: 59 packets are held, spanning 58.
    assert_eq!(scheduler.buffered_span_ms(), 58 * PACKET_MS);

    for sequence in 1..60 {
        let due_ms = shifted_start + PACKET_MS * sequence;
        let frame = frame_at(scheduler.poll(due_ms));
        assert_eq!(frame.sequence, sequence);
        assert!(!frame.concealed, "sequence {sequence} was lost");
        assert_eq!(frame.host_presentation_time_ms, due_ms);
    }
    assert_eq!(scheduler.jitter_statistics().skipped, 0);
    assert_eq!(
        scheduler.jitter_statistics().buffered_duration_rejections,
        0
    );
}

/// Held audio is judged against a Stop by when it now plays, not by when it
/// would have played had the host not paused.
#[test]
fn a_stop_after_a_resume_trims_held_audio_by_its_shifted_time() {
    const PAUSE_MS: u64 = 4_000;
    let mut scheduler = playing_scheduler();
    scheduler.pause();
    let shifted_start = HOST_START_MS + PAUSE_MS;
    scheduler.set_host_start_time_ms(shifted_start);
    scheduler.resume();

    // Stopped as sequence 10 comes due: 1..10 are kept, 10..30 are trimmed.
    let (kept, trimmed) = scheduler.drain_remaining_before(shifted_start + 10 * PACKET_MS);
    assert_eq!(kept.len(), 9);
    assert_eq!(trimmed, 20);
}
