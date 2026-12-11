import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { App } from '@/App';
import { GrabberWorkbench } from '@/components/grabber/Workbench';
import {
  createDefaultGrabberConfig,
  DEFAULT_BUILTIN_TEMPLATES,
} from '@/components/grabber/helpers';
import * as dispatchMod from '@/ipc/dispatch';
import { dispatchIncomingEnvelope } from '@/ipc/dispatch';
import type { GrabberProjectStatusDto, GrabberTemplateDto } from '@/ipc/types';
import { useGrabberStore } from '@/stores/grabber';
import { useQueuesStore } from '@/stores/queues';
import { useSettingsStore } from '@/stores/settings';
import { useTasksStore } from '@/stores/tasks';
import { useUiStore } from '@/stores/ui';

function makeProject(
  id: string,
  overrides: Partial<GrabberProjectStatusDto> = {},
): GrabberProjectStatusDto {
  const baseCfg = createDefaultGrabberConfig('/downloads/grabber');
  return {
    config: {
      ...baseCfg,
      project_id: id,
      name: 'Docs Mirror',
      start_url: 'https://docs.example.com/guide/',
      layout_mode: 'mirror_directory',
      rewrite_links_for_offline: true,
      cookie_header: '***',
      ...overrides.config,
    },
    state: overrides.state ?? 'completed',
    pages_crawled: overrides.pages_crawled ?? 4,
    resources: overrides.resources ?? [
      {
        url: 'https://docs.example.com/assets/hero.png',
        relative_path: 'assets/hero.png',
        filename: 'hero.png',
        resource_kind: 'image',
        mime: 'image/png',
        size_bytes: 204_800,
        depth: 1,
      },
      {
        url: 'https://docs.example.com/assets/banner.jpg',
        relative_path: 'assets/banner.jpg',
        filename: 'banner.jpg',
        resource_kind: 'image',
        mime: 'image/jpeg',
        size_bytes: 102_400,
        depth: 1,
      },
      {
        url: 'https://docs.example.com/guide/manual.pdf',
        relative_path: 'guide/manual.pdf',
        filename: 'manual.pdf',
        resource_kind: 'document',
        mime: 'application/pdf',
        size_bytes: 1_048_576,
        depth: 2,
      },
      {
        url: 'https://docs.example.com/index.html',
        relative_path: 'index.html',
        filename: 'index.html',
        resource_kind: 'page',
        mime: 'text/html',
        size_bytes: 16_384,
        depth: 0,
      },
    ],
  };
}

