import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import * as dispatchMod from '@/ipc/dispatch';
import { dispatchIncomingEnvelope } from '@/ipc/dispatch';
import * as bridgeMod from '@/lib/tauriBridge';
import { useQueuesStore } from '@/stores/queues';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import { useWindowsStore } from '@/stores/windows';
import { CompleteWindow } from '@/windows/CompleteWindow';
import { DropTargetWindow } from '@/windows/DropTargetWindow';
import { OfferWindow } from '@/windows/OfferWindow';
import { ProgressWindow } from '@/windows/ProgressWindow';
import { parseWindowRoute } from '@/windows/router';
import { makeOffer, makeTask, resetAndSeedWindowStores } from '@/windows/testFixtures';

describe('Ticket 15 Independent Native Windows (Offer / Drop Target / Progress / Complete)', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetAndSeedWindowStores();
  });

  it('parses URL query routes for all 4 independent child windows and main shell', () => {
    expect(parseWindowRoute('')).toEqual({ kind: 'main' });
    expect(parseWindowRoute('?window=offer&offerId=abc-1')).toEqual({
      kind: 'offer',
      offerId: 'abc-1',
    });
    expect(parseWindowRoute('?window=drop')).toEqual({ kind: 'drop' });
    expect(parseWindowRoute('?window=progress&taskId=t-9')).toEqual({
      kind: 'progress',
      taskId: 't-9',
    });
    expect(parseWindowRoute('?window=complete&taskId=t-9')).toEqual({
      kind: 'complete',
      taskId: 't-9',
    });
  });

  it('OfferWindow shows prefetch buffer, updates saveDir on category change, previews ZIP, submits Start Now / Download Later / Reject, and handles inline Duplicate URL', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    vi.spyOn(dispatchMod, 'requestIpcCommand').mockResolvedValue({
      seq: 1,
      type: 'remote_zip_preview_result',
      url: 'https://cdn.example.com/releases/package.zip',
      total_bytes: 20_000_000,
      entries: [
        {
          path: 'bin/adm-cli',
          compressed_size: 4_000_000,
          uncompressed_size: 9_000_000,
          is_dir: false,
          crc32: 42,
        },
      ],
    } as never);

    useQueuesStore.getState().setPendingOffers([makeOffer()]);
    const user = userEvent.setup();
    const { rerender } = render(<OfferWindow offerId="offer-1" />);

    const win = screen.getByTestId('offer-window');
    expect(screen.getByTestId('offer-prefetch-progress')).toHaveTextContent('预拉取中');
    expect(win).toHaveTextContent('支持断点续传');

    await user.click(within(win).getByRole('button', { name: '预览 ZIP' }));
    expect(await within(win).findByText('bin/adm-cli')).toBeInTheDocument();

    await user.selectOptions(within(win).getByLabelText('分类'), 'Video');
    expect(within(win).getByLabelText('保存目录')).toHaveValue('/downloads/video');

    const nameInput = within(win).getByLabelText('自定义文件名（可选）');
    await user.clear(nameInput);
    await user.type(nameInput, 'custom-pack.zip');
    await user.selectOptions(within(win).getByLabelText('目标队列'), 'night');
    await user.selectOptions(within(win).getByLabelText('同名文件冲突策略'), 'overwrite');
    await user.type(within(win).getByLabelText('任务说明（可选）'), 'Release archive');
    await user.type(within(win).getByLabelText('预期校验和（可选）'), 'sha256:abcd');

    await user.click(within(win).getByRole('button', { name: '立即开始' }));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'respond_download_offer',
        offer_id: 'offer-1',
        action: 'start_now',
        filename: 'custom-pack.zip',
        category: 'Video',
        save_dir: '/downloads/video',
        queue_id: 'night',
        conflict_policy: 'overwrite',
        description: 'Release archive',
        expected_checksum: 'sha256:abcd',
      }),
    );

    sendSpy.mockClear();
    act(() => {
      useQueuesStore.getState().setPendingOffers([
        makeOffer({ offer_id: 'offer-2', prefetch_status: 'buffered' }),
      ]);
    });
    rerender(<OfferWindow offerId="offer-2" />);
    expect(screen.getByTestId('offer-prefetch-progress')).toHaveTextContent('已缓冲就绪');
    await user.click(screen.getByRole('button', { name: '稍后下载' }));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'respond_download_offer',
        offer_id: 'offer-2',
        action: 'download_later',
      }),
    );

    sendSpy.mockClear();
    act(() => {
      useQueuesStore.getState().setPendingOffers([makeOffer({ offer_id: 'offer-3' })]);
    });
    rerender(<OfferWindow offerId="offer-3" />);
    await user.click(screen.getByRole('button', { name: '取消' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'respond_download_offer',
      offer_id: 'offer-3',
      action: 'reject',
    });

    sendSpy.mockClear();
    act(() => {
      dispatchIncomingEnvelope({
        seq: 55,
        type: 'duplicate_url_detected',
        pending_id: 'offer-dup',
        url: 'https://cdn.example.com/releases/package.zip',
        existing_task_id: 't-old',
        existing_filename: 'package.zip',
        existing_status: 'completed',
        existing_output_path: '/downloads/compressed/package.zip',
        suggested_filename: 'package (1).zip',
      });
    });
    rerender(<OfferWindow offerId="offer-dup" />);
    const dupPanel = screen.getByTestId('offer-duplicate-panel');
    expect(dupPanel).toHaveTextContent('package (1).zip');
    await user.click(within(dupPanel).getByRole('button', { name: '重新下载并覆盖' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'resolve_duplicate_url',
      pending_id: 'offer-dup',
      action: 'overwrite_existing',
    });
  });

  it('DropTargetWindow captures browser dragged links, dropped .url/.webloc/.txt files, pasted URLs, and context menu actions', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const focusSpy = vi.spyOn(bridgeMod, 'focusMainWindow').mockResolvedValue();
    const onClose = vi.fn();

    render(<DropTargetWindow onClose={onClose} />);
    const dropZone = screen.getByTestId('drop-target-window');

    fireEvent.drop(dropZone, {
      dataTransfer: {
        getData: (type: string) =>
          type === 'text/uri-list' ? 'https://browser.example.com/release.tar.gz' : '',
        files: [],
      },
    });
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'offer_download',
      browser_download_id: null,
      url: 'https://browser.example.com/release.tar.gz',
    });

    sendSpy.mockClear();
    const urlFile = new File(
      ['[InternetShortcut]\r\nURL=https://shortcut.example.com/tool.zip\r\n'],
      'tool.url',
      { type: 'text/plain' },
    );
    const weblocFile = new File(
      ['<plist><dict><key>URL</key><string>https://mac.example.com/video.mp4</string></dict></plist>'],
      'clip.webloc',
      { type: 'application/xml' },
    );
    const txtFile = new File(['https://list.example.com/doc.pdf'], 'links.txt', {
      type: 'text/plain',
    });
    fireEvent.drop(dropZone, {
      dataTransfer: {
        getData: () => '',
        files: [urlFile, weblocFile, txtFile],
      },
    });
    await screen.findByText('+3 条已捕获');
    expect(sendSpy).toHaveBeenCalledTimes(3);
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'offer_download',
      browser_download_id: null,
      url: 'https://shortcut.example.com/tool.zip',
    });
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'offer_download',
      browser_download_id: null,
      url: 'https://mac.example.com/video.mp4',
    });
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'offer_download',
      browser_download_id: null,
      url: 'https://list.example.com/doc.pdf',
    });

    sendSpy.mockClear();
    fireEvent.paste(dropZone, {
      clipboardData: { getData: () => 'https://pasted.example.com/archive.7z' },
    });
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'offer_download',
      browser_download_id: null,
      url: 'https://pasted.example.com/archive.7z',
    });

    const user = userEvent.setup();
    fireEvent.contextMenu(dropZone, { clientX: 50, clientY: 50 });
    await user.click(
      within(screen.getByTestId('drop-target-menu')).getByRole('menuitem', {
        name: '显示主窗口',
      }),
    );
    expect(focusSpy).toHaveBeenCalledTimes(1);

    fireEvent.contextMenu(dropZone, { clientX: 50, clientY: 50 });
    await user.click(
      within(screen.getByTestId('drop-target-menu')).getByRole('menuitem', {
        name: '隐藏拖放篮',
      }),
    );
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('ProgressWindow updates window title, displays SegmentBar, toggles connection details & always-on-top, sets speed limit, and stops Live Recording', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const titleSpy = vi.spyOn(bridgeMod, 'setWindowTitle').mockResolvedValue();
    const topSpy = vi.spyOn(bridgeMod, 'setAlwaysOnTop').mockResolvedValue();

    useTasksStore.getState().setTaskList([
      makeTask('t-prog'),
      makeTask('t-live', {
        filename: 'concert-live.mp4',
        status: 'recording',
        is_live_recording: true,
        recorded_duration_secs: 125,
        downloaded_bytes: 18_000_000,
        total_bytes: null,
        segments: [],
      }),
    ]);

    const user = userEvent.setup();
    const { rerender } = render(<ProgressWindow taskId="t-prog" standalone />);

    expect(titleSpy).toHaveBeenCalledWith('40% — video-4k.mp4');
    expect(screen.getByTestId('inspector-segment-bar')).toBeInTheDocument();
    expect(screen.getByTestId('inspector-connections')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '收起连接详情' }));
    expect(screen.queryByTestId('inspector-connections')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '展开连接详情' }));
    expect(screen.getByTestId('inspector-connections')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '窗口置顶' }));
    expect(topSpy).toHaveBeenCalledWith(true);

    await user.click(
      screen.getByLabelText('单任务限速 (KB/s)', { selector: 'input[type="checkbox"]' }),
    );
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'set_task_speed_limit',
      task_id: 't-prog',
      rate_bps: 512 * 1024,
    });

    await user.click(screen.getByRole('button', { name: '暂停' }));
    expect(sendSpy).toHaveBeenCalledWith({ type: 'cancel_task', task_id: 't-prog' });

    rerender(<ProgressWindow taskId="t-live" standalone />);
    expect(titleSpy).toHaveBeenCalledWith('LIVE — concert-live.mp4');
    const liveCard = screen.getByTestId('progress-live-banner');
    expect(liveCard).toHaveTextContent('2m 05s');
    await user.click(within(liveCard).getByRole('button', { name: '停止并保存' }));
    expect(sendSpy).toHaveBeenCalledWith({ type: 'stop_live_recording', task_id: 't-live' });
  });

  it('CompleteWindow triggers Open File, Open With, Reveal in Folder, draggable file handle DownloadURL, and opens automatically unless disabled', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const openWithSpy = vi.spyOn(bridgeMod, 'openFileWithSystem').mockResolvedValue(true);
    const dragSpy = vi.spyOn(bridgeMod, 'startFileDrag').mockResolvedValue(null);

    useTasksStore.getState().setTaskList([
      makeTask('t-done', {
        status: 'downloading',
        checksum_status: 'verified',
        actual_checksum: 'abcdef123456',
      }),
    ]);

    act(() => {
      dispatchIncomingEnvelope({
        seq: 77,
        type: 'task_progress',
        task_id: 't-done',
        url: 'https://cdn.example.com/video-4k.mp4',
        filename: 'video-4k.mp4',
        output_path: '/downloads/video/video-4k.mp4',
        downloaded_bytes: 100_000_000,
        total_bytes: 100_000_000,
        speed_bps: 0,
        active_workers: 0,
        total_splits: 2,
        status: 'completed',
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: [],
      });
    });
    expect(useWindowsStore.getState().openCompleteIds).toContain('t-done');

    const user = userEvent.setup();
    render(<CompleteWindow taskId="t-done" />);

    const win = screen.getByTestId('complete-window');
    expect(win).toHaveTextContent('video-4k.mp4');
    expect(win).toHaveTextContent('/downloads/video/video-4k.mp4');
    expect(win).toHaveTextContent('校验通过');

    await user.click(within(win).getByRole('button', { name: '打开文件' }));
    expect(sendSpy).toHaveBeenCalledWith({ type: 'open_task_file', task_id: 't-done' });

    await user.click(within(win).getByRole('button', { name: '打开方式…' }));
    expect(openWithSpy).toHaveBeenCalledWith('/downloads/video/video-4k.mp4');

    await user.click(within(win).getByRole('button', { name: '打开所在目录' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'reveal_task_in_folder',
      task_id: 't-done',
    });

    const setData = vi.fn();
    fireEvent.dragStart(screen.getByTestId('complete-file-drag-handle'), {
      dataTransfer: { effectAllowed: 'none', setData },
    });
    expect(setData).toHaveBeenCalledWith(
      'DownloadURL',
      'video/mp4:video-4k.mp4:file:///downloads/video/video-4k.mp4',
    );
    expect(setData).toHaveBeenCalledWith(
      'text/uri-list',
      'file:///downloads/video/video-4k.mp4',
    );
    expect(setData).toHaveBeenCalledWith('text/plain', '/downloads/video/video-4k.mp4');
    expect(dragSpy).toHaveBeenCalledWith('/downloads/video/video-4k.mp4');

    await user.click(within(win).getByLabelText('下载完成时显示独立完成窗口'));
    expect(useUiStore.getState().showCompleteWindow).toBe(false);
    act(() => {
      useTasksStore.getState().setTaskList([makeTask('t-done-2', { status: 'downloading' })]);
      dispatchIncomingEnvelope({
        seq: 78,
        type: 'task_progress',
        task_id: 't-done-2',
        url: 'https://cdn.example.com/2.mp4',
        filename: '2.mp4',
        output_path: '/downloads/2.mp4',
        downloaded_bytes: 100,
        total_bytes: 100,
        speed_bps: 0,
        active_workers: 0,
        total_splits: 1,
        status: 'completed',
        is_live_recording: false,
        recorded_duration_secs: 0,
        segments: [],
      });
    });
    expect(useWindowsStore.getState().openCompleteIds).not.toContain('t-done-2');
  });

  it('routes standalone child window via App windowRoute and toggles Drop Target from TopBar in browser mode', async () => {
    const user = userEvent.setup();
    const { unmount } = render(<App autoConnect={false} windowRoute={{ kind: 'drop' }} />);
    expect(screen.getByTestId('drop-target-window')).toBeInTheDocument();
    expect(screen.queryByTestId('sidebar')).not.toBeInTheDocument();
    unmount();

    render(<App autoConnect={false} windowRoute={{ kind: 'main' }} />);
    expect(screen.queryByTestId('drop-target-window')).not.toBeInTheDocument();
    await user.click(screen.getByTestId('topbar-drop-target-toggle'));
    expect(screen.getByTestId('drop-target-window')).toBeInTheDocument();
  });
});
