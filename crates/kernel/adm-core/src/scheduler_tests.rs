use crate::scheduler::*;
use crate::storage::{checkpoint_matches_probe, DownloadCheckpoint};

#[test]
fn dynamic_work_stealing_covers_exact_file_without_overlap_or_gap() {
    let total = 1024 * 1024; // 1 MiB
    let sched = DynamicSegmentScheduler::new(total, 64 * 1024);

    // Worker 1 claims [0, 1MiB)
    let w1 = sched.claim_or_steal().unwrap();
    assert_eq!(w1.start_offset, 0);
    assert_eq!(w1.initial_end, total);
    assert_eq!(w1.stolen_from, None);

    // Worker 1 makes some progress (128 KiB)
    let c1 = sched.commit_chunk(w1.segment_id, 128 * 1024).unwrap();
    assert_eq!(c1.write_offset, 0);
    assert!(!c1.segment_finished);

    // Worker 2 steals half of remaining [128 KiB, 1 MiB) -> remaining = 896 KiB -> mid = 576 KiB
    let w2 = sched.claim_or_steal().unwrap();
    assert_eq!(w2.stolen_from, Some(w1.segment_id));
    assert_eq!(w2.start_offset, 576 * 1024);
    assert_eq!(w2.initial_end, total);

    // Worker 3 steals from whichever has larger remaining (both 448 KiB)
    let w3 = sched.claim_or_steal().unwrap();
    assert!(w3.stolen_from.is_some());

    // Simulate workers committing chunks until all segments finish
    let mut active = vec![w1.segment_id, w2.segment_id, w3.segment_id];
    let mut written_ranges: Vec<(u64, u64)> = vec![(0, 128 * 1024)];

    while !active.is_empty() {
        let mut next_active = Vec::new();
        for id in active {
            let out = sched.commit_chunk(id, 32 * 1024).unwrap();
            if out.accepted_bytes > 0 {
                written_ranges.push((out.write_offset, out.write_offset + out.accepted_bytes as u64));
            }
            if !out.segment_finished {
                next_active.push(id);
            } else if let Some(lease) = sched.claim_or_steal() {
                next_active.push(lease.segment_id);
            }
        }
        active = next_active;
    }

    assert!(sched.is_complete());
    // Verify written_ranges partition [0, total) with zero gaps and zero overlaps.
    written_ranges.sort_by_key(|r| r.0);
    let mut cursor = 0u64;
    for (s, e) in written_ranges {
        assert_eq!(s, cursor, "gap or overlap detected at offset {cursor}");
        cursor = e;
    }
    assert_eq!(cursor, total);
}

#[test]
fn release_and_checkpoint_resume_preserves_progress() {
    let sched = DynamicSegmentScheduler::new(100_000, 10_000);
    let w1 = sched.claim_or_steal().unwrap();
    sched.commit_chunk(w1.segment_id, 25_000).unwrap();
    let w2 = sched.claim_or_steal().unwrap();
    sched.commit_chunk(w2.segment_id, 10_000).unwrap();

    // Simulate crash -> restore from snapshot
    let snap = sched.snapshot();
    assert_eq!(snap.downloaded_bytes, 35_000);

    let resumed = DynamicSegmentScheduler::from_checkpoint(100_000, 10_000, snap.segments);
    assert_eq!(resumed.snapshot().downloaded_bytes, 35_000);
    assert_eq!(resumed.snapshot().active_workers, 0);

    // Workers pick up from exact offsets
    let r1 = resumed.claim_or_steal().unwrap();
    let r2 = resumed.claim_or_steal().unwrap();
    assert_ne!(r1.segment_id, r2.segment_id);
    assert!(r1.start_offset == 25_000 || r2.start_offset == 25_000);
}

#[test]
fn worker_steal_records_provenance_and_trace_line() {
    let sched = DynamicSegmentScheduler::new(1024 * 1024, 64 * 1024);
    let l1 = sched.claim_or_steal_for_worker(Some(1)).unwrap();
    sched.commit_chunk(l1.segment_id, 256 * 1024).unwrap();
    let l2 = sched.claim_or_steal_for_worker(Some(2)).unwrap();
    assert_eq!(l2.stolen_from, Some(l1.segment_id));

    let snap = sched.snapshot();
    let stolen = snap.segments.iter().find(|s| s.id == l2.segment_id).unwrap();
    assert_eq!(stolen.stolen_from, Some(l1.segment_id));
    assert_eq!(stolen.worker_id, Some(2));

    let traces = sched.drain_trace_events();
    assert_eq!(traces.len(), 1);
    assert!(traces[0].contains("W2 bisected W1"));
    assert!(sched.drain_trace_events().is_empty());
}

#[test]
fn failed_write_after_reserve_leaves_cursor_and_snapshot_at_zero() {
    let sched = DynamicSegmentScheduler::new(64 * 1024, 16 * 1024);
    let lease = sched.claim_or_steal().unwrap();

    // Reserve 16 KiB for write_all_at; cursor must NOT advance before confirm_chunk.
    let outcome = sched.reserve_chunk(lease.segment_id, 16 * 1024).unwrap();
    assert_eq!(outcome.write_offset, 0);
    assert_eq!(outcome.accepted_bytes, 16 * 1024);
    assert!(!outcome.segment_finished);

    let mid_snap = sched.snapshot();
    assert_eq!(mid_snap.downloaded_bytes, 0);
    assert_eq!(mid_snap.segments[0].current, 0);

    // Simulated disk write failure cancels reservation and releases segment.
    sched.cancel_reservation(lease.segment_id);
    sched.release_on_error(lease.segment_id);

    let after_snap = sched.snapshot();
    assert_eq!(after_snap.downloaded_bytes, 0);
    assert_eq!(after_snap.segments[0].current, 0);
    assert_eq!(after_snap.segments[0].state, SegmentState::Pending);
}

