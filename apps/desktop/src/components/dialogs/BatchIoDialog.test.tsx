import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import { DialogHost } from '@/components/dialogs/DialogHost';
import * as dispatchMod from '@/ipc/dispatch';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

describe('Ticket 17: Batch Pattern Generator & .txt/.ef2 Import/Export Dialog', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useDialogsStore.getState().reset();
    useCategoriesStore.getState().reset();
    useQueuesStore.getState().reset();
    useTasksStore.getState().reset();
    useUiStore.getState().reset();
    useUiStore.getState().setReducedMotion(true);

    useCategoriesStore.getState().setCategories([
      {
        id: 'cat-img',
        name: 'Images',
        extensions: ['jpg', 'png'],
        domain_patterns: [],
        save_dir: '/downloads/images',
        sort_order: 1,
      },
    ]);
    useQueuesStore.getState().setQueues([
      {
        queue_id: 'main',
        name: 'Main Queue',
        queue_type: 'download',
        max_concurrent: 4,
        running: true,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: {
          start_enabled: false,
          start_time: '',
          stop_enabled: false,
          stop_time: '',
          recurring: true,
          days_mask: 0x7f,
          start_on_startup: false,
          wake_from_sleep: false,
        },
        completion_action: 'none',
        force_shutdown: false,
      },
      {
        queue_id: 'night',
        name: 'Night Batch',
        queue_type: 'download',
        max_concurrent: 2,
        running: false,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: {
          start_enabled: false,
          start_time: '',
          stop_enabled: false,
          stop_time: '',
          recurring: true,
          days_mask: 0x7f,
          start_on_startup: false,
          wake_from_sleep: false,
        },
        completion_action: 'none',
        force_shutdown: false,
      },
    ]);
  });

  it('opens Batch I/O dialog from TopBar Batch button, expands Batch Pattern with credentials, and submits batch_download_files', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const user = userEvent.setup();

    render(<App autoConnect={false} />);
    await user.click(screen.getByTestId('toolbar-btn-batch_clipboard'));

    const dialog = screen.getByTestId('batch-io-dialog');
    expect(dialog).toBeInTheDocument();

    // Invalid pattern shows error & keeps submit disabled
    const patternInput = within(dialog).getByTestId('batch-pattern-url-input');
    fireEvent.change(patternInput, {
      target: { value: 'https://cdn.example.com/img_[05-01].jpg' },
    });
    expect(within(dialog).getByTestId('batch-pattern-error')).toBeInTheDocument();
    expect(within(dialog).getByTestId('batch-pattern-submit')).toBeDisabled();

    // Valid multi-group Cartesian pattern generates 6 preview URLs
    fireEvent.change(patternInput, {
      target: { value: 'https://cdn.example.com/img_[001-005:2]_[a-b].jpg' },
    });
    expect(within(dialog).getByTestId('batch-pattern-count')).toHaveTextContent('6');
    const preview = within(dialog).getByTestId('batch-pattern-preview');
    expect(preview).toHaveTextContent('https://cdn.example.com/img_001_a.jpg');
    expect(preview).toHaveTextContent('https://cdn.example.com/img_005_b.jpg');

    await user.type(
      within(dialog).getByTestId('batch-pattern-referer'),
      'https://example.com/gallery',
    );
    await user.type(within(dialog).getByTestId('batch-pattern-username'), 'bob');
    await user.type(within(dialog).getByTestId('batch-pattern-password'), 'pass123');
    await user.selectOptions(within(dialog).getByTestId('batch-pattern-category'), 'Images');
    await user.selectOptions(within(dialog).getByTestId('batch-pattern-queue'), 'night');

    await user.click(within(dialog).getByTestId('batch-pattern-submit'));

    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'batch_download_files',
        queue_id: 'night',
        category: 'Images',
        items: expect.arrayContaining([
          expect.objectContaining({
            url: 'https://cdn.example.com/img_001_a.jpg',
            referer: 'https://example.com/gallery',
            username: 'bob',
            password: 'pass123',
          }),
          expect.objectContaining({
            url: 'https://cdn.example.com/img_005_b.jpg',
            username: 'bob',
          }),
        ]),
      }),
    );
    // Start Now was checked on stopped 'night' queue -> starts queue too
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'start_queue',
      queue_id: 'night',
    });
  });

  it('imports .ef2 blocks preserving full metadata, allows row toggling, and submits selected items', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    useDialogsStore.getState().openBatchIo('import');

    const user = userEvent.setup();
    render(<DialogHost />);

    const dialog = screen.getByTestId('batch-io-dialog');
    const ef2Payload = [
      '<',
      'https://dl.example.com/one.zip',
      'filename: release-one.zip',
      'referer: https://dl.example.com/list',
      'cookie: tok=abc',
      'username: admin',
      'password: secret',
      'description: Build 1',
      '>',
      '<',
      'https://dl.example.com/two.zip',
      'filename: release-two.zip',
      '>',
    ].join('\n');

    fireEvent.change(within(dialog).getByTestId('batch-import-textarea'), {
      target: { value: ef2Payload },
    });

    expect(within(dialog).getByTestId('batch-import-selected-count')).toHaveTextContent('2');
    expect(within(dialog).getByTestId('batch-import-row-0')).toHaveTextContent('release-one.zip');

    // Deselect second row
    await user.click(within(dialog).getByTestId('batch-import-row-1'));
    expect(within(dialog).getByTestId('batch-import-selected-count')).toHaveTextContent('1');

    await user.click(within(dialog).getByTestId('batch-import-submit'));

    expect(sendSpy).toHaveBeenCalledWith({
      type: 'batch_download_files',
      queue_id: 'main',
      category: null,
      items: [
        expect.objectContaining({
          url: 'https://dl.example.com/one.zip',
          filename: 'release-one.zip',
          referer: 'https://dl.example.com/list',
          cookies: 'tok=abc',
          username: 'admin',
          password: 'secret',
          description: 'Build 1',
        }),
      ],
    });
  });

  it('exports tasks via daemon export_tasks IPC for All, Selected, and Queue scopes in .ef2 and .txt formats', async () => {
    const reqSpy = vi
      .spyOn(dispatchMod, 'requestIpcCommand')
      .mockResolvedValueOnce({
        seq: 1,
        type: 'exported_tasks',
        format: 'ef2',
        count: 1,
        content: '<\nhttps://cdn.example.com/t1.iso\nfilename: t1.iso\n>\n',
      } as never)
      .mockResolvedValueOnce({
        seq: 2,
        type: 'exported_tasks',
        format: 'txt',
        count: 2,
        content: 'https://cdn.example.com/a.zip\nhttps://cdn.example.com/b.zip\n',
      } as never);

    useTasksStore.getState().setTaskList([
      {
        task_id: 't-selected-1',
        url: 'https://cdn.example.com/t1.iso',
        filename: 't1.iso',
        output_path: '/dl/t1.iso',
        category: 'Programs',
        queue_id: 'night',
        queue_order: 0,
        task_kind: 'file',
        downloaded_bytes: 0,
        total_bytes: 1000,
        speed_bps: 0,
        active_workers: 0,
        total_splits: 0,
        status: 'queued',
        completion_action: 'none',
        created_at: 1700000000,
        retry_count: 0,
        ignore_quota: false,
        force_sync_without_validator: false,
        is_live_recording: false,
        recorded_duration_secs: 0,
        awaiting_address_refresh: false,
        headers: {},
        segments: [],
      },
    ]);
    useTasksStore.getState().selectOnly('t-selected-1');
    useDialogsStore.getState().openBatchIo('export');

    const user = userEvent.setup();
    render(<DialogHost />);

    const dialog = screen.getByTestId('batch-io-dialog');

    // Export Selected Tasks as .ef2
    await user.click(within(dialog).getByTestId('export-scope-selected'));
    await user.click(within(dialog).getByTestId('export-generate-btn'));

    expect(reqSpy).toHaveBeenCalledWith({
      type: 'export_tasks',
      format: 'ef2',
      task_ids: ['t-selected-1'],
      queue_id: null,
    });
    expect(await within(dialog).findByTestId('export-preview-output')).toHaveValue(
      '<\nhttps://cdn.example.com/t1.iso\nfilename: t1.iso\n>\n',
    );
    expect(within(dialog).getByTestId('export-count-badge')).toHaveTextContent('1');

    // Export Specific Queue as .txt
    await user.click(within(dialog).getByTestId('export-scope-queue'));
    await user.selectOptions(within(dialog).getByTestId('export-queue-select'), 'night');
    await user.click(within(dialog).getByTestId('export-format-txt'));
    await user.click(within(dialog).getByTestId('export-generate-btn'));

    expect(reqSpy).toHaveBeenCalledWith({
      type: 'export_tasks',
      format: 'txt',
      task_ids: [],
      queue_id: 'night',
    });
    expect(await within(dialog).findByTestId('export-preview-output')).toHaveValue(
      'https://cdn.example.com/a.zip\nhttps://cdn.example.com/b.zip\n',
    );
  });
});
