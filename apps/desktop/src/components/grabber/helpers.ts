import type {
  GrabberProjectConfigDto,
  GrabberResourceDto,
  GrabberTemplateDto,
  QueueScheduleDto,
} from '@/ipc/types';

export const REDACTED_COOKIE = '***';

export function createDefaultGrabberSchedule(): QueueScheduleDto {
  return {
    start_enabled: false,
    start_time: '02:00',
    stop_enabled: false,
    stop_time: '06:00',
    recurring: true,
    days_mask: 0x7f,
    start_on_startup: false,
    one_time_date: null,
    wake_from_sleep: false,
  };
}

export function createDefaultGrabberConfig(
  defaultTargetDir = '',
): GrabberProjectConfigDto {
  return {
    project_id: '',
    name: '',
    start_url: '',
    max_depth: 2,
    external_max_depth: 0,
    forbid_parent_directory: false,
    domain_scope: 'same_host',
    include_domain_patterns: [],
    exclude_domain_patterns: [],
    include_path_patterns: [],
    exclude_path_patterns: [],
    include_extensions: [],
    exclude_extensions: [],
    filename_patterns: [],
    include_mime_prefixes: [],
    min_size_bytes: null,
    max_size_bytes: null,
    hide_duplicate_files: false,
    auto_download: false,
    rewrite_links_for_offline: false,
    cookie_header: null,
    use_site_logins: true,
    max_concurrency: 4,
    polite_delay_ms: 0,
    target_dir: defaultTargetDir,
    layout_mode: 'mirror_directory',
    queue_id: 'main',
    schedule: null,
  };
}

export function createClientProjectId(): string {
  const rand = Math.random().toString(36).slice(2, 10);
  const ts = Date.now().toString(36).slice(-4);
  return `grab_${ts}${rand}`;
}

function makePresetTemplate(
  id: string,
  name: string,
  overrides: Partial<GrabberProjectConfigDto>,
): GrabberTemplateDto {
  return {
    template_id: id,
    name,
    is_builtin: true,
    config_json: JSON.stringify({ ...createDefaultGrabberConfig(), name, ...overrides }),
    updated_at: 0,
  };
}

export const DEFAULT_BUILTIN_TEMPLATES: GrabberTemplateDto[] = [
  makePresetTemplate('preset-all-images', '全站图片 / All Images', {
    include_extensions: ['jpg', 'jpeg', 'png', 'gif', 'webp', 'svg', 'avif', 'bmp', 'ico'],
  }),
  makePresetTemplate('preset-all-media', '全站音视频 / All Audio & Video', {
    include_extensions: [
      'mp4',
      'mkv',
      'webm',
      'mov',
      'flv',
      'mp3',
      'aac',
      'm4a',
      'flac',
      'ogg',
      'wav',
    ],
  }),
  makePresetTemplate('preset-all-docs', '全站文档 / All Documents', {
    include_extensions: [
      'pdf',
      'doc',
      'docx',
      'xls',
      'xlsx',
      'ppt',
      'pptx',
      'txt',
      'md',
      'csv',
      'epub',
      'zip',
      '7z',
      'rar',
    ],
  }),
  makePresetTemplate('preset-offline-mirror', '离线整站镜像 / Offline Site Mirror', {
    layout_mode: 'mirror_directory',
    rewrite_links_for_offline: true,
    include_extensions: [
      'html',
      'htm',
      'css',
      'js',
      'jpg',
      'jpeg',
      'png',
      'gif',
      'webp',
      'svg',
      'woff',
      'woff2',
      'ttf',
      'ico',
    ],
  }),
];

export function parseTemplateConfig(
  configJson: string,
): Partial<GrabberProjectConfigDto> {
  try {
    const parsed = JSON.parse(configJson);
    return parsed && typeof parsed === 'object'
      ? (parsed as Partial<GrabberProjectConfigDto>)
      : {};
  } catch {
    return {};
  }
}

export function applyTemplateToDraft(
  current: GrabberProjectConfigDto,
  template: GrabberTemplateDto,
): GrabberProjectConfigDto {
  const parsed = parseTemplateConfig(template.config_json);
  const nextLayout = parsed.layout_mode ?? current.layout_mode;
  const nextHideDup =
    nextLayout === 'mirror_directory' ? false : Boolean(parsed.hide_duplicate_files);

  return {
    ...createDefaultGrabberConfig(current.target_dir),
    ...parsed,
    project_id: current.project_id,
    name: current.name.trim() ? current.name : template.name,
    start_url: current.start_url,
    cookie_header: current.cookie_header,
    target_dir: current.target_dir || parsed.target_dir || '',
    queue_id: current.queue_id || parsed.queue_id || 'main',
    layout_mode: nextLayout,
    hide_duplicate_files: nextHideDup,
  };
}

