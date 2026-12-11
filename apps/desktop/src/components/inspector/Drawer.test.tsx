import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { InspectorDrawer } from '@/components/inspector/Drawer';
import * as dispatchMod from '@/ipc/dispatch';
import type { TaskStatusDto } from '@/ipc/types';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: 'https://cdn.example.com/archive.zip',
    filename: 'archive.zip',
    output_path: '/downloads/archive.zip',
    category: 'Compressed',
    queue_id: 'main',
    queue_order: 0,
    task_kind: 'file',
    downloaded_bytes: 600_000,
    total_bytes: 1_000_000,
    speed_bps: 4_000_000,
    active_workers: 2,
    total_splits: 3,
    status: 'downloading',
    completion_action: 'none',
    created_at: 1700000100,
    last_attempt_at: 1700000200,
    retry_count: 0,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    referer: 'https://example.com/dl',
    description: 'Release zip',
    post_process_result: 'ClamAV: clean',
    awaiting_address_refresh: false,
    headers: {},
    segments: [
      {
        id: 0,
        start: 0,
        current: 400_000,
        end: 400_000,
        state: 'completed',
        detail_state: 'Completed',
        downloaded_bytes: 400_000,
        speed_bps: 0,
      },
      {
        id: 1,
        start: 400_000,
        current: 600_000,
        end: 800_000,
        state: 'downloading',
        detail_state: 'Receiving data',
        downloaded_bytes: 200_000,
        speed_bps: 4_000_000,
      },
      {
        id: 2,
        start: 800_000,
        current: 800_000,
        end: 1_000_000,
        state: 'pending',
        detail_state: 'Queued',
        downloaded_bytes: 0,
        speed_bps: 0,
      },
    ],
    ...overrides,
  };
}

describe('InspectorDrawer: segment visualizer, connections, checksum, ZIP preview, live recording & conflict', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useTasksStore.getState().reset();
    useQueuesStore.getState().reset();
    useUiStore.getState().reset();
    useUiStore.getState().setReducedMotion(true);
  });

  it('renders dynamic segment visualizer, per-connection table, speed/quota/completion controls, checksum verify & remote ZIP preview', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const reqSpy = vi
      .spyOn(dispatchMod, 'requestIpcCommand')
      .mockImplementation(async (body) => {
        if (body.type === 'verify_task_checksum') {
          return {
            seq: 10,
            type: 'checksum_result',
            task_id: body.task_id,
            algorithm: 'sha256',
            actual: 'deadbeef1234',
            expected: body.expected_checksum ?? null,
            status: 'verified',
          } as never;
        }
        if (body.type === 'preview_remote_zip') {
          return {
            seq: 11,
            type: 'remote_zip_preview_result',
            url: body.url,
            total_bytes: 1_000_000,
            entries: [
              {
                path: 'docs/',
                compressed_size: 0,
                uncompressed_size: 0,
                is_dir: true,
                crc32: 0,
              },
              {
                path: 'docs/readme.txt',
                compressed_size: 1200,
                uncompressed_size: 4096,
                is_dir: false,
                crc32: 12345,
              },
            ],
          } as never;
        }
        throw new Error('unexpected IPC request');
      });

    useTasksStore.getState().setTaskList([makeTask('t1')]);
    useTasksStore.getState().selectOnly('t1');

    const user = userEvent.setup();
    render(<InspectorDrawer />);

    expect(screen.getByTestId('inspector-drawer')).toBeInTheDocument();

    // Segment bar slices & states
    expect(screen.getByTestId('segment-slice-0')).toHaveAttribute(
      'data-segment-state',
      'completed',
    );
    expect(screen.getByTestId('segment-slice-1')).toHaveAttribute(
      'data-segment-state',
      'active',
    );
    expect(screen.getByTestId('segment-slice-2')).toHaveAttribute(
      'data-segment-state',
      'pending',
    );
    expect(screen.getByTestId('connection-row-1')).toHaveTextContent('Receiving data');

    // Quick controls: speed limit, ignore quota, completion action
    const controls = screen.getByTestId('inspector-quick-controls');
    await user.click(within(controls).getByLabelText('单任务限速 (KB/s)', { selector: 'input[type="checkbox"]' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'set_task_speed_limit',
      task_id: 't1',
      rate_bps: 512 * 1024,
    });

    await user.click(within(controls).getByLabelText('忽略全局流量配额'));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'update_task_properties',
      task_id: 't1',
      ignore_quota: true,
    });

    await user.selectOptions(
      within(controls).getByLabelText('完成后操作'),
      'open_file',
    );
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'set_task_completion_action',
      task_id: 't1',
      action: 'open_file',
    });

    // Checksum verify + post-process result
    const checksumSection = screen.getByTestId('inspector-checksum');
    expect(checksumSection).toHaveTextContent('ClamAV: clean');
    await user.click(within(checksumSection).getByRole('button', { name: '一键核验' }));
    expect(reqSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'verify_task_checksum',
        task_id: 't1',
        algorithm: 'sha256',
      }),
    );
    expect(await screen.findByTestId('checksum-actual-value')).toHaveTextContent(
      'deadbeef1234',
    );
    expect(checksumSection).toHaveTextContent('校验通过');

    // Remote ZIP preview
    const zipSection = screen.getByTestId('inspector-zip-preview');
    await user.click(within(zipSection).getByRole('button', { name: '预览 ZIP 内容' }));
    expect(await within(zipSection).findByText('docs/readme.txt')).toBeInTheDocument();
  });

  it('renders Live Recording Stop & Save control and inline Conflict Resolution buttons', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    useTasksStore.getState().setTaskList([
      makeTask('live-1', {
        filename: 'stream-live.mp4',
        status: 'recording',
        is_live_recording: true,
        recorded_duration_secs: 185,
        downloaded_bytes: 25_000_000,
        total_bytes: null,
        segments: [],
      }),
      makeTask('conf-1', {
        filename: 'duplicate.zip',
        status: 'conflict',
        segments: [],
      }),
    ]);

    const user = userEvent.setup();
    useTasksStore.getState().selectOnly('live-1');
    const { rerender } = render(<InspectorDrawer />);

    const liveCard = screen.getByTestId('inspector-live-recording');
    expect(liveCard).toHaveTextContent('3m 05s');
    await user.click(within(liveCard).getByRole('button', { name: '停止并保存' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'stop_live_recording',
      task_id: 'live-1',
    });

    // Switch to conflict task
    act(() => {
      useTasksStore.getState().selectOnly('conf-1');
    });
    rerender(<InspectorDrawer />);
    const conflictCard = screen.getByTestId('inspector-conflict-banner');
    await user.click(within(conflictCard).getByRole('button', { name: '自动重命名' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'resolve_conflict',
      task_id: 'conf-1',
      policy: 'auto_rename',
    });
  });
});
