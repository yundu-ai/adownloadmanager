import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { DialogHost } from '@/components/dialogs/DialogHost';
import * as dispatchMod from '@/ipc/dispatch';
import { dispatchIncomingEnvelope } from '@/ipc/dispatch';
import type { TaskStatusDto } from '@/ipc/types';
import { encodeBasicAuthHeader } from '@/lib/headers';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

function makeTask(id: string, overrides: Partial<TaskStatusDto> = {}): TaskStatusDto {
  return {
    task_id: id,
    url: 'https://cdn.example.com/archive.tar.gz',
    filename: 'archive.tar.gz',
    output_path: '/downloads/old/archive.tar.gz',
    category: 'Compressed',
    queue_id: 'main',
    queue_order: 0,
    task_kind: 'file',
    downloaded_bytes: 1000,
    total_bytes: 5000,
    speed_bps: 0,
    active_workers: 0,
    total_splits: 0,
    status: 'paused',
    completion_action: 'none',
    created_at: 1700000100,
    retry_count: 0,
    ignore_quota: false,
    force_sync_without_validator: false,
    is_live_recording: false,
    recorded_duration_secs: 0,
    referer: 'https://origin.example.com/',
    description: 'Existing note',
    awaiting_address_refresh: false,
    headers: {
      'X-Trace': 'abc-123',
      Referer: 'https://origin.example.com/',
    },
    segments: [],
    ...overrides,
  };
}

