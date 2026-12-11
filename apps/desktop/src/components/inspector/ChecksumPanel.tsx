import { useEffect, useState } from 'react';
import { CheckCircle2, ShieldCheck, XCircle } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { requestIpcCommand, sendIpcCommand } from '@/ipc/dispatch';
import type { MessageBody, TaskStatusDto } from '@/ipc/types';
import { useTasksStore } from '@/stores/tasks';

export interface ChecksumPanelProps {
  task: TaskStatusDto;
}

export function ChecksumPanel({ task }: ChecksumPanelProps) {
  const { t } = useI18n();
  const [algorithm, setAlgorithm] = useState<'md5' | 'sha1' | 'sha256'>('sha256');
  const [expected, setExpected] = useState(task.expected_checksum ?? '');
  const [verifying, setVerifying] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    setExpected(task.expected_checksum ?? '');
    setErrorMsg(null);
  }, [task.task_id, task.expected_checksum]);

  const handleVerify = async () => {
    setVerifying(true);
    setErrorMsg(null);
    const payload: Extract<MessageBody, { type: 'verify_task_checksum' }> = {
      type: 'verify_task_checksum',
      task_id: task.task_id,
      algorithm,
      expected_checksum: expected.trim() || null,
    };

    try {
      const reply = await requestIpcCommand<
        Extract<MessageBody, { type: 'checksum_result' }>
      >(payload);
      if (reply.type === 'checksum_result') {
        useTasksStore
          .getState()
          .patchTaskChecksum(reply.task_id, reply.actual, reply.status);
      }
    } catch (err) {
      // Fallback to fire-and-forget when WS reply isn't hooked or show error clearly.
      const sent = sendIpcCommand(payload);
      if (!sent) {
        setErrorMsg(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setVerifying(false);
    }
  };

  const statusBadge = () => {
    if (!task.checksum_status) return null;
    if (task.checksum_status === 'verified') {
      return (
        <Badge variant="success">
          <CheckCircle2 className="h-3 w-3" />
          {t.inspector.checksumVerified}
        </Badge>
      );
    }
    if (task.checksum_status === 'mismatch') {
      return (
        <Badge variant="danger">
          <XCircle className="h-3 w-3" />
          {t.inspector.checksumMismatch}
        </Badge>
      );
    }
    return <Badge variant="accent">{t.inspector.checksumComputed}</Badge>;
  };

  return (
    <section
      data-testid="inspector-checksum"
      className="rounded-[var(--radius-panel)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3"
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--fg-primary)]">
          <ShieldCheck className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
          {t.inspector.checksumTitle}
        </span>
        {statusBadge()}
      </div>

      <div className="flex items-center gap-1.5">
        <select
          aria-label="Hash algorithm"
          value={algorithm}
          onChange={(e) => setAlgorithm(e.target.value as 'md5' | 'sha1' | 'sha256')}
          className="h-8 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-[12px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
        >
          <option value="md5">MD5</option>
          <option value="sha1">SHA-1</option>
          <option value="sha256">SHA-256</option>
        </select>

        <Input
          value={expected}
          onChange={(e) => setExpected(e.target.value)}
          placeholder={t.inspector.expectedChecksumPlaceholder}
          className="num flex-1 text-[11.5px]"
        />

        <Button
          variant="secondary"
          size="sm"
          disabled={verifying}
          onClick={() => void handleVerify()}
        >
          {verifying ? t.inspector.verifying : t.inspector.verifyChecksum}
        </Button>
      </div>

      {errorMsg && (
        <p className="mt-1.5 text-[11.5px] text-[var(--status-danger)]">{errorMsg}</p>
      )}

      {task.actual_checksum && (
        <div
          data-testid="checksum-actual-value"
          className="num mt-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11px] break-all text-[var(--fg-primary)] select-text"
        >
          {task.actual_checksum}
        </div>
      )}

      {task.post_process_result && (
        <div className="mt-2 text-[11.5px] text-[var(--fg-secondary)]">
          <span className="font-medium text-[var(--fg-primary)]">
            {t.inspector.postProcessResult}:{' '}
          </span>
          <span>{task.post_process_result}</span>
        </div>
      )}
    </section>
  );
}
