import { useEffect, useState } from 'react';
import { FileDown, FileUp, Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { ModalDialog } from '@/components/ui/dialog';
import { useI18n } from '@/i18n';
import { cn } from '@/lib/utils';
import { useDialogsStore, type BatchIoTab } from '@/stores/dialogs';
import { ExportTab } from './batchIo/ExportTab';
import { ImportTab } from './batchIo/ImportTab';
import { PatternTab } from './batchIo/PatternTab';

export function BatchIoDialog() {
  const { t } = useI18n();
  const b = t.batchIo;

  const open = useDialogsStore((s) => s.batchIoOpen);
  const initialTab = useDialogsStore((s) => s.batchIoInitialTab);
  const close = useDialogsStore((s) => s.closeBatchIo);

  const [activeTab, setActiveTab] = useState<BatchIoTab>('pattern');

  useEffect(() => {
    if (open) {
      setActiveTab(initialTab);
    }
  }, [open, initialTab]);

  const tabs: Array<{ id: BatchIoTab; label: string; icon: typeof Sparkles }> = [
    { id: 'pattern', label: b.tabPattern, icon: Sparkles },
    { id: 'import', label: b.tabImport, icon: FileUp },
    { id: 'export', label: b.tabExport, icon: FileDown },
  ];

  return (
    <ModalDialog
      open={open}
      title={b.title}
      onClose={close}
      maxWidth="lg"
      testId="batch-io-dialog"
      footer={
        <Button variant="ghost" size="sm" onClick={close}>
          {b.close}
        </Button>
      }
    >
      <div className="space-y-4">
        <div
          role="tablist"
          aria-label={b.title}
          className="flex items-center gap-1 border-b border-[var(--border-subtle)]"
        >
          {tabs.map((tab) => {
            const Icon = tab.icon;
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                data-testid={`batch-io-tab-${tab.id}`}
                onClick={() => setActiveTab(tab.id)}
                className={cn(
                  '-mb-px inline-flex items-center gap-1.5 border-b-2 px-3 py-2 text-[12.5px] font-medium transition-colors cursor-pointer',
                  active
                    ? 'border-[var(--accent-brand)] text-[var(--accent-brand)]'
                    : 'border-transparent text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]',
                )}
              >
                <Icon className="h-3.5 w-3.5" />
                <span>{tab.label}</span>
              </button>
            );
          })}
        </div>

        {activeTab === 'pattern' && <PatternTab onSubmitted={close} />}
        {activeTab === 'import' && <ImportTab onSubmitted={close} />}
        {activeTab === 'export' && <ExportTab />}
      </div>
    </ModalDialog>
  );
}
