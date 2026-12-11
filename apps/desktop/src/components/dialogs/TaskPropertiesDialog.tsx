import { useEffect, useState } from 'react';
import { FolderOpen, RefreshCw, XCircle } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import {
  extractParentDir,
  isActiveTaskStatus,
  isCompletedTaskStatus,
} from '@/lib/format';
import {
  encodeBasicAuthHeader,
  parseHeadersText,
  serializeHeadersText,
} from '@/lib/headers';
import { pickFolder } from '@/lib/tauriBridge';
import { useDialogsStore } from '@/stores/dialogs';
import { useTasksStore } from '@/stores/tasks';

export function TaskPropertiesDialog() {
  const { t } = useI18n();
  const taskId = useDialogsStore((s) => s.propertiesTaskId);
  const close = useDialogsStore((s) => s.closeTaskProperties);
  const task = useTasksStore((s) => (taskId ? s.byId[taskId] : undefined));

  const [url, setUrl] = useState('');
  const [filename, setFilename] = useState('');
  const [saveDir, setSaveDir] = useState('');
  const [referer, setReferer] = useState('');
  const [description, setDescription] = useState('');
  const [headersText, setHeadersText] = useState('');
  const [authUser, setAuthUser] = useState('');
  const [authPass, setAuthPass] = useState('');
  const [speedLimitKbps, setSpeedLimitKbps] = useState('0');
  const [expectedChecksum, setExpectedChecksum] = useState('');
  const [ignoreQuota, setIgnoreQuota] = useState(false);
  const [forceSync, setForceSync] = useState(false);

  useEffect(() => {
    if (!task) return;
    setUrl(task.url);
    setFilename(task.filename);
    setSaveDir(extractParentDir(task.output_path));
    setReferer(task.referer ?? '');
    setDescription(task.description ?? '');
    setHeadersText(serializeHeadersText(task.headers ?? {}, { excludeReferer: true }));
    setAuthUser('');
    setAuthPass('');
    setSpeedLimitKbps(
      task.speed_limit_bps && task.speed_limit_bps > 0
        ? String(Math.round(task.speed_limit_bps / 1024))
        : '0',
    );
    setExpectedChecksum(task.expected_checksum ?? '');
    setIgnoreQuota(Boolean(task.ignore_quota));
    setForceSync(Boolean(task.force_sync_without_validator));
  }, [task?.task_id]);

  if (!taskId || !task) return null;

  const isActive = isActiveTaskStatus(task.status);
  const isCompleted = isCompletedTaskStatus(task.status);
  const originalDir = extractParentDir(task.output_path);

  const handleSave = () => {
    const parsedHeaders = parseHeadersText(headersText);
    if (authUser.trim()) {
      parsedHeaders.Authorization = encodeBasicAuthHeader(authUser.trim(), authPass);
    }
    const kbps = Math.max(0, Math.floor(Number(speedLimitKbps) || 0));
    const dirChanged = saveDir.trim() !== originalDir;

    sendIpcCommand({
      type: 'update_task_properties',
      task_id: task.task_id,
      url: url.trim() || null,
      filename: filename.trim() || null,
      save_dir: dirChanged && saveDir.trim() ? saveDir.trim() : null,
      referer,
      description,
      headers: parsedHeaders,
      speed_limit_bps: kbps > 0 ? kbps * 1024 : 0,
      expected_checksum: expectedChecksum.trim(),
      ignore_quota: ignoreQuota,
      force_sync_without_validator: forceSync,
    });
    close();
  };

  return (
    <ModalDialog
      open={Boolean(taskId)}
      title={t.dialogs.propertiesTitle}
      onClose={close}
      maxWidth="md"
      testId="task-properties-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button variant="primary" size="sm" onClick={handleSave}>
            {t.dialogs.save}
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-[12.5px]">
        <div>
          <label htmlFor="prop-url" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.urlLabel}
          </label>
          <Input id="prop-url" value={url} onChange={(e) => setUrl(e.target.value)} />
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="prop-filename" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.table.name}
            </label>
            <Input
              id="prop-filename"
              value={filename}
              disabled={isActive}
              onChange={(e) => setFilename(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor="prop-speed" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.dialogs.speedLimitKbpsLabel}
            </label>
            <Input
              id="prop-speed"
              type="number"
              min={0}
              value={speedLimitKbps}
              onChange={(e) => setSpeedLimitKbps(e.target.value)}
              className="num"
            />
          </div>
        </div>

        <div>
          <label htmlFor="prop-savedir" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.saveDirLabel}
          </label>
          <div className="flex items-center gap-1.5">
            <Input
              id="prop-savedir"
              value={saveDir}
              disabled={isActive}
              onChange={(e) => setSaveDir(e.target.value)}
              className="flex-1"
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={isActive}
              onClick={async () => {
                const picked = await pickFolder({ defaultPath: saveDir || undefined });
                if (picked) setSaveDir(picked);
              }}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              {t.dialogs.browse}
            </Button>
          </div>
          {isActive && (
            <p className="mt-1 text-[11px] text-[var(--status-warning)]">
              {t.dialogs.relocateActiveHint}
            </p>
          )}
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor="prop-referer" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.table.referer}
            </label>
            <Input
              id="prop-referer"
              value={referer}
              onChange={(e) => setReferer(e.target.value)}
            />
          </div>
          <div>
            <label htmlFor="prop-desc" className="mb-1 block font-medium text-[var(--fg-primary)]">
              {t.table.description}
            </label>
            <Input
              id="prop-desc"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </div>
        </div>

        {/* Non-sensitive custom HTTP headers roundtrip */}
        <div>
          <label htmlFor="prop-headers" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.customHeadersLabel}
          </label>
          <textarea
            id="prop-headers"
            rows={3}
            value={headersText}
            onChange={(e) => setHeadersText(e.target.value)}
            placeholder={t.dialogs.customHeadersPlaceholder}
            className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 text-[11.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
          />
          <p className="mt-1 text-[11px] text-[var(--fg-muted)]">
            {t.dialogs.headersPreserveHint}
          </p>
        </div>

        {/* Optional Server Auth override */}
        <div className="rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
          <div className="mb-1.5 text-[11px] text-[var(--fg-muted)]">
            {t.dialogs.authOverrideHint}
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Input
              aria-label={t.dialogs.usernameLabel}
              placeholder={t.dialogs.usernameLabel}
              value={authUser}
              onChange={(e) => setAuthUser(e.target.value)}
              autoComplete="off"
            />
            <Input
              aria-label={t.dialogs.passwordLabel}
              type="password"
              placeholder={t.dialogs.passwordLabel}
              value={authPass}
              onChange={(e) => setAuthPass(e.target.value)}
              autoComplete="off"
            />
          </div>
        </div>

        <div>
          <label htmlFor="prop-checksum" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.expectedChecksumLabel}
          </label>
          <Input
            id="prop-checksum"
            value={expectedChecksum}
            onChange={(e) => setExpectedChecksum(e.target.value)}
            placeholder="sha256:..."
            className="num"
          />
        </div>

        <div className="space-y-2 pt-1">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={ignoreQuota}
              onChange={(e) => setIgnoreQuota(e.target.checked)}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
            <span>{t.inspector.ignoreQuotaLabel}</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={forceSync}
              onChange={(e) => setForceSync(e.target.checked)}
              className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
            />
            <span>{t.dialogs.forceSyncLabel}</span>
          </label>
        </div>

        {/* Address Refresh Trigger for unfinished tasks */}
        {!isCompleted && (
          <div className="flex items-center justify-between rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2">
            <span className="text-[12px] font-medium text-[var(--fg-primary)]">
              {t.dialogs.addressRefreshSection}
            </span>
            {task.awaiting_address_refresh ? (
              <Button
                variant="outline"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'cancel_address_refresh',
                    task_id: task.task_id,
                  })
                }
              >
                <XCircle className="h-3.5 w-3.5 text-[var(--status-warning)]" />
                {t.dialogs.cancelAddressRefresh}
              </Button>
            ) : (
              <Button
                variant="secondary"
                size="xs"
                onClick={() =>
                  sendIpcCommand({
                    type: 'begin_address_refresh',
                    task_id: task.task_id,
                  })
                }
              >
                <RefreshCw className="h-3.5 w-3.5" />
                {t.dialogs.startAddressRefresh}
              </Button>
            )}
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
