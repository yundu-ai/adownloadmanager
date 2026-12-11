import { useState } from 'react';
import {
  BookmarkPlus,
  Check,
  Cookie,
  FileText,
  Film,
  Globe,
  Image as ImageIcon,
  Lock,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import { sendIpcCommand } from '@/ipc/dispatch';
import type { GrabberProjectConfigDto, GrabberTemplateDto } from '@/ipc/types';
import { cn } from '@/lib/utils';
import { useGrabberStore } from '@/stores/grabber';
import { useUiStore } from '@/stores/ui';
import {
  applyTemplateToDraft,
  DEFAULT_BUILTIN_TEMPLATES,
  REDACTED_COOKIE,
} from './helpers';

export interface StepStartProps {
  draft: GrabberProjectConfigDto;
  urlError: string | null;
  onChange: (next: GrabberProjectConfigDto) => void;
  onPatch: (patch: Partial<GrabberProjectConfigDto>) => void;
}

function getTemplateIcon(tpl: GrabberTemplateDto) {
  if (tpl.template_id === 'preset-all-images') return ImageIcon;
  if (tpl.template_id === 'preset-all-media') return Film;
  if (tpl.template_id === 'preset-all-docs') return FileText;
  if (tpl.template_id === 'preset-offline-mirror') return Globe;
  return Sparkles;
}

export function StepStart({ draft, urlError, onChange, onPatch }: StepStartProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const storeTemplates = useGrabberStore((s) => s.templates);
  const setActionBanner = useUiStore((s) => s.setActionBanner);
  const templates =
    storeTemplates.length > 0 ? storeTemplates : DEFAULT_BUILTIN_TEMPLATES;

  const [selectedTemplateId, setSelectedTemplateId] = useState<string | null>(null);
  const [savingTplOpen, setSavingTplOpen] = useState(false);
  const [newTemplateName, setNewTemplateName] = useState('');
  const [editingRedactedCookie, setEditingRedactedCookie] = useState(false);

  const isCookieRedacted =
    draft.cookie_header === REDACTED_COOKIE && !editingRedactedCookie;

  const handleApplyTemplate = (tpl: GrabberTemplateDto) => {
    setSelectedTemplateId(tpl.template_id);
    onChange(applyTemplateToDraft(draft, tpl));
  };

  const handleSaveTemplate = () => {
    const trimmed = newTemplateName.trim();
    if (!trimmed) return;
    const sanitizedConfig: GrabberProjectConfigDto = {
      ...draft,
      project_id: '',
      name: trimmed,
      start_url: '',
      cookie_header: null,
    };
    sendIpcCommand({
      type: 'save_grabber_template',
      template: {
        template_id: '',
        name: trimmed,
        is_builtin: false,
        config_json: JSON.stringify(sanitizedConfig),
        updated_at: 0,
      },
    });
    setActionBanner(`${g.templateSavedBanner}${trimmed}`, 'success');
    setNewTemplateName('');
    setSavingTplOpen(false);
  };

  const handleDeleteTemplate = (tpl: GrabberTemplateDto) => {
    if (tpl.is_builtin) return;
    sendIpcCommand({
      type: 'delete_grabber_template',
      template_id: tpl.template_id,
    });
    if (selectedTemplateId === tpl.template_id) {
      setSelectedTemplateId(null);
    }
  };

  return (
    <div className="space-y-6" data-testid="grabber-step-1">
      {/* Templates Section */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
              {g.templatesHeading}
            </h3>
            <p className="mt-0.5 text-[11.5px] text-[var(--fg-muted)]">
              {g.templatesHint}
            </p>
          </div>
          {!savingTplOpen && (
            <Button
              variant="outline"
              size="xs"
              data-testid="grabber-save-template-open"
              onClick={() => {
                setNewTemplateName(draft.name.trim() || '');
                setSavingTplOpen(true);
              }}
            >
              <BookmarkPlus className="h-3.5 w-3.5" />
              <span>{g.saveAsTemplateBtn}</span>
            </Button>
          )}
        </div>

        {savingTplOpen && (
          <div
            data-testid="grabber-save-template-form"
            className="flex flex-wrap items-center gap-2 rounded-[var(--radius-control)] border border-[var(--accent-brand)] bg-[var(--accent-soft)]/50 p-2.5"
          >
            <Input
              data-testid="grabber-template-name-input"
              aria-label={g.saveAsTemplateBtn}
              placeholder={g.templateNamePlaceholder}
              value={newTemplateName}
              onChange={(e) => setNewTemplateName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  handleSaveTemplate();
                }
              }}
              className="min-w-48 flex-1 bg-[var(--bg-surface)]"
            />
            <Button
              variant="primary"
              size="xs"
              data-testid="grabber-save-template-confirm"
              disabled={!newTemplateName.trim()}
              onClick={handleSaveTemplate}
            >
              <Check className="h-3.5 w-3.5" />
              <span>{g.confirmSaveTemplate}</span>
            </Button>
            <Button
              variant="ghost"
              size="xs"
              onClick={() => {
                setSavingTplOpen(false);
                setNewTemplateName('');
              }}
            >
              {g.cancelSaveTemplate}
            </Button>
          </div>
        )}

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          {templates.map((tpl) => {
            const Icon = getTemplateIcon(tpl);
            const active = selectedTemplateId === tpl.template_id;
            return (
              <div
                key={tpl.template_id}
                data-testid={`grabber-template-${tpl.template_id}`}
                className={cn(
                  'group flex items-start justify-between gap-2 rounded-[var(--radius-control)] border px-3 py-2.5 transition-colors',
                  active
                    ? 'border-[var(--accent-brand)] bg-[var(--accent-soft)]'
                    : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]',
                )}
              >
                <button
                  type="button"
                  onClick={() => handleApplyTemplate(tpl)}
                  className="flex min-w-0 flex-1 items-start gap-2.5 text-left cursor-pointer"
                >
                  <div
                    className={cn(
                      'mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-[6px]',
                      active
                        ? 'bg-[var(--accent-brand)] text-[var(--accent-fg)]'
                        : 'bg-[var(--bg-surface)] text-[var(--fg-secondary)] border border-[var(--border-subtle)]',
                    )}
                  >
                    <Icon className="h-3.5 w-3.5" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[12.5px] font-medium text-[var(--fg-primary)]">
                      {tpl.name}
                    </div>
                    <div className="mt-1 flex items-center gap-1.5">
                      <Badge
                        variant={tpl.is_builtin ? 'neutral' : 'accent'}
                        className="px-1.5 py-0 text-[10px]"
                      >
                        {tpl.is_builtin ? g.builtinBadge : g.customBadge}
                      </Badge>
                    </div>
                  </div>
                </button>

                {tpl.is_builtin ? (
                  <span
                    title={g.builtinProtectedTooltip}
                    aria-label={g.builtinProtectedTooltip}
                    className="mt-1 flex h-6 w-6 shrink-0 items-center justify-center text-[var(--fg-muted)]/60"
                  >
                    <Lock className="h-3 w-3" />
                  </span>
                ) : (
                  <button
                    type="button"
                    data-testid={`grabber-delete-template-${tpl.template_id}`}
                    title={g.deleteTemplate}
                    aria-label={`${g.deleteTemplate} ${tpl.name}`}
                    onClick={() => handleDeleteTemplate(tpl)}
                    className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] hover:text-[var(--status-danger)] cursor-pointer"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </section>

      {/* Start URL, Project Name & Auth */}
      <section className="space-y-4 border-t border-[var(--border-subtle)] pt-5">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.projectIdentityHeading}
        </h3>

        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="grabber-project-name"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.projectNameLabel}
            </label>
            <Input
              id="grabber-project-name"
              data-testid="grabber-project-name"
              placeholder={g.projectNamePlaceholder}
              value={draft.name}
              onChange={(e) => onPatch({ name: e.target.value })}
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-start-url"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.startUrlLabel}
            </label>
            <Input
              id="grabber-start-url"
              data-testid="grabber-start-url"
              placeholder={g.startUrlPlaceholder}
              value={draft.start_url}
              onChange={(e) => onPatch({ start_url: e.target.value })}
              className={cn(
                'num',
                urlError && 'border-[var(--status-danger)] focus:border-[var(--status-danger)]',
              )}
            />
            {urlError && (
              <p role="alert" className="text-[11.5px] text-[var(--status-danger)]">
                {urlError}
              </p>
            )}
          </div>
        </div>

        <label className="flex items-start gap-2.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2.5 cursor-pointer">
          <input
            type="checkbox"
            data-testid="grabber-use-site-logins"
            checked={draft.use_site_logins}
            onChange={(e) => onPatch({ use_site_logins: e.target.checked })}
            className="mt-0.5 h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
          />
          <div>
            <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
              {g.useSiteLoginsLabel}
            </div>
            <div className="text-[11.5px] text-[var(--fg-muted)]">
              {g.useSiteLoginsHint}
            </div>
          </div>
        </label>

        {/* Cookie Header */}
        <div className="space-y-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label
              htmlFor="grabber-cookie-header"
              className="flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              <Cookie className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
              <span>{g.cookieHeaderLabel}</span>
            </label>
            {isCookieRedacted && (
              <Badge
                variant="success"
                data-testid="grabber-cookie-synced-badge"
                className="text-[10.5px]"
              >
                {g.cookieSyncedBadge}
              </Badge>
            )}
          </div>

          {isCookieRedacted ? (
            <div className="flex items-center justify-between gap-2 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[12px]">
              <span className="num text-[var(--fg-secondary)]">
                •••••••• ({g.cookieSyncedBadge})
              </span>
              <div className="flex items-center gap-1.5">
                <Button
                  variant="outline"
                  size="xs"
                  onClick={() => {
                    setEditingRedactedCookie(true);
                    onPatch({ cookie_header: '' });
                  }}
                >
                  {g.cookieReplaceBtn}
                </Button>
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => {
                    setEditingRedactedCookie(false);
                    onPatch({ cookie_header: null });
                  }}
                >
                  {g.cookieClearBtn}
                </Button>
              </div>
            </div>
          ) : (
            <Input
              id="grabber-cookie-header"
              data-testid="grabber-cookie-header"
              placeholder={g.cookieHeaderPlaceholder}
              value={draft.cookie_header ?? ''}
              onChange={(e) => onPatch({ cookie_header: e.target.value || null })}
              className="num"
            />
          )}
          <p className="text-[11.5px] text-[var(--fg-muted)]">{g.cookieSyncHint}</p>
        </div>
      </section>
    </div>
  );
}