describe('Task Action Dialogs: New Download, Media Probe, Properties, Clipboard Import & Duplicate URL', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useTasksStore.getState().reset();
    useQueuesStore.getState().reset();
    useCategoriesStore.getState().reset();
    useSettingsStore.getState().reset();
    useDialogsStore.getState().reset();
    useUiStore.getState().reset();
    useUiStore.getState().setReducedMotion(true);

    useCategoriesStore.getState().setCategories([
      {
        id: 'cat-zip',
        name: 'Compressed',
        extensions: ['zip'],
        domain_patterns: [],
        save_dir: '/downloads/compressed',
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
    ]);
  });

  it('New Download dialog supports URL history, category save_dir sync, Preview ZIP, Basic Auth, and custom headers', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    vi.spyOn(dispatchMod, 'requestIpcCommand').mockResolvedValue({
      seq: 1,
      type: 'remote_zip_preview_result',
      url: 'https://files.example.com/pkg.zip',
      total_bytes: 51200,
      entries: [
        {
          path: 'bin/adm',
          compressed_size: 20480,
          uncompressed_size: 40960,
          is_dir: false,
          crc32: 1,
        },
      ],
    } as never);

    useUiStore.getState().addUrlHistory('https://files.example.com/pkg.zip');
    useDialogsStore.getState().openAddDownload();

    const user = userEvent.setup();
    render(<DialogHost />);

    const dialog = screen.getByTestId('add-download-dialog');
    // Pick URL from persisted history dropdown
    await user.click(within(dialog).getByRole('button', { name: '历史链接' }));
    await user.click(
      within(screen.getByTestId('url-history-dropdown')).getByRole('button', {
        name: 'https://files.example.com/pkg.zip',
      }),
    );

    // Preview ZIP button appears for .zip URL and renders entries
    await user.click(within(dialog).getByRole('button', { name: '预览 ZIP' }));
    expect(await screen.findByText('bin/adm')).toBeInTheDocument();

    // Selecting Category syncs save_dir automatically
    await user.selectOptions(within(dialog).getByLabelText('分类'), 'cat-zip');
    expect(within(dialog).getByLabelText('保存目录')).toHaveValue('/downloads/compressed');

    // Expand Server Auth & Custom HTTP Headers
    await user.click(
      within(dialog).getByRole('button', { name: '服务器凭据与自定义 HTTP 请求头' }),
    );
    await user.type(within(dialog).getByLabelText('用户名'), 'alice');
    await user.type(within(dialog).getByLabelText('密码'), 's3cr3t');
    await user.type(
      within(dialog).getByLabelText('自定义请求头（每行 Key: Value）'),
      'X-Client: desktop',
    );

    await user.click(within(dialog).getByRole('button', { name: '开始下载' }));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'download_file',
        url: 'https://files.example.com/pkg.zip',
        save_dir: '/downloads/compressed',
        start_now: true,
        headers: {
          'X-Client': 'desktop',
          Authorization: encodeBasicAuthHeader('alice', 's3cr3t'),
        },
      }),
    );
  });

  it('Task Properties dialog echoes non-sensitive headers, relocates save_dir, updates flags, and triggers Address Refresh', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    useTasksStore.getState().setTaskList([makeTask('t-prop')]);
    useDialogsStore.getState().openTaskProperties('t-prop');

    const user = userEvent.setup();
    render(<DialogHost />);

    const dialog = screen.getByTestId('task-properties-dialog');
    expect(within(dialog).getByLabelText('保存目录')).toHaveValue('/downloads/old');
    expect(within(dialog).getByLabelText('自定义请求头（每行 Key: Value）')).toHaveValue(
      'X-Trace: abc-123',
    );

    // Trigger Address Refresh
    await user.click(within(dialog).getByRole('button', { name: '发起地址刷新' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'begin_address_refresh',
      task_id: 't-prop',
    });

    // Change save_dir & add header & toggle ignore_quota
    const dirInput = within(dialog).getByLabelText('保存目录');
    await user.clear(dirInput);
    await user.type(dirInput, '/downloads/relocated');
    const hdrInput = within(dialog).getByLabelText('自定义请求头（每行 Key: Value）');
    await user.type(hdrInput, '\nX-Extra: keep');
    await user.click(within(dialog).getByLabelText('忽略全局流量配额'));

    await user.click(within(dialog).getByRole('button', { name: '保存更改' }));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'update_task_properties',
        task_id: 't-prop',
        save_dir: '/downloads/relocated',
        headers: { 'X-Trace': 'abc-123', 'X-Extra': 'keep' },
        ignore_quota: true,
      }),
    );
  });

  it('Media Stream Probe dialog handles track selection and blocks DRM-protected streams', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const reqSpy = vi.spyOn(dispatchMod, 'requestIpcCommand').mockResolvedValueOnce({
      seq: 2,
      type: 'media_probe_result',
      result: {
        protocol: 'hls',
        manifest_url: 'https://video.example.com/master.m3u8',
        suggested_title: 'keynote.mp4',
        duration_secs: 3600,
        is_live: false,
        is_drm_protected: false,
        drm_systems: [],
        video_variants: [
          { id: 'v1080', kind: 'video', label: '1080p 60fps', bandwidth_bps: 6_000_000, is_default: true },
          { id: 'v720', kind: 'video', label: '720p 30fps', bandwidth_bps: 3_000_000, is_default: false },
        ],
        audio_tracks: [
          { id: 'a-en', kind: 'audio', label: 'English AAC', bandwidth_bps: 128_000, is_default: true },
        ],
        subtitle_tracks: [
          { id: 's-zh', kind: 'subtitle', label: 'Chinese VTT', bandwidth_bps: 0, is_default: false },
        ],
      },
    } as never);

    useDialogsStore.getState().openAddMedia();
    const user = userEvent.setup();
    render(<DialogHost />);

    const dialog = screen.getByTestId('add-media-dialog');
    await user.type(
      within(dialog).getByLabelText('流媒体清单地址 (HLS .m3u8 / DASH .mpd)'),
      'https://video.example.com/master.m3u8',
    );
    await user.click(within(dialog).getByRole('button', { name: '探测流媒体' }));
    expect(reqSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'probe_media',
        manifest_url: 'https://video.example.com/master.m3u8',
      }),
    );

    await screen.findByLabelText('视频清晰度轨道');
    await user.selectOptions(within(dialog).getByLabelText('视频清晰度轨道'), 'v720');
    await user.selectOptions(within(dialog).getByLabelText('外挂 / 内封字幕轨'), 's-zh');
    await user.selectOptions(within(dialog).getByLabelText('混流封装后端'), 'ffmpeg');
    await user.click(within(dialog).getByRole('button', { name: '开始下载流媒体' }));

    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'download_media',
        manifest_url: 'https://video.example.com/master.m3u8',
        remux_backend: 'ffmpeg',
        selection: {
          video_id: 'v720',
          audio_id: 'a-en',
          subtitle_id: 's-zh',
          audio_only: false,
        },
      }),
    );

    // Now test DRM blocked stream
    reqSpy.mockResolvedValueOnce({
      seq: 3,
      type: 'media_probe_result',
      result: {
        protocol: 'dash',
        manifest_url: 'https://drm.example.com/stream.mpd',
        suggested_title: 'protected.mp4',
        is_live: false,
        is_drm_protected: true,
        drm_systems: ['Widevine'],
        drm_message: 'Widevine CENC encrypted',
        video_variants: [],
        audio_tracks: [],
        subtitle_tracks: [],
      },
    } as never);

    act(() => {
      useDialogsStore.getState().openAddMedia();
    });
    const drmDialog = screen.getByTestId('add-media-dialog');
    await user.type(
      within(drmDialog).getByLabelText('流媒体清单地址 (HLS .m3u8 / DASH .mpd)'),
      'https://drm.example.com/stream.mpd',
    );
    await user.click(within(drmDialog).getByRole('button', { name: '探测流媒体' }));
    expect(await screen.findByTestId('media-drm-blocked')).toHaveTextContent('Widevine');
    expect(within(drmDialog).getByRole('button', { name: '开始下载流媒体' })).toBeDisabled();
  });

  it('Clipboard Batch Import extracts deduplicated URLs & submits batch_import_clipboard, and Duplicate URL modal resolves 4 ways', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    useDialogsStore.getState().openClipboardImport();

    const user = userEvent.setup();
    render(<DialogHost />);

    const clipDialog = screen.getByTestId('clipboard-import-dialog');
    const textarea = within(clipDialog).getByRole('textbox');
    await user.type(
      textarea,
      'https://a.example.com/1.zip\nhttps://a.example.com/1.zip\nhttps://b.example.com/2.zip',
    );
    expect(screen.getByTestId('clipboard-url-count')).toHaveTextContent('2');
    await user.click(within(clipDialog).getByLabelText('仅入队暂不自动开始'));
    await user.click(within(clipDialog).getByRole('button', { name: /批量导入任务/ }));

    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'batch_import_clipboard',
        queue_id: 'main',
        start_now: false,
      }),
    );

    // Duplicate URL 4-way modal triggered from incoming IPC event
    act(() => {
      dispatchIncomingEnvelope({
        seq: 99,
        type: 'duplicate_url_detected',
        pending_id: 'dup-42',
        url: 'https://a.example.com/1.zip',
        existing_task_id: 't-existing',
        existing_filename: '1.zip',
        existing_status: 'completed',
        existing_output_path: '/downloads/1.zip',
        suggested_filename: '1 (1).zip',
      });
    });

    const dupModal = screen.getByTestId('duplicate-url-modal');
    expect(dupModal).toHaveTextContent('1 (1).zip');
    expect(within(dupModal).getByRole('button', { name: '打开 / 定位已有任务' })).toBeInTheDocument();
    expect(within(dupModal).getByRole('button', { name: '重新下载并覆盖' })).toBeInTheDocument();
    expect(within(dupModal).getByRole('button', { name: '取消此次下载' })).toBeInTheDocument();
    await user.click(
      within(dupModal).getByRole('button', { name: '作为新任务自动编号下载' }),
    );
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'resolve_duplicate_url',
      pending_id: 'dup-42',
      action: 'download_as_new',
    });
    expect(screen.queryByTestId('duplicate-url-modal')).not.toBeInTheDocument();
  });
});