export function parseTokenList(raw: string): string[] {
  return raw
    .split(/[\n,;]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

export function formatTokenList(items: string[]): string {
  return items.join(', ');
}

export function isValidHttpUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

export type GrabberFilterChip = 'all' | 'images' | 'media' | 'docs' | 'web';

const IMAGE_EXTS = new Set([
  'jpg',
  'jpeg',
  'png',
  'gif',
  'webp',
  'svg',
  'avif',
  'bmp',
  'ico',
]);

function getExt(filename: string): string {
  const idx = filename.lastIndexOf('.');
  return idx >= 0 ? filename.slice(idx + 1).toLowerCase() : '';
}

export function isImageResource(res: GrabberResourceDto): boolean {
  if (res.resource_kind === 'image') return true;
  if (res.mime?.toLowerCase().startsWith('image/')) return true;
  return IMAGE_EXTS.has(getExt(res.filename));
}

export function matchesResourceChip(
  res: GrabberResourceDto,
  chip: GrabberFilterChip,
): boolean {
  if (chip === 'all') return true;
  const kind = res.resource_kind.toLowerCase();
  const mime = (res.mime ?? '').toLowerCase();
  if (chip === 'images') {
    return isImageResource(res);
  }
  if (chip === 'media') {
    return kind === 'media' || mime.startsWith('video/') || mime.startsWith('audio/');
  }
  if (chip === 'docs') {
    return (
      kind === 'document' ||
      kind === 'archive' ||
      mime.includes('pdf') ||
      mime.includes('zip')
    );
  }
  if (chip === 'web') {
    return (
      kind === 'page' ||
      kind === 'style' ||
      kind === 'script' ||
      mime.startsWith('text/html') ||
      mime.startsWith('text/css') ||
      mime.includes('javascript')
    );
  }
  return true;
}

export interface TreeFolderNode {
  kind: 'folder';
  path: string;
  name: string;
  children: ResourceTreeNode[];
  descendantUrls: string[];
}

export interface TreeFileNode {
  kind: 'file';
  path: string;
  name: string;
  resource: GrabberResourceDto;
}

export type ResourceTreeNode = TreeFolderNode | TreeFileNode;

export function buildResourceTree(resources: GrabberResourceDto[]): ResourceTreeNode[] {
  interface MutableFolder {
    path: string;
    name: string;
    folders: Map<string, MutableFolder>;
    files: TreeFileNode[];
  }

  const root: MutableFolder = {
    path: '',
    name: '',
    folders: new Map(),
    files: [],
  };

  for (const res of resources) {
    const cleaned = (res.relative_path || res.filename)
      .replace(/\\/g, '/')
      .replace(/^\/+/, '');
    const segments = cleaned.split('/').filter(Boolean);
    const fileName = segments.pop() ?? res.filename;

    let current = root;
    let accPath = '';
    for (const seg of segments) {
      accPath = accPath ? `${accPath}/${seg}` : seg;
      let next = current.folders.get(seg);
      if (!next) {
        next = {
          path: accPath,
          name: seg,
          folders: new Map(),
          files: [],
        };
        current.folders.set(seg, next);
      }
      current = next;
    }

    current.files.push({
      kind: 'file',
      path: cleaned || res.url,
      name: fileName || res.filename,
      resource: res,
    });
  }

  const finalize = (folder: MutableFolder): { nodes: ResourceTreeNode[]; urls: string[] } => {
    const folderNodes: TreeFolderNode[] = [];
    const urls: string[] = [];

    const sortedFolders = [...folder.folders.values()].sort((a, b) =>
      a.name.localeCompare(b.name),
    );
    for (const sub of sortedFolders) {
      const subRes = finalize(sub);
      folderNodes.push({
        kind: 'folder',
        path: sub.path,
        name: sub.name,
        children: subRes.nodes,
        descendantUrls: subRes.urls,
      });
      urls.push(...subRes.urls);
    }

    const sortedFiles = [...folder.files].sort((a, b) => a.name.localeCompare(b.name));
    for (const f of sortedFiles) {
      urls.push(f.resource.url);
    }

    return {
      nodes: [...folderNodes, ...sortedFiles],
      urls,
    };
  };

  return finalize(root).nodes;
}
