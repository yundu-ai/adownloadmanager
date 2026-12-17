use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

/// Lifecycle state of an individual byte-range segment `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentState {
    /// Waiting to be claimed by a worker (initial segment or released after retryable failure).
    Pending,
    /// Currently assigned to an active HTTP worker.
    Active,
    /// Fully downloaded (`current == end`).
    Completed,
}

/// Half-open byte range `[start, end)` with write cursor `current`.
///
/// Invariant: `start <= current <= end`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Segment {
    pub id: u64,
    pub start: u64,
    pub current: u64,
    pub end: u64,
    pub state: SegmentState,
    /// Original victim segment ID when this segment was dynamically stolen via tail bisection.
    #[serde(default)]
    pub stolen_from: Option<u64>,
    /// 1-based logical worker lane identifier (`W1`, `W2`, ...).
    #[serde(default)]
    pub worker_id: Option<usize>,
}

impl Segment {
    pub fn remaining(&self) -> u64 {
        self.end.saturating_sub(self.current)
    }

    pub fn downloaded(&self) -> u64 {
        self.current.saturating_sub(self.start)
    }
}

/// Assignment handed to a worker when it claims a pending segment or steals half of an active one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkLease {
    pub segment_id: u64,
    pub start_offset: u64,
    pub initial_end: u64,
    pub stolen_from: Option<u64>,
}

/// Result of committing a received network chunk to a segment's live bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitOutcome {
    /// Exact file offset where this chunk should be written.
    pub write_offset: u64,
    /// Number of bytes from the chunk that fall inside the live `[current, end)` window.
    /// May be smaller than `chunk_len` if another worker dynamically stole the tail!
    pub accepted_bytes: usize,
    /// True once this segment reaches its (possibly shrunk) `end` boundary.
    pub segment_finished: bool,
}

/// Snapshot of scheduler progress for UI / IPC reporting and checkpoint persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerSnapshot {
    pub total_size: u64,
    pub downloaded_bytes: u64,
    pub active_workers: usize,
    pub total_splits: u64,
    pub segments: Vec<Segment>,
}

#[derive(Debug)]
struct Inner {
    total_size: u64,
    min_split_size: u64,
    alignment: u64,
    next_id: u64,
    total_splits: u64,
    segments: Vec<Segment>,
    reserved_ends: HashMap<u64, u64>,
    pending_traces: VecDeque<String>,
}

/// Validate that checkpoint segments form an exact, valid partition of `[0, total_size)`.
pub fn validate_checkpoint_segments(total_size: u64, segments: &[Segment]) -> bool {
    if total_size == 0 {
        if segments.is_empty() {
            return true;
        }
        let mut seen_ids = HashSet::with_capacity(segments.len());
        return segments.iter().all(|s| {
            s.id != u64::MAX
                && seen_ids.insert(s.id)
                && s.start == 0
                && s.current == 0
                && s.end == 0
        });
    }

    if segments.is_empty() {
        return false;
    }

    let mut seen_ids = HashSet::with_capacity(segments.len());
    let mut ranges = Vec::with_capacity(segments.len());
    for seg in segments {
        if seg.id == u64::MAX || !seen_ids.insert(seg.id) {
            return false;
        }
        if seg.start >= seg.end
            || seg.current < seg.start
            || seg.current > seg.end
            || seg.end > total_size
        {
            return false;
        }
        ranges.push((seg.start, seg.end));
    }

    ranges.sort_by_key(|&(start, _)| start);
    let mut cursor = 0u64;
    for (start, end) in ranges {
        if start != cursor {
            return false;
        }
        cursor = end;
    }
    cursor == total_size
}

/// Dynamic Segmentation Work-Stealing Scheduler (IDM-style).
///
/// Unlike static-chunk downloaders that divide a file into N fixed slices upfront (suffering from
/// tail latency when one connection stalls), this scheduler starts with a single `[0, total_size)`
/// segment and dynamically bisects the active segment with the largest remaining byte count
/// whenever an idle worker asks for work:
///
/// 1. Idle worker calls `claim_or_steal()`.
/// 2. If any `Pending` segment exists, it claims the largest pending segment.
/// 3. Otherwise, it finds the `Active` segment with maximum `remaining = end - current`.
/// 4. If `remaining >= min_split_size`, it computes a midpoint `split_at` (page-aligned when
///    possible), atomically shrinks the victim (`victim.end = split_at`), and allocates a new
///    `Active` segment `[split_at, old_end)` for the idle worker.
/// 5. The victim worker continues streaming without reconnecting; on every chunk it calls
///    `commit_chunk()`, which observes the shrunk `victim.end`, writes only up to `split_at`,
///    marks the segment `Completed`, and immediately loops back to `claim_or_steal()`!
pub struct DynamicSegmentScheduler {
    inner: Mutex<Inner>,
}

