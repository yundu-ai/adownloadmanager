import { useEffect, useMemo, useState } from 'react';
import { FolderOpen, Radio, ShieldAlert } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { requestIpcCommand, sendIpcCommand } from '@/ipc/dispatch';
import type {
  MediaProbeResultDto,
  MessageBody,
  RemuxBackendPreference,
} from '@/ipc/types';
import { formatBytes, formatDuration } from '@/lib/format';
import { parseHeadersText } from '@/lib/headers';
import { pickFolder } from '@/lib/tauriBridge';
import { useDialogsStore } from '@/stores/dialogs';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';

export function AddMediaDialog() {
  const { t } = useI18n();
  const open = useDialogsStore((s) => s.addMediaOpen);
  const close = useDialogsStore((s) => s.closeAddMedia);

  const queues = useQueuesStore((s) => s.queues);
  const settings = useSettingsStore((s) => s.settings);
  const downloadQueues = useMemo(
    () => queues.filter((q) => q.queue_type === 'download'),
    [queues],
  );

  const [manifestUrl, setManifestUrl] = useState('');
  const [headersText, setHeadersText] = useState('');
  const [probing, setProbing] = useState(false);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<MediaProbeResultDto | null>(null);

  const [filename, setFilename] = useState('');
  const [videoId, setVideoId] = useState('');
  const [audioId, setAudioId] = useState('');
  const [subtitleId, setSubtitleId] = useState('');
  const [audioOnly, setAudioOnly] = useState(false);
  const [remuxBackend, setRemuxBackend] = useState<RemuxBackendPreference>('auto');
  const [saveDir, setSaveDir] = useState('');
  const [queueId, setQueueId] = useState('main');
  const [startNow, setStartNow] = useState(true);

  useEffect(() => {
    if (!open) return;
    setManifestUrl('');
    setHeadersText('');
    setProbing(false);
    setProbeError(null);
    setProbeResult(null);
    setFilename('');
    setVideoId('');
    setAudioId('');
    setSubtitleId('');
    setAudioOnly(false);
    setRemuxBackend('auto');
    setSaveDir(settings?.download_dir ?? '');
    setQueueId(downloadQueues[0]?.queue_id ?? 'main');
    setStartNow(true);
  }, [open, settings?.download_dir, downloadQueues]);

  const handleProbe = async () => {
    const trimmed = manifestUrl.trim();
    if (!trimmed) return;
    setProbing(true);
    setProbeError(null);
    try {
      const reply = await requestIpcCommand<
        Extract<MessageBody, { type: 'media_probe_result' }>
      >({
        type: 'probe_media',
        manifest_url: trimmed,
        headers: parseHeadersText(headersText),
      });
      if (reply.type === 'media_probe_result') {
        const res = reply.result;
        setProbeResult(res);
        setFilename(res.suggested_title || '');
        const defaultVideo =
          res.video_variants.find((v) => v.is_default) ?? res.video_variants[0];
        const defaultAudio =
          res.audio_tracks.find((a) => a.is_default) ?? res.audio_tracks[0];
        const defaultSub = res.subtitle_tracks.find((s) => s.is_default);
        setVideoId(defaultVideo?.id ?? '');
        setAudioId(defaultAudio?.id ?? '');
        setSubtitleId(defaultSub?.id ?? '');
      }
    } catch (err) {
      setProbeError(err instanceof Error ? err.message : String(err));
    } finally {
      setProbing(false);
    }
  };

  const handleDownload = () => {
    if (!probeResult || probeResult.is_drm_protected) return;
    sendIpcCommand({
      type: 'download_media',
      manifest_url: probeResult.manifest_url || manifestUrl.trim(),
      filename: filename.trim() || null,
      headers: parseHeadersText(headersText),
      remux_backend: remuxBackend,
      selection: {
        video_id: audioOnly ? null : videoId || null,
        audio_id: audioId || null,
        subtitle_id: subtitleId || null,
        audio_only: audioOnly,
      },
      save_dir: saveDir.trim() || null,
      queue_id: queueId || null,
      start_now: startNow,
    });
    close();
  };

  return (
    <ModalDialog
      open={open}
      title={t.dialogs.addMediaTitle}
      onClose={close}
      maxWidth="md"
      testId="add-media-dialog"
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={close}>
            {t.dialogs.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={!probeResult || probeResult.is_drm_protected}
            onClick={handleDownload}
          >
            {probeResult?.is_live
              ? t.dialogs.startLiveRecording
              : t.dialogs.startMediaDownload}
          </Button>
        </>
      }
    >
      <div className="space-y-3.5 text-[12.5px]">
        {/* Phase 1: Manifest URL & Probe */}
        <div>
          <label htmlFor="media-manifest-url" className="mb-1 block font-medium text-[var(--fg-primary)]">
            {t.dialogs.manifestUrlLabel}
          </label>
          <div className="flex items-center gap-1.5">
            <Input
              id="media-manifest-url"
              value={manifestUrl}
              onChange={(e) => setManifestUrl(e.target.value)}
              placeholder={t.dialogs.manifestPlaceholder}
              className="flex-1"
              autoFocus
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={!manifestUrl.trim() || probing}
              onClick={() => void handleProbe()}
            >
              {probing ? t.dialogs.probingStream : t.dialogs.probeStream}
            </Button>
          </div>
          {probeError && (
            <p className="mt-1.5 text-[11.5px] text-[var(--status-danger)]">{probeError}</p>
          )}
        </div>

        <div>
          <label htmlFor="media-headers" className="mb-1 block text-[11.5px] text-[var(--fg-secondary)]">
            {t.dialogs.customHeadersLabel}
          </label>
          <textarea
            id="media-headers"
            rows={2}
            value={headersText}
            onChange={(e) => setHeadersText(e.target.value)}
            placeholder="Referer: https://example.com/"
            className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 text-[11.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
          />
        </div>

        {/* Phase 2: Probe Result */}
        {probeResult && (
          <div className="space-y-3 rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Badge variant="accent">{probeResult.protocol.toUpperCase()}</Badge>
                {probeResult.is_live ? (
                  <Badge variant="danger">
                    <Radio className="h-3 w-3" />
                    {t.dialogs.liveStreamBadge}
                  </Badge>
                ) : (
                  probeResult.duration_secs != null && (
                    <span className="num text-[11.5px] text-[var(--fg-secondary)]">
                      {formatDuration(probeResult.duration_secs)}
                    </span>
                  )
                )}
              </div>
            </div>

            {probeResult.is_drm_protected ? (
              <div
                data-testid="media-drm-blocked"
                className="rounded-[var(--radius-control)] border border-[var(--status-danger)] bg-red-500/10 p-3 text-[12px]"
              >
                <div className="flex items-center gap-1.5 font-semibold text-[var(--status-danger)]">
                  <ShieldAlert className="h-4 w-4 shrink-0" />
                  <span>{t.dialogs.drmBlockedTitle}</span>
                </div>
                <p className="mt-1 text-[var(--fg-secondary)]">
                  {probeResult.drm_message || t.dialogs.drmBlockedDesc}
                </p>
                {probeResult.drm_systems.length > 0 && (
                  <div className="mt-1.5 flex flex-wrap gap-1">
                    {probeResult.drm_systems.map((sys) => (
                      <Badge key={sys} variant="danger">
                        {sys}
                      </Badge>
                    ))}
                  </div>
                )}
              </div>
            ) : (
              <>
                <div>
                  <label htmlFor="media-filename" className="mb-1 block font-medium text-[var(--fg-primary)]">
                    {t.dialogs.filenameLabel}
                  </label>
                  <Input
                    id="media-filename"
                    value={filename}
                    onChange={(e) => setFilename(e.target.value)}
                  />
                </div>

                <label className="flex items-center gap-2 text-[12px] text-[var(--fg-primary)] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={audioOnly}
                    onChange={(e) => setAudioOnly(e.target.checked)}
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)] cursor-pointer"
                  />
                  <span>{t.dialogs.audioOnlyLabel}</span>
                </label>

                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <div>
                    <label htmlFor="media-video" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.videoVariantLabel}
                    </label>
                    <select
                      id="media-video"
                      disabled={audioOnly || probeResult.video_variants.length === 0}
                      value={videoId}
                      onChange={(e) => setVideoId(e.target.value)}
                      className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)] disabled:opacity-45"
                    >
                      {probeResult.video_variants.map((v) => (
                        <option key={v.id} value={v.id}>
                          {v.label}
                          {v.estimated_bytes ? ` (~${formatBytes(v.estimated_bytes)})` : ''}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div>
                    <label htmlFor="media-audio" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.audioTrackLabel}
                    </label>
                    <select
                      id="media-audio"
                      disabled={probeResult.audio_tracks.length === 0}
                      value={audioId}
                      onChange={(e) => setAudioId(e.target.value)}
                      className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)] disabled:opacity-45"
                    >
                      {probeResult.audio_tracks.length === 0 ? (
                        <option value="">Default / Muxed</option>
                      ) : (
                        probeResult.audio_tracks.map((a) => (
                          <option key={a.id} value={a.id}>
                            {a.label}
                          </option>
                        ))
                      )}
                    </select>
                  </div>

                  <div>
                    <label htmlFor="media-sub" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.subtitleTrackLabel}
                    </label>
                    <select
                      id="media-sub"
                      value={subtitleId}
                      onChange={(e) => setSubtitleId(e.target.value)}
                      className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)]"
                    >
                      <option value="">{t.dialogs.noSubtitle}</option>
                      {probeResult.subtitle_tracks.map((s) => (
                        <option key={s.id} value={s.id}>
                          {s.label}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div>
                    <label htmlFor="media-remux" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.remuxBackendLabel}
                    </label>
                    <select
                      id="media-remux"
                      value={remuxBackend}
                      onChange={(e) =>
                        setRemuxBackend(e.target.value as RemuxBackendPreference)
                      }
                      className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)]"
                    >
                      <option value="auto">{t.dialogs.remuxAuto}</option>
                      <option value="native">{t.dialogs.remuxNative}</option>
                      <option value="ffmpeg">{t.dialogs.remuxFfmpeg}</option>
                    </select>
                  </div>
                </div>

                {/* Save dir & Queue */}
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <div>
                    <label htmlFor="media-savedir" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.saveDirLabel}
                    </label>
                    <div className="flex items-center gap-1.5">
                      <Input
                        id="media-savedir"
                        value={saveDir}
                        onChange={(e) => setSaveDir(e.target.value)}
                        className="flex-1"
                      />
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={async () => {
                          const picked = await pickFolder({ defaultPath: saveDir || undefined });
                          if (picked) setSaveDir(picked);
                        }}
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  </div>

                  <div>
                    <label htmlFor="media-queue" className="mb-1 block text-[11.5px] font-medium text-[var(--fg-secondary)]">
                      {t.dialogs.queueLabel}
                    </label>
                    <select
                      id="media-queue"
                      value={queueId}
                      onChange={(e) => setQueueId(e.target.value)}
                      className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)]"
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
                </div>

                <label className="flex items-center gap-2 text-[12px] text-[var(--fg-secondary)] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={startNow}
                    onChange={(e) => setStartNow(e.target.checked)}
                    className="h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
                  />
                  <span>{t.dialogs.startNow}</span>
                </label>
              </>
            )}
          </div>
        )}
      </div>
    </ModalDialog>
  );
}