#[test]
fn stealing_during_active_reservation_never_overlaps_reserved_window() {
    let total = 100_000;
    let sched = DynamicSegmentScheduler::new(total, 10_000);
    let w1 = sched.claim_or_steal().unwrap();

    // Worker 1 reserves [0, 60_000) in flight.
    let out = sched.reserve_chunk(w1.segment_id, 60_000).unwrap();
    assert_eq!(out.write_offset, 0);
    assert_eq!(out.accepted_bytes, 60_000);

    // Thief steals from remaining [60_000, 100_000) -> split_at must be strictly >= 60_000.
    let w2 = sched.claim_or_steal().unwrap();
    assert_eq!(w2.stolen_from, Some(w1.segment_id));
    assert!(
        w2.start_offset >= 60_000,
        "stolen start {} overlapped reserved window [0, 60000)",
        w2.start_offset
    );

    // Confirming worker 1's reserved chunk finishes cleanly without colliding with w2.
    assert!(!sched.confirm_chunk(w1.segment_id, out.accepted_bytes));
    let snap = sched.snapshot();
    let s1 = snap.segments.iter().find(|s| s.id == w1.segment_id).unwrap();
    assert_eq!(s1.current, 60_000);
    assert_eq!(s1.end, w2.start_offset);

    // If reservation consumes almost the whole segment leaving < min_split_size, steal returns None.
    let w1_tail = sched
        .reserve_chunk(w1.segment_id, (s1.end - s1.current) as usize)
        .unwrap();
    let w2_big = sched
        .reserve_chunk(w2.segment_id, (w2.initial_end - w2.start_offset - 5_000) as usize)
        .unwrap();
    assert!(sched.claim_or_steal().is_none());
    assert!(sched.confirm_chunk(w1.segment_id, w1_tail.accepted_bytes));
    assert!(!sched.confirm_chunk(w2.segment_id, w2_big.accepted_bytes));
}

fn seg(id: u64, start: u64, current: u64, end: u64, state: SegmentState) -> Segment {
    Segment {
        id,
        start,
        current,
        end,
        state,
        stolen_from: None,
        worker_id: None,
    }
}

fn make_checkpoint(total_size: u64, segments: Vec<Segment>) -> DownloadCheckpoint {
    DownloadCheckpoint {
        version: 1,
        url: "https://example.com/file.bin".to_string(),
        final_url: "https://example.com/file.bin".to_string(),
        total_size,
        etag: None,
        last_modified: None,
        segments,
    }
}

#[test]
fn checkpoint_validation_rejects_empty_gapped_overlapping_and_max_id_segments() {
    // Empty segments with total_size > 0
    assert!(!validate_checkpoint_segments(1000, &[]));
    assert!(!checkpoint_matches_probe(
        &make_checkpoint(1000, vec![]),
        1000,
        None,
        None,
        false
    ));
    let empty_sched = DynamicSegmentScheduler::from_checkpoint(1000, 100, vec![]);
    assert!(!empty_sched.is_complete());

    // Valid zero-size checkpoint
    assert!(validate_checkpoint_segments(0, &[]));
    assert!(DynamicSegmentScheduler::from_checkpoint(0, 100, vec![]).is_complete());

    // Gap: [0, 400) + [500, 1000)
    let gapped = vec![
        seg(1, 0, 200, 400, SegmentState::Pending),
        seg(2, 500, 500, 1000, SegmentState::Pending),
    ];
    assert!(!validate_checkpoint_segments(1000, &gapped));

    // Overlap: [0, 600) + [500, 1000)
    let overlapping = vec![
        seg(1, 0, 200, 600, SegmentState::Pending),
        seg(2, 500, 500, 1000, SegmentState::Pending),
    ];
    assert!(!validate_checkpoint_segments(1000, &overlapping));

    // Duplicate IDs
    let dup_id = vec![
        seg(1, 0, 500, 500, SegmentState::Completed),
        seg(1, 500, 500, 1000, SegmentState::Pending),
    ];
    assert!(!validate_checkpoint_segments(1000, &dup_id));

    // id == u64::MAX rejected in validation and does not overflow in from_checkpoint
    let max_id = vec![seg(u64::MAX, 0, 0, 1000, SegmentState::Pending)];
    assert!(!validate_checkpoint_segments(1000, &max_id));
    let restored_max = DynamicSegmentScheduler::from_checkpoint(1000, 100, max_id);
    assert!(!restored_max.is_complete());

    // Valid contiguous partition (even unsorted)
    let valid = vec![
        seg(2, 500, 750, 1000, SegmentState::Active),
        seg(1, 0, 500, 500, SegmentState::Completed),
    ];
    assert!(validate_checkpoint_segments(1000, &valid));
    assert!(checkpoint_matches_probe(
        &make_checkpoint(1000, valid),
        1000,
        None,
        None,
        false
    ));
}

#[test]
fn from_checkpoint_sanitizes_premature_completed_segment_to_pending() {
    let corrupted = vec![seg(1, 0, 250, 1000, SegmentState::Completed)];
    let sched = DynamicSegmentScheduler::from_checkpoint(1000, 100, corrupted);
    assert!(!sched.is_complete());
    assert!(sched.has_unfinished_work());

    let snap = sched.snapshot();
    assert_eq!(snap.segments[0].state, SegmentState::Pending);
    assert_eq!(snap.segments[0].current, 250);

    let lease = sched.claim_or_steal().unwrap();
    assert_eq!(lease.start_offset, 250);
    assert_eq!(lease.initial_end, 1000);
}