impl DynamicSegmentScheduler {
    /// Create a fresh scheduler for a file of `total_size` bytes.
    ///
    /// - `min_split_size`: minimum remaining bytes on a victim segment before allowing a split
    ///   (e.g., 512 KiB in production; smaller in tests).
    pub fn new(total_size: u64, min_split_size: u64) -> Self {
        let min_split = min_split_size.max(2);
        let alignment = if min_split >= 8192 { 4096 } else { 1 };
        let segments = if total_size == 0 {
            vec![]
        } else {
            vec![Segment {
                id: 1,
                start: 0,
                current: 0,
                end: total_size,
                state: SegmentState::Pending,
                stolen_from: None,
                worker_id: None,
            }]
        };
        Self {
            inner: Mutex::new(Inner {
                total_size,
                min_split_size: min_split,
                alignment,
                next_id: 2,
                total_splits: 0,
                segments,
                reserved_ends: HashMap::new(),
                pending_traces: VecDeque::new(),
            }),
        }
    }

    /// Restore scheduler state from a persisted checkpoint, resetting any previously `Active`
    /// or prematurely `Completed` incomplete segments back to `Pending` so workers can cleanly
    /// resume from `current`.
    pub fn from_checkpoint(total_size: u64, min_split_size: u64, mut segments: Vec<Segment>) -> Self {
        let min_split = min_split_size.max(2);
        let alignment = if min_split >= 8192 { 4096 } else { 1 };
        let mut max_id = 0u64;
        for seg in &mut segments {
            max_id = max_id.max(seg.id);
            if seg.current >= seg.end {
                seg.current = seg.end;
                seg.state = SegmentState::Completed;
            } else {
                seg.state = SegmentState::Pending;
            }
        }
        Self {
            inner: Mutex::new(Inner {
                total_size,
                min_split_size: min_split,
                alignment,
                next_id: max_id.saturating_add(1),
                total_splits: 0,
                segments,
                reserved_ends: HashMap::new(),
                pending_traces: VecDeque::new(),
            }),
        }
    }

    /// Claim an existing `Pending` segment, or dynamically steal the second half of the
    /// `Active` segment with the largest remaining byte count.
    pub fn claim_or_steal(&self) -> Option<WorkLease> {
        self.claim_or_steal_for_worker(None)
    }

    /// Worker-aware variant of `claim_or_steal` that records 1-based worker IDs and emits
    /// structured work-stealing trace lines for real-time Workbench telemetry.
    pub fn claim_or_steal_for_worker(&self, worker_id: Option<usize>) -> Option<WorkLease> {
        let mut inner = self.inner.lock().unwrap();

        // 1. Prefer the largest Pending segment first (e.g. initial segment or retryable failure).
        if let Some((idx, _)) = inner
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.state == SegmentState::Pending && s.remaining() > 0)
            .max_by_key(|(_, s)| s.remaining())
        {
            let seg = &mut inner.segments[idx];
            seg.state = SegmentState::Active;
            if let Some(wid) = worker_id {
                seg.worker_id = Some(wid);
            }
            return Some(WorkLease {
                segment_id: seg.id,
                start_offset: seg.current,
                initial_end: seg.end,
                stolen_from: None,
            });
        }

