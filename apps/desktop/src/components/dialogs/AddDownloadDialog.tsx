import { useEffect, useMemo, useState } from 'react';
import { ChevronDown, ChevronRight, FolderOpen } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import { encodeBasicAuthHeader, parseHeadersText } from '@/lib/headers';
import { isTauriRuntime, pickFolder } from '@/lib/tauriBridge';
import { useCategoriesStore } from '@/stores/categories';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useUiStore } from '@/stores/ui';
import { UrlInputField } from './UrlInputField';

export function AddDownloadDialog() {
  const { t } = useI18n();
  const open = useDialogsStore((s) => s.addDownloadOpen);
  const initialUrl = useDialogsStore((s) => s.addDownloadInitialUrl);
  const close = useDialogsStore((s) => s.closeAddDownload);

  const categories = useCategoriesStore((s) => s.categories);
  const queues = useQueuesStore((s) => s.queues);
  const settings = useSettingsStore((s) => s.settings);
  const addUrlHistory = useUiStore((s) => s.addUrlHistory);

  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );

  const [url, setUrl] = useState('');
  const [filename, setFilename] = useState('');
  const [categoryId, setCategoryId] = useState('');
  const [saveDir, setSaveDir] = useState('');
  const [queueId, setQueueId] = useState('main');
  const [startNow, setStartNow] = useState(true);
  const [maxConnections, setMaxConnections] = useState('8');
  const [speedLimitKbps, setSpeedLimitKbps] = useState('0');
  const [expectedChecksum, setExpectedChecksum] = useState('');
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [headersText, setHeadersText] = useState('');

  useEffect(() => {
    if (!open) return;
    setUrl(initialUrl);
    setFilename('');
    setCategoryId('');
    setSaveDir(settings?.download_dir ?? '');
    setQueueId(downloadQueues[0]?.queue_id ?? 'main');
    setStartNow(true);
    setMaxConnections(String(settings?.default_max_connections ?? 8));
    setSpeedLimitKbps('0');
    setExpectedChecksum('');
    setAdvancedOpen(false);
    setUsername('');
    setPassword('');
    setHeadersText('');
  }, [
    open,
    initialUrl,
    settings?.download_dir,
    settings?.default_max_connections,
    downloadQueues,
  ]);

  const handleCategoryChange = (nextCatId: string) => {
    setCategoryId(nextCatId);
    const matched = categories.find((c) => c.id === nextCatId);
    if (matched?.save_dir) {
      setSaveDir(matched.save_dir);
    } else if (!nextCatId && settings?.download_dir) {
      setSaveDir(settings.download_dir);
    }
  };

  const buildHeaders = (): Record<string, string> => {
    const parsed = parseHeadersText(headersText);
    if (username.trim()) {
      parsed.Authorization = encodeBasicAuthHeader(username.trim(), password);
    }
    return parsed;
  };

  const handleBrowseDir = async () => {
    const picked = await pickFolder({
      title: t.dialogs.saveDirLabel,
      defaultPath: saveDir || undefined,
    });
    if (picked) setSaveDir(picked);
  };

  const handleSubmit = (submitStartNow: boolean) => {
    const trimmedUrl = url.trim();
    if (!trimmedUrl) return;
    const conns = Math.max(1, Math.min(32, Math.floor(Number(maxConnections) || 8)));
    const kbps = Math.max(0, Math.floor(Number(speedLimitKbps) || 0));

    sendIpcCommand({
      type: 'download_file',
      url: trimmedUrl,
      filename: filename.trim() || null,
      save_dir: saveDir.trim() || null,
      queue_id: queueId || null,
      start_now: submitStartNow,
      max_connections: conns,
      speed_limit_bps: kbps > 0 ? kbps * 1024 : null,
      expected_checksum: expectedChecksum.trim() || null,
      headers: buildHeaders(),
    });
    addUrlHistory(trimmedUrl);
    close();
  };

  return (
    <ModalDialog
      open={open}
      title={t.dialogs.addDownloadTitle}
      onClose={close}
      maxWidth="md"
      testId="add-download-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={!url.trim()}
            onClick={() => handleSubmit(false)}
          >
            {t.dialogs.submitQueueLater}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={!url.trim()}
            onClick={() => handleSubmit(startNow)}
          >
            {startNow ? t.dialogs.submitDownload : t.dialogs.submitQueueLater}
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-[12.5px]">
        <UrlInputField url={url} onChangeUrl={setUrl} getHeaders={buildHeaders} />

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="add-dl-filename" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.filenameLabel}
            </label>
            <Input
              id="add-dl-filename"
              value={filename}
              onChange={(e) => setFilename(e.target.value)}
              placeholder={t.dialogs.filenamePlaceholder}
            />
          </div>

          <div>
            <label htmlFor="add-dl-category" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.categoryLabel}
            </label>
            <select
              id="add-dl-category"
              value={categoryId}
              onChange={(e) => handleCategoryChange(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
            >
              <option value="">{t.dialogs.categoryAuto}</option>
              {categories.map((cat) => (
                <option key={cat.id} value={cat.id}>
                  {cat.name}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div>
          <label htmlFor="add-dl-savedir" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.saveDirLabel}
          </label>
          <div className="flex items-center gap-1.5">
            <Input
              id="add-dl-savedir"
              value={saveDir}
              onChange={(e) => setSaveDir(e.target.value)}
              placeholder={t.dialogs.saveDirPlaceholder}
              className="flex-1"
            />
            <Button
              variant="secondary"
              size="sm"
              title={!isTauriRuntime() ? t.dialogs.browseFallbackHint : undefined}
              onClick={() => void handleBrowseDir()}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              {t.dialogs.browse}
            </Button>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="add-dl-queue" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.queueLabel}
            </label>
            <select
              id="add-dl-queue"
              value={queueId}
              onChange={(e) => setQueueId(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
            >
              {downloadQueues.length === 0 ? (
                <option value="main">Main Queue</option>
              ) : (
                downloadQueues.map((q) => (
                  <option key={q.queue_id} value={q.queue_id}>
                    {q.name}
                  </option>
                ))
              )}
            </select>
          </div>

          <div>
            <span className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.startModeLabel}
            </span>
            <div className="flex h-8 items-center gap-3">
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="add-dl-start"
                  checked={startNow}
                  onChange={() => setStartNow(true)}
                  className="accent-[var(--accent-brand)]"
                />
                <span>{t.dialogs.startNow}</span>
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  name="add-dl-start"
                  checked={!startNow}
                  onChange={() => setStartNow(false)}
                  className="accent-[var(--accent-brand)]"
                />
                <span>{t.dialogs.downloadLater}</span>
              </label>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div>
            <label htmlFor="add-dl-conns" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.maxConnectionsLabel}
            </label>
            <Input
              id="add-dl-conns"
              type="number"
              min={1}
              max={32}
              value={maxConnections}
              onChange={(e) => setMaxConnections(e.target.value)}
              className="num"
            />
          </div>
          <div>
            <label htmlFor="add-dl-speed" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.speedLimitKbpsLabel}
            </label>
            <Input
              id="add-dl-speed"
              type="number"
              min={0}
              value={speedLimitKbps}
              onChange={(e) => setSpeedLimitKbps(e.target.value)}
              className="num"
            />
          </div>
          <div>
            <label htmlFor="add-dl-checksum" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.expectedChecksumLabel}
            </label>
            <Input
              id="add-dl-checksum"
              value={expectedChecksum}
              onChange={(e) => setExpectedChecksum(e.target.value)}
              placeholder="sha256:..."
              className="num"
            />
          </div>
        </div>

        <div className="rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          <button
            type="button"
            aria-expanded={advancedOpen}
            onClick={() => setAdvancedOpen((o) => !o)}
            className="flex w-full items-center gap-1.5 px-3 py-2 text-left font-medium text-[var(--fg-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            {advancedOpen ? (
              <ChevronDown className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            ) : (
              <ChevronRight className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
            )}
            <span>{t.dialogs.advancedAuthHeaders}</span>
          </button>

          {advancedOpen && (
            <div className="space-y-2.5 border-t border-[var(--border-subtle)] p-3">
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                <div>
                  <label htmlFor="add-dl-user" className="mb-1 block text-[11.5px] text-[var(--fg-secondary)]">
                    {t.dialogs.usernameLabel}
                  </label>
                  <Input
                    id="add-dl-user"
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    autoComplete="off"
                  />
                </div>
                <div>
                  <label htmlFor="add-dl-pass" className="mb-1 block text-[11.5px] text-[var(--fg-secondary)]">
                    {t.dialogs.passwordLabel}
                  </label>
                  <Input
                    id="add-dl-pass"
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    autoComplete="off"
                  />
                </div>
              </div>

              <div>
                <label htmlFor="add-dl-headers" className="mb-1 block text-[11.5px] text-[var(--fg-secondary)]">
                  {t.dialogs.customHeadersLabel}
                </label>
                <textarea
                  id="add-dl-headers"
                  rows={3}
                  value={headersText}
                  onChange={(e) => setHeadersText(e.target.value)}
                  placeholder={t.dialogs.customHeadersPlaceholder}
                  className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 text-[11.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
                />
              </div>
            </div>
          )}
        </div>
      </div>
    </ModalDialog>
  );
}
