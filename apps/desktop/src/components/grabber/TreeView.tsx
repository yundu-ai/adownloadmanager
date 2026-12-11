import { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronDown, ChevronRight, File, Folder } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import type { GrabberResourceDto } from '@/ipc/types';
import { formatBytes } from '@/lib/format';
import { buildResourceTree, type ResourceTreeNode, type TreeFolderNode } from './helpers';

export interface TreeViewProps {
  resources: GrabberResourceDto[];
  selectedUrls: Set<string>;
  onToggleUrl: (url: string) => void;
  onSetUrlsSelected: (urls: string[], selected: boolean) => void;
}

function FolderRow({
  node,
  depth,
  collapsed,
  selectedUrls,
  onToggleCollapse,
  onToggleUrl,
  onSetUrlsSelected,
}: {
  node: TreeFolderNode;
  depth: number;
  collapsed: Set<string>;
  selectedUrls: Set<string>;
  onToggleCollapse: (path: string) => void;
  onToggleUrl: (url: string) => void;
  onSetUrlsSelected: (urls: string[], selected: boolean) => void;
}) {
  const checkboxRef = useRef<HTMLInputElement>(null);
  const isCollapsed = collapsed.has(node.path);

  const selectedCount = node.descendantUrls.reduce(
    (acc, url) => acc + (selectedUrls.has(url) ? 1 : 0),
    0,
  );
  const allSelected =
    node.descendantUrls.length > 0 && selectedCount === node.descendantUrls.length;
  const someSelected = selectedCount > 0 && !allSelected;

  useEffect(() => {
    if (checkboxRef.current) {
      checkboxRef.current.indeterminate = someSelected;
    }
  }, [someSelected]);

  return (
    <div>
      <div
        data-testid={`grabber-tree-folder-${node.path}`}
        style={{ paddingLeft: `${depth * 18 + 10}px` }}
        className="flex items-center gap-1.5 border-b border-[var(--border-subtle)]/50 py-1.5 pr-3 text-[12.5px] hover:bg-[var(--bg-hover)]"
      >
        <button
          type="button"
          aria-label={isCollapsed ? `Expand ${node.name}` : `Collapse ${node.name}`}
          onClick={() => onToggleCollapse(node.path)}
          className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-[var(--fg-muted)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          {isCollapsed ? (
            <ChevronRight className="h-3.5 w-3.5" />
          ) : (
            <ChevronDown className="h-3.5 w-3.5" />
          )}
        </button>

        <input
          ref={checkboxRef}
          type="checkbox"
          aria-label={`Select folder ${node.path}`}
          data-testid={`grabber-folder-check-${node.path}`}
          checked={allSelected}
          onChange={() => onSetUrlsSelected(node.descendantUrls, !allSelected)}
          className="h-3.5 w-3.5 shrink-0 rounded accent-[var(--accent-brand)] cursor-pointer"
        />

        <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--accent-brand)]" />
        <span className="truncate font-medium text-[var(--fg-primary)]">
          {node.name}
        </span>
        <span className="num ml-auto text-[11px] text-[var(--fg-muted)]">
          {selectedCount}/{node.descendantUrls.length}
        </span>
      </div>

      {!isCollapsed &&
        node.children.map((child) => (
          <TreeNodeItem
            key={`${child.kind}:${child.path}`}
            node={child}
            depth={depth + 1}
            collapsed={collapsed}
            selectedUrls={selectedUrls}
            onToggleCollapse={onToggleCollapse}
            onToggleUrl={onToggleUrl}
            onSetUrlsSelected={onSetUrlsSelected}
          />
        ))}
    </div>
  );
}

function TreeNodeItem({
  node,
  depth,
  collapsed,
  selectedUrls,
  onToggleCollapse,
  onToggleUrl,
  onSetUrlsSelected,
}: {
  node: ResourceTreeNode;
  depth: number;
  collapsed: Set<string>;
  selectedUrls: Set<string>;
  onToggleCollapse: (path: string) => void;
  onToggleUrl: (url: string) => void;
  onSetUrlsSelected: (urls: string[], selected: boolean) => void;
}) {
  if (node.kind === 'folder') {
    return (
      <FolderRow
        node={node}
        depth={depth}
        collapsed={collapsed}
        selectedUrls={selectedUrls}
        onToggleCollapse={onToggleCollapse}
        onToggleUrl={onToggleUrl}
        onSetUrlsSelected={onSetUrlsSelected}
      />
    );
  }

  const res = node.resource;
  const checked = selectedUrls.has(res.url);

  return (
    <label
      data-testid={`grabber-tree-file-${res.filename}`}
      style={{ paddingLeft: `${depth * 18 + 30}px` }}
      className="flex items-center gap-2 border-b border-[var(--border-subtle)]/40 py-1.5 pr-3 text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer"
    >
      <input
        type="checkbox"
        checked={checked}
        onChange={() => onToggleUrl(res.url)}
        className="h-3.5 w-3.5 shrink-0 rounded accent-[var(--accent-brand)]"
      />
      <File className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" />
      <span className="min-w-0 flex-1 truncate text-[var(--fg-primary)]">
        {node.name}
      </span>
      <Badge variant="neutral" className="px-1.5 py-0 text-[10px]">
        {res.resource_kind}
      </Badge>
      <span className="num w-20 shrink-0 text-right text-[11px] text-[var(--fg-secondary)]">
        {res.size_bytes != null ? formatBytes(res.size_bytes) : '—'}
      </span>
    </label>
  );
}

export function TreeView({
  resources,
  selectedUrls,
  onToggleUrl,
  onSetUrlsSelected,
}: TreeViewProps) {
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const tree = useMemo(() => buildResourceTree(resources), [resources]);

  const handleToggleCollapse = (path: string) => {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  return (
    <div
      data-testid="grabber-view-tree"
      className="h-full overflow-y-auto bg-[var(--bg-surface)]"
    >
      {tree.map((node) => (
        <TreeNodeItem
          key={`${node.kind}:${node.path}`}
          node={node}
          depth={0}
          collapsed={collapsed}
          selectedUrls={selectedUrls}
          onToggleCollapse={handleToggleCollapse}
          onToggleUrl={onToggleUrl}
          onSetUrlsSelected={onSetUrlsSelected}
        />
      ))}
    </div>
  );
}