        // 2. Otherwise, dynamically bisect the Active segment with the largest remaining range
        //    beyond any in-flight write reservation.
        let min_split = inner.min_split_size;
        let alignment = inner.alignment;
        let total_size = inner.total_size;
        let effective_current = |s: &Segment| -> u64 {
            inner
                .reserved_ends
                .get(&s.id)
                .copied()
                .unwrap_or(s.current)
                .max(s.current)
        };
        let victim_idx = inner
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.state == SegmentState::Active
                    && s.end.saturating_sub(effective_current(s)) >= min_split
            })
            .max_by_key(|(_, s)| s.end.saturating_sub(effective_current(s)))
            .map(|(i, _)| i)?;

        let (victim_id, victim_worker, old_end, split_at) = {
            let victim = &inner.segments[victim_idx];
            let eff_cur = effective_current(victim);
            let rem = victim.end.saturating_sub(eff_cur);
            let raw_mid = eff_cur + rem / 2;
            let aligned_mid = if alignment > 1 {
                let a = (raw_mid / alignment) * alignment;
                if a > eff_cur && a < victim.end {
                    a
                } else {
                    raw_mid
                }
            } else {
                raw_mid
            };
            if aligned_mid <= eff_cur || aligned_mid >= victim.end {
                return None;
            }
            (victim.id, victim.worker_id, victim.end, aligned_mid)
        };

        // Atomically shrink victim's upper bound.
        inner.segments[victim_idx].end = split_at;

        // Allocate the stolen tail segment.
        let new_id = inner.next_id;
        inner.next_id += 1;
        inner.total_splits += 1;
        inner.segments.push(Segment {
            id: new_id,
            start: split_at,
            current: split_at,
            end: old_end,
            state: SegmentState::Active,
            stolen_from: Some(victim_id),
            worker_id,
        });

        let split_pct = if total_size > 0 {
            (split_at as f64 / total_size as f64) * 100.0
        } else {
            0.0
        };
        let thief_label = worker_id
            .map(|w| format!("W{w}"))
            .unwrap_or_else(|| format!("S{new_id}"));
        let victim_label = victim_worker
            .map(|w| format!("W{w}"))
            .unwrap_or_else(|| format!("S{victim_id}"));
        let align_label = if alignment >= 4096 { "4 KiB" } else { "byte" };
        if inner.pending_traces.len() >= 64 {
            inner.pending_traces.pop_front();
        }
        inner.pending_traces.push_back(format!(
            "sched  {thief_label} bisected {victim_label} at {split_pct:.1}% ({align_label})"
        ));

        Some(WorkLease {
            segment_id: new_id,
            start_offset: split_at,
            initial_end: old_end,
            stolen_from: Some(victim_id),
        })
    }

    /// Drain newly recorded dynamic segmentation trace lines for progress telemetry.
    pub fn drain_trace_events(&self) -> Vec<String> {
        let mut inner = self.inner.lock().unwrap();
        inner.pending_traces.drain(..).collect()
    }

    /// Phase 1 of write-before-commit: reserve `[current, current + accepted)` so no work-stealing
    /// thief can bisect inside the in-flight write range, without advancing `seg.current` yet.
    pub fn reserve_chunk(&self, segment_id: u64, chunk_len: usize) -> Option<CommitOutcome> {
        let mut inner = self.inner.lock().unwrap();
        let seg = inner.segments.iter().find(|s| s.id == segment_id)?;
        let write_offset = seg.current;
        let remaining = seg.remaining();
        let accepted = (chunk_len as u64).min(remaining) as usize;
        let reserved_end = write_offset + accepted as u64;
        let finished = reserved_end >= seg.end;
        if accepted > 0 {
            inner.reserved_ends.insert(segment_id, reserved_end);
        } else {
            inner.reserved_ends.remove(&segment_id);
        }
        Some(CommitOutcome {
            write_offset,
            accepted_bytes: accepted,
            segment_finished: finished,
        })
    }

    /// Phase 2 of write-before-commit: advance `seg.current` after disk write succeeds, clear the
    /// reservation, and mark `Completed` once `current >= end`.
    pub fn confirm_chunk(&self, segment_id: u64, accepted_bytes: usize) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.reserved_ends.remove(&segment_id);
        let Some(seg) = inner.segments.iter_mut().find(|s| s.id == segment_id) else {
            return false;
        };
        let accepted = (accepted_bytes as u64).min(seg.remaining());
        seg.current += accepted;
        let finished = seg.current >= seg.end;
        if finished {
            seg.state = SegmentState::Completed;
        }
        finished
    }

    /// Cancel an active write reservation after a disk write error without advancing `seg.current`.
    pub fn cancel_reservation(&self, segment_id: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.reserved_ends.remove(&segment_id);
    }

    /// Advance a segment's cursor by up to `chunk_len` bytes, respecting any dynamic `end`
    /// shrinkage caused by another worker stealing its tail.
    pub fn commit_chunk(&self, segment_id: u64, chunk_len: usize) -> Option<CommitOutcome> {
        let mut inner = self.inner.lock().unwrap();
        inner.reserved_ends.remove(&segment_id);
        let seg = inner.segments.iter_mut().find(|s| s.id == segment_id)?;
        let write_offset = seg.current;
        let remaining = seg.remaining();
        let accepted = (chunk_len as u64).min(remaining) as usize;
        seg.current += accepted as u64;
        let finished = seg.current >= seg.end;
        if finished {
            seg.state = SegmentState::Completed;
        }
        Some(CommitOutcome {
            write_offset,
            accepted_bytes: accepted,
            segment_finished: finished,
        })
    }

    /// Return an incomplete `Active` segment back to `Pending` after a transient network error
    /// so another worker (or retry loop) can pick up from the exact `current` byte.
    pub fn release_on_error(&self, segment_id: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.reserved_ends.remove(&segment_id);
        if let Some(seg) = inner.segments.iter_mut().find(|s| s.id == segment_id) {
            if seg.current >= seg.end {
                seg.state = SegmentState::Completed;
            } else {
                seg.state = SegmentState::Pending;
            }
        }
    }

    /// Returns true when every byte in `[0, total_size)` has been committed.
    pub fn is_complete(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        (inner.total_size == 0 || !inner.segments.is_empty())
            && inner
                .segments
                .iter()
                .all(|s| s.state == SegmentState::Completed && s.current == s.end)
    }

    /// Returns true if any segment is still `Pending` or `Active` and needs workers.
    pub fn has_unfinished_work(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner
            .segments
            .iter()
            .any(|s| s.state != SegmentState::Completed)
    }

    /// Take a consistent snapshot for progress reporting or atomic disk checkpointing.
    pub fn snapshot(&self) -> SchedulerSnapshot {
        let inner = self.inner.lock().unwrap();
        let downloaded_bytes = inner.segments.iter().map(|s| s.downloaded()).sum();
        let active_workers = inner
            .segments
            .iter()
            .filter(|s| s.state == SegmentState::Active)
            .count();
        SchedulerSnapshot {
            total_size: inner.total_size,
            downloaded_bytes,
            active_workers,
            total_splits: inner.total_splits,
            segments: inner.segments.clone(),
        }
    }
}
