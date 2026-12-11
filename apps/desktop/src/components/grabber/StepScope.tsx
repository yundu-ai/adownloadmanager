import { useEffect, useState } from 'react';
import { Input } from '@/components/ui/input';
import { useI18n } from '@/i18n';
import type { GrabberDomainScope, GrabberProjectConfigDto } from '@/ipc/types';
import { formatTokenList, parseTokenList } from './helpers';

export interface StepScopeProps {
  draft: GrabberProjectConfigDto;
  onPatch: (patch: Partial<GrabberProjectConfigDto>) => void;
}

export function StepScope({ draft, onPatch }: StepScopeProps) {
  const { t } = useI18n();
  const g = t.grabber;

  const [incDomains, setIncDomains] = useState(() =>
    formatTokenList(draft.include_domain_patterns),
  );
  const [excDomains, setExcDomains] = useState(() =>
    formatTokenList(draft.exclude_domain_patterns),
  );
  const [incPaths, setIncPaths] = useState(() =>
    formatTokenList(draft.include_path_patterns),
  );
  const [excPaths, setExcPaths] = useState(() =>
    formatTokenList(draft.exclude_path_patterns),
  );

  useEffect(() => {
    setIncDomains(formatTokenList(draft.include_domain_patterns));
    setExcDomains(formatTokenList(draft.exclude_domain_patterns));
    setIncPaths(formatTokenList(draft.include_path_patterns));
    setExcPaths(formatTokenList(draft.exclude_path_patterns));
  }, [
    draft.project_id,
    draft.include_domain_patterns,
    draft.exclude_domain_patterns,
    draft.include_path_patterns,
    draft.exclude_path_patterns,
  ]);

  const clamp = (val: number, min: number, max: number) =>
    Math.max(min, Math.min(max, Math.round(Number.isFinite(val) ? val : min)));

  return (
    <div className="space-y-6" data-testid="grabber-step-3">
      {/* Crawl Depth & Domain Scope */}
      <section className="space-y-4">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.depthHeading}
        </h3>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div className="space-y-1">
            <label
              htmlFor="grabber-max-depth"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.maxDepthLabel}
            </label>
            <Input
              id="grabber-max-depth"
              data-testid="grabber-max-depth"
              type="number"
              min={1}
              max={5}
              value={draft.max_depth}
              onChange={(e) =>
                onPatch({ max_depth: clamp(Number(e.target.value), 1, 5) })
              }
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-external-depth"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.externalDepthLabel}
            </label>
            <Input
              id="grabber-external-depth"
              data-testid="grabber-external-depth"
              type="number"
              min={0}
              max={3}
              value={draft.external_max_depth}
              onChange={(e) =>
                onPatch({ external_max_depth: clamp(Number(e.target.value), 0, 3) })
              }
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-domain-scope"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.domainScopeLabel}
            </label>
            <select
              id="grabber-domain-scope"
              data-testid="grabber-domain-scope"
              value={draft.domain_scope}
              onChange={(e) =>
                onPatch({ domain_scope: e.target.value as GrabberDomainScope })
              }
              className="h-8 w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[12.5px] text-[var(--fg-primary)] focus:border-[var(--accent-brand)] focus:outline-none"
            >
              <option value="same_host">{g.scopeSameHost}</option>
              <option value="include_subdomains">{g.scopeSubdomains}</option>
              <option value="allow_external_resources">{g.scopeExternal}</option>
            </select>
          </div>
        </div>

        <label className="flex items-start gap-2.5 rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2.5 cursor-pointer">
          <input
            type="checkbox"
            data-testid="grabber-forbid-parent"
            checked={draft.forbid_parent_directory}
            onChange={(e) => onPatch({ forbid_parent_directory: e.target.checked })}
            className="mt-0.5 h-3.5 w-3.5 rounded accent-[var(--accent-brand)]"
          />
          <div>
            <div className="text-[12.5px] font-medium text-[var(--fg-primary)]">
              {g.forbidParentLabel}
            </div>
            <div className="text-[11.5px] text-[var(--fg-muted)]">
              {g.forbidParentHint}
            </div>
          </div>
        </label>
      </section>

      {/* Wildcard Domain & Path Lists */}
      <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.patternsHeading}
        </h3>

        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="grabber-inc-domains"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.includeDomainsLabel}
            </label>
            <textarea
              id="grabber-inc-domains"
              data-testid="grabber-inc-domains"
              rows={2}
              placeholder={g.includeDomainsPlaceholder}
              value={incDomains}
              onChange={(e) => {
                setIncDomains(e.target.value);
                onPatch({ include_domain_patterns: parseTokenList(e.target.value) });
              }}
              className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-exc-domains"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.excludeDomainsLabel}
            </label>
            <textarea
              id="grabber-exc-domains"
              data-testid="grabber-exc-domains"
              rows={2}
              placeholder={g.excludeDomainsPlaceholder}
              value={excDomains}
              onChange={(e) => {
                setExcDomains(e.target.value);
                onPatch({ exclude_domain_patterns: parseTokenList(e.target.value) });
              }}
              className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-inc-paths"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.includePathsLabel}
            </label>
            <textarea
              id="grabber-inc-paths"
              data-testid="grabber-inc-paths"
              rows={2}
              placeholder={g.includePathsPlaceholder}
              value={incPaths}
              onChange={(e) => {
                setIncPaths(e.target.value);
                onPatch({ include_path_patterns: parseTokenList(e.target.value) });
              }}
              className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-exc-paths"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.excludePathsLabel}
            </label>
            <textarea
              id="grabber-exc-paths"
              data-testid="grabber-exc-paths"
              rows={2}
              placeholder={g.excludePathsPlaceholder}
              value={excPaths}
              onChange={(e) => {
                setExcPaths(e.target.value);
                onPatch({ exclude_path_patterns: parseTokenList(e.target.value) });
              }}
              className="num w-full rounded-[var(--radius-control)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] focus:border-[var(--accent-brand)] focus:outline-none"
            />
          </div>
        </div>
      </section>

      {/* Concurrency & Polite Delay */}
      <section className="space-y-3 border-t border-[var(--border-subtle)] pt-5">
        <h3 className="text-[13px] font-semibold text-[var(--fg-primary)]">
          {g.networkHeading}
        </h3>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="grabber-concurrency"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.concurrencyLabel}
            </label>
            <Input
              id="grabber-concurrency"
              data-testid="grabber-concurrency"
              type="number"
              min={1}
              max={8}
              value={draft.max_concurrency}
              onChange={(e) =>
                onPatch({ max_concurrency: clamp(Number(e.target.value), 1, 8) })
              }
              className="num"
            />
          </div>

          <div className="space-y-1">
            <label
              htmlFor="grabber-polite-delay"
              className="block text-[12px] font-medium text-[var(--fg-secondary)]"
            >
              {g.politeDelayLabel}
            </label>
            <Input
              id="grabber-polite-delay"
              data-testid="grabber-polite-delay"
              type="number"
              min={0}
              step={50}
              value={draft.polite_delay_ms}
              onChange={(e) =>
                onPatch({
                  polite_delay_ms: Math.max(0, Math.round(Number(e.target.value) || 0)),
                })
              }
              className="num"
            />
          </div>
        </div>
      </section>
    </div>
  );
}
