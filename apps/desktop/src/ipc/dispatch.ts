import type { Envelope, MessageBody } from './types';
import { AdmWsClient } from './wsClient';
import {
  focusMainWindow,
  syncCloseToTray,
  syncTaskbarProgress,
} from '@/lib/tauriBridge';
import { isActiveTaskStatus } from '@/lib/format';
import { useCategoriesStore } from '@/stores/categories';
import { useConnectionStore } from '@/stores/connection';
import { useGrabberStore } from '@/stores/grabber';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { computeAggregateProgress, useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';
import {
  closeDropTargetHost,
  launchCompleteWindow,
  launchDropTargetWindow,
  launchOfferWindow,
  launchProgressWindow,
  useWindowsStore,
} from '@/stores/windows';
import { isMainWindowRoute } from '@/windows/router';

let sharedClient: AdmWsClient | null = null;
let lastTaskbarSyncAt = 0;

function updateTaskbarFromTasks(force = false): void {
  const now = Date.now();
  if (!force && now - lastTaskbarSyncAt < 250) return;
  lastTaskbarSyncAt = now;

  const { byId, order } = useTasksStore.getState();
  const agg = computeAggregateProgress(byId, order);
  if (agg.activeCount > 0) {
    if (agg.overallProgress !== null) {
      void syncTaskbarProgress(agg.overallProgress, 'normal');
    } else {
      void syncTaskbarProgress(null, 'indeterminate');
    }
  } else if (agg.hasError) {
    void syncTaskbarProgress(1, 'error');
  } else if (agg.hasPausedOnly) {
    void syncTaskbarProgress(null, 'paused');
  } else {
    void syncTaskbarProgress(null, 'none');
  }
}

export function dispatchIncomingEnvelope(
  env: Envelope,
  client?: Pick<AdmWsClient, 'send' | 'isOpen'>,
): void {
  switch (env.type) {
    case 'task_list':
      useTasksStore.getState().setTaskList(env.tasks);
      updateTaskbarFromTasks(true);
      break;

    case 'task_progress': {
      const prevTask = useTasksStore.getState().byId[env.task_id];
      const prevStatus = prevTask?.status.toLowerCase() ?? null;
      const nextStatus = env.status.toLowerCase();

      const needsRefresh = useTasksStore.getState().patchTaskProgress({
        task_id: env.task_id,
        url: env.url,
        filename: env.filename,
        output_path: env.output_path,
        downloaded_bytes: env.downloaded_bytes,
        total_bytes: env.total_bytes,
        speed_bps: env.speed_bps,
        active_workers: env.active_workers,
        total_splits: env.total_splits,
        status: env.status,
        is_live_recording: env.is_live_recording,
        recorded_duration_secs: env.recorded_duration_secs,
        segments: env.segments,
      });
      updateTaskbarFromTasks(false);

      if (isMainWindowRoute()) {
        const settings = useSettingsStore.getState().settings;
        const ui = useUiStore.getState();

        if (
          settings?.auto_open_progress_window &&
          isActiveTaskStatus(env.status) &&
          useWindowsStore.getState().markAutoOpenedProgress(env.task_id)
        ) {
          void launchProgressWindow(env.task_id, {
            minimized: ui.startProgressMinimized,
          });
        }

        if (
          prevStatus !== null &&
          prevStatus !== 'completed' &&
          nextStatus === 'completed' &&
          ui.showCompleteWindow &&
          !(settings?.silent_download_mode ?? false)
        ) {
          void launchCompleteWindow(env.task_id);
        }
      }

      if (needsRefresh && client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;
    }

    case 'checksum_result':
      useTasksStore.getState().patchTaskChecksum(env.task_id, env.actual, env.status);
      break;

    case 'address_refresh_started':
      useTasksStore.getState().patchTaskAddressRefresh(env.task_id, true);
      break;

    case 'address_refresh_ended':
      useTasksStore.getState().patchTaskAddressRefresh(env.task_id, false);
      if (client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;

    case 'queue_list':
      useQueuesStore.getState().setQueues(env.queues);
      break;

    case 'quota_status':
      useQueuesStore.getState().setQuota({
        enabled: env.enabled,
        used_bytes: env.used_bytes,
        limit_bytes: env.limit_bytes,
        remaining_bytes: env.remaining_bytes,
        window_secs: env.window_secs,
        reset_in_secs: env.reset_in_secs,
        quota_paused_task_ids: env.quota_paused_task_ids ?? [],
      });
      break;

    case 'power_action_countdown':
      if (env.remaining_secs === 0) {
        useQueuesStore.getState().setPowerCountdown(null);
      } else {
        useQueuesStore.getState().setPowerCountdown({
          countdown_id: env.countdown_id,
          source: env.source,
          action: env.action,
          remaining_secs: env.remaining_secs,
        });
      }
      break;

    case 'power_action_cancelled':
      useQueuesStore.getState().cancelPowerCountdown(env.countdown_id);
      break;

    case 'sync_queue_event':
      useQueuesStore.getState().addSyncEvent({
        queue_id: env.queue_id,
        task_id: env.task_id,
        outcome: env.outcome,
        message: env.message,
      });
      break;

    case 'category_list':
      useCategoriesStore.getState().setCategories(env.categories);
      break;

    case 'settings_snapshot':
    case 'settings_updated': {
      const prevDropEnabled =
        useSettingsStore.getState().settings?.drop_target_enabled ?? false;
      useSettingsStore.getState().setSettingsSnapshot(env.settings, env.resolved_proxy);
      useUiStore.getState().syncFromSettings(env.settings);
      void syncCloseToTray(env.settings.close_to_tray);
      if (isMainWindowRoute()) {
        if (env.settings.drop_target_enabled && !prevDropEnabled) {
          void launchDropTargetWindow();
        } else if (!env.settings.drop_target_enabled && prevDropEnabled) {
          void closeDropTargetHost();
        }
      }
      break;
    }

    case 'diagnostics_report':
      useSettingsStore.getState().setDiagnostics(env.report);
      break;

    case 'grabber_projects_list':
      useGrabberStore.getState().setProjects(env.projects);
      useQueuesStore.getState().setGrabberProjects(env.projects);
      break;

    case 'grabber_project_update':
      useGrabberStore.getState().upsertProject(env.project);
      useQueuesStore.getState().upsertGrabberProject(env.project);
      break;

    case 'grabber_templates_list':
      useGrabberStore.getState().setTemplates(env.templates);
      break;

    case 'pending_offers_list':
      useQueuesStore.getState().setPendingOffers(env.offers);
      break;

    case 'download_offer_pending':
      useQueuesStore.getState().upsertPendingOffer(env.offer);
      if (isMainWindowRoute()) {
        void launchOfferWindow(env.offer.offer_id);
      }
      break;

    case 'download_offer_resolved':
      useQueuesStore.getState().removePendingOffer(env.offer_id);
      useWindowsStore.getState().undismissOfferOverlay(env.offer_id);
      if (env.accepted && client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;

    case 'duplicate_url_detected':
      useQueuesStore.getState().addDuplicatePrompt({
        pending_id: env.pending_id,
        url: env.url,
        existing_task_id: env.existing_task_id,
        existing_filename: env.existing_filename,
        existing_status: env.existing_status,
        existing_output_path: env.existing_output_path,
        suggested_filename: env.suggested_filename,
        browser_download_id: env.browser_download_id,
      });
      break;

    case 'duplicate_url_resolved':
      useQueuesStore.getState().removeDuplicatePrompt(env.pending_id);
      if (client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;

    case 'focus_gui':
      void focusMainWindow();
      break;

    case 'download_decision':
      if (env.accepted && client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;

    case 'batch_download_result':
      if (env.accepted_count > 0 && client?.isOpen()) {
        client.send({ type: 'list_tasks' });
      }
      break;

    default:
      break;
  }
}

export function getSharedWsClient(): AdmWsClient {
  if (!sharedClient) {
    sharedClient = new AdmWsClient({
      onMessage: (env) => {
        dispatchIncomingEnvelope(env, sharedClient ?? undefined);
      },
      onStatusChange: (status, detail) => {
        const conn = useConnectionStore.getState();
        if (detail?.portableMode !== undefined || detail?.dataDir !== undefined) {
          conn.setRuntimeMeta(
            detail.portableMode ?? conn.portableMode,
            detail.dataDir ?? conn.dataDir,
          );
        }
        switch (status) {
          case 'connecting':
            conn.setConnecting(detail?.wsUrl ?? '');
            break;
          case 'connected':
            conn.setConnected({
              wsUrl: detail?.wsUrl ?? '',
              daemonVersion: detail?.daemonVersion ?? '',
              portableMode: detail?.portableMode,
              dataDir: detail?.dataDir,
            });
            break;
          case 'error':
            conn.setError(detail?.error ?? 'Connection error');
            break;
          case 'disconnected':
            conn.setDisconnected(detail?.error ?? null);
            break;
        }
      },
    });
  }
  return sharedClient;
}

export function sendIpcCommand(body: MessageBody): boolean {
  const client = getSharedWsClient();
  if (!client.isOpen()) return false;
  try {
    client.send(body);
    return true;
  } catch {
    return false;
  }
}

export async function requestIpcCommand<T extends MessageBody = MessageBody>(
  body: MessageBody,
  timeoutMs = 20_000,
): Promise<Envelope<T>> {
  const client = getSharedWsClient();
  return client.request<T>(body, timeoutMs);
}