describe('Ticket 17: Grabber 4-Step Wizard, 3-View Results Workbench & Sidebar Projects', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useGrabberStore.getState().reset();
    useQueuesStore.getState().reset();
    useTasksStore.getState().reset();
    useSettingsStore.getState().reset();
    useUiStore.getState().reset();
    useUiStore.getState().setReducedMotion(true);

    useQueuesStore.getState().setQueues([
      {
        queue_id: 'main',
        name: 'Main Queue',
        queue_type: 'download',
        max_concurrent: 4,
        running: true,
        sync_interval_mins: 60,
        retry_interval_secs: 30,
        max_retries: 5,
        schedule: {
          start_enabled: false,
          start_time: '',
          stop_enabled: false,
          stop_time: '',
          recurring: true,
          days_mask: 0x7f,
          start_on_startup: false,
          wake_from_sleep: false,
        },
        completion_action: 'none',
        force_shutdown: false,
      },
    ]);
  });

  it('walks through 4-step wizard, manages templates (protecting built-ins), disables dedup in MirrorDirectory, and saves + starts crawl', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);

    const customTpl: GrabberTemplateDto = {
      template_id: 'tpl-custom-1',
      name: 'My Custom Docs',
      is_builtin: false,
      config_json: JSON.stringify({
        ...createDefaultGrabberConfig(),
        layout_mode: 'flat_directory',
        include_extensions: ['pdf'],
      }),
      updated_at: 1700000000,
    };

    dispatchIncomingEnvelope({
      seq: 1,
      type: 'grabber_templates_list',
      templates: [...DEFAULT_BUILTIN_TEMPLATES, customTpl],
    });

    const user = userEvent.setup();
    render(<GrabberWorkbench />);

    // Step 1: 4 built-in presets + custom template rendered; built-in has NO delete button
    expect(screen.getByTestId('grabber-template-preset-all-images')).toBeInTheDocument();
    expect(screen.getByTestId('grabber-template-preset-offline-mirror')).toBeInTheDocument();
    expect(
      screen.queryByTestId('grabber-delete-template-preset-all-images'),
    ).not.toBeInTheDocument();
    expect(screen.getByTestId('grabber-delete-template-tpl-custom-1')).toBeInTheDocument();

    // Apply Offline Site Mirror preset
    await user.click(
      within(screen.getByTestId('grabber-template-preset-offline-mirror')).getByRole('button'),
    );

    // Delete custom template sends delete_grabber_template
    await user.click(screen.getByTestId('grabber-delete-template-tpl-custom-1'));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'delete_grabber_template',
      template_id: 'tpl-custom-1',
    });

    // Save current config as custom template
    await user.click(screen.getByTestId('grabber-save-template-open'));
    const tplNameInput = screen.getByTestId('grabber-template-name-input');
    await user.clear(tplNameInput);
    await user.type(tplNameInput, 'API Static Mirror');
    await user.click(screen.getByTestId('grabber-save-template-confirm'));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'save_grabber_template',
        template: expect.objectContaining({
          name: 'API Static Mirror',
          is_builtin: false,
        }),
      }),
    );

    // Fill project name & start URL on Step 1
    const nameInput = screen.getByTestId('grabber-project-name');
    await user.clear(nameInput);
    await user.type(nameInput, 'Rust Book Archive');
    await user.type(screen.getByTestId('grabber-start-url'), 'https://doc.rust-lang.org/book/');

    // Step 2: Mirror directory + rewrite offline already applied by preset
    await user.click(screen.getByTestId('grabber-wizard-next'));
    expect(screen.getByTestId('grabber-step-2')).toBeInTheDocument();
    expect(screen.getByTestId('grabber-layout-mirror_directory')).toBeChecked();
    expect(screen.getByTestId('grabber-rewrite-offline')).toBeChecked();

    // Jump to Step 4: hide_duplicate_files MUST be disabled with note in MirrorDirectory
    await user.click(screen.getByTestId('grabber-step-btn-4'));
    expect(screen.getByTestId('grabber-hide-duplicates')).toBeDisabled();
    expect(screen.getByTestId('grabber-hide-duplicates-note')).toBeInTheDocument();

    // Switch back to Step 2 -> Flat Directory -> Step 4 enables hide_duplicate_files
    await user.click(screen.getByTestId('grabber-step-btn-2'));
    await user.click(screen.getByTestId('grabber-layout-flat_directory'));
    await user.click(screen.getByTestId('grabber-step-btn-4'));
    expect(screen.getByTestId('grabber-hide-duplicates')).toBeEnabled();
    await user.click(screen.getByTestId('grabber-hide-duplicates'));
    expect(screen.getByTestId('grabber-hide-duplicates')).toBeChecked();

    // Step 3: configure depth & forbid parent directory
    await user.click(screen.getByTestId('grabber-step-btn-3'));
    await user.click(screen.getByTestId('grabber-forbid-parent'));
    await user.selectOptions(screen.getByTestId('grabber-domain-scope'), 'include_subdomains');

    // Step 4: enable schedule & click Save & Start Crawling
    await user.click(screen.getByTestId('grabber-step-btn-4'));
    await user.click(screen.getByTestId('grabber-schedule-toggle'));
    await user.click(screen.getByTestId('grabber-start-on-startup'));

    sendSpy.mockClear();
    await user.click(screen.getByTestId('grabber-save-and-start'));

    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'save_grabber_project',
        config: expect.objectContaining({
          name: 'Rust Book Archive',
          start_url: 'https://doc.rust-lang.org/book/',
          layout_mode: 'flat_directory',
          forbid_parent_directory: true,
          domain_scope: 'include_subdomains',
          hide_duplicate_files: true,
          schedule: expect.objectContaining({ start_on_startup: true }),
        }),
      }),
    );
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'start_grabber_project',
      }),
    );
    // Switched to Results Workbench after starting crawl
    expect(screen.getByTestId('grabber-results-workbench')).toBeInTheDocument();
  });

  it('switches Results Workbench between Tree (tri-state), Flat List, and Thumbnail Grid, filters, and enqueues selected resources', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);
    const project = makeProject('grab-res-1');

    dispatchIncomingEnvelope({
      seq: 2,
      type: 'grabber_projects_list',
      projects: [project],
    });
    useGrabberStore.getState().openProject('grab-res-1', { viewMode: 'results' });

    const user = userEvent.setup();
    render(<GrabberWorkbench />);

    // Starts in Directory Tree view with all 4 resources selected
    expect(screen.getByTestId('grabber-view-tree')).toBeInTheDocument();
    expect(screen.getByTestId('grabber-tree-folder-assets')).toBeInTheDocument();

    // Uncheck assets folder via tri-state checkbox -> deselects both images inside assets/
    const assetsFolderCheck = screen.getByTestId(
      'grabber-folder-check-assets',
    ) as HTMLInputElement;
    expect(assetsFolderCheck.checked).toBe(true);
    await user.click(assetsFolderCheck);
    expect(assetsFolderCheck.checked).toBe(false);
    expect(screen.getByTestId('grabber-selected-stats')).toHaveTextContent('2');

    // Re-select one image inside assets/ -> folder checkbox becomes indeterminate!
    await user.click(screen.getByTestId('grabber-tree-file-hero.png'));
    expect(assetsFolderCheck.indeterminate).toBe(true);

    // Switch to Flat List view & filter to Images only
    await user.click(screen.getByTestId('grabber-layout-tab-flat'));
    expect(screen.getByTestId('grabber-view-flat')).toBeInTheDocument();
    await user.click(screen.getByTestId('grabber-chip-images'));
    expect(screen.getByTestId('grabber-flat-row-hero.png')).toBeInTheDocument();
    expect(screen.queryByTestId('grabber-flat-row-manual.pdf')).not.toBeInTheDocument();

    // Switch to Thumbnail Grid view & verify image preview + broken-image fallback
    await user.click(screen.getByTestId('grabber-layout-tab-thumbnails'));
    expect(screen.getByTestId('grabber-view-thumbnails')).toBeInTheDocument();
    const heroCard = screen.getByTestId('grabber-thumb-card-hero.png');
    const heroImg = within(heroCard).getByRole('img', { name: 'hero.png' });
    fireEvent.error(heroImg);
    expect(within(heroCard).getByText('预览不可用')).toBeInTheDocument();

    // Finalize Offline Links button appears in MirrorDirectory + rewrite_links_for_offline
    await user.click(screen.getByTestId('grabber-finalize-mirror'));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'finalize_grabber_mirror',
      project_id: 'grab-res-1',
    });

    // Enqueue Selected Resources sends exact selected URLs (3 currently selected)
    await user.click(screen.getByTestId('grabber-enqueue-selected'));
    expect(sendSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'enqueue_grabber_resources',
        project_id: 'grab-res-1',
        resource_urls: expect.arrayContaining([
          'https://docs.example.com/assets/hero.png',
          'https://docs.example.com/guide/manual.pdf',
          'https://docs.example.com/index.html',
        ]),
      }),
    );

    // Jump back to Step 1 shows redacted synced browser cookie badge!
    await user.click(screen.getByTestId('grabber-back-step-1'));
    expect(screen.getByTestId('grabber-step-1')).toBeInTheDocument();
    expect(screen.getByTestId('grabber-cookie-synced-badge')).toBeInTheDocument();
  });

  it('displays saved Grabber projects in Sidebar with crawling/scheduled indicators and right-click context actions', async () => {
    const sendSpy = vi.spyOn(dispatchMod, 'sendIpcCommand').mockReturnValue(true);

    const crawlingProj = makeProject('grab-live', {
      state: 'crawling',
      config: {
        ...createDefaultGrabberConfig('/dl'),
        project_id: 'grab-live',
        name: 'Active Crawl',
        start_url: 'https://live.example.com/',
        schedule: {
          start_enabled: true,
          start_time: '03:00',
          stop_enabled: false,
          stop_time: '',
          recurring: true,
          days_mask: 0x7f,
          start_on_startup: false,
          wake_from_sleep: false,
        },
      },
    });

    act(() => {
      dispatchIncomingEnvelope({
        seq: 10,
        type: 'grabber_projects_list',
        projects: [crawlingProj],
      });
    });

    const user = userEvent.setup();
    render(<App autoConnect={false} />);

    const item = screen.getByTestId('sidebar-grabber-grab-live');
    expect(item).toHaveTextContent('Active Crawl');
    expect(screen.getByTestId('sidebar-grabber-spinner-grab-live')).toBeInTheDocument();
    expect(screen.getByTestId('sidebar-grabber-scheduled-grab-live')).toBeInTheDocument();

    // Right-click -> Schedule opens Wizard Step 4
    fireEvent.contextMenu(item, { clientX: 100, clientY: 160 });
    const ctxMenu = screen.getByTestId('grabber-project-context-menu');
    await user.click(within(ctxMenu).getByRole('menuitem', { name: '定时计划' }));
    expect(screen.getByTestId('grabber-step-4')).toBeInTheDocument();

    // Right-click -> Stop Crawl sends stop_grabber_project
    fireEvent.contextMenu(item, { clientX: 100, clientY: 160 });
    const ctxMenu2 = screen.getByTestId('grabber-project-context-menu');
    await user.click(within(ctxMenu2).getByRole('menuitem', { name: '停止抓取' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'stop_grabber_project',
      project_id: 'grab-live',
    });

    // Right-click -> Delete Project sends delete_grabber_project and removes from sidebar
    fireEvent.contextMenu(item, { clientX: 100, clientY: 160 });
    const ctxMenu3 = screen.getByTestId('grabber-project-context-menu');
    await user.click(within(ctxMenu3).getByRole('menuitem', { name: '删除项目' }));
    expect(sendSpy).toHaveBeenCalledWith({
      type: 'delete_grabber_project',
      project_id: 'grab-live',
    });
    expect(screen.queryByTestId('sidebar-grabber-grab-live')).not.toBeInTheDocument();
  });
});
