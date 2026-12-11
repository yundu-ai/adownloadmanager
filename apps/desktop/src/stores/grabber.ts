import { create } from 'zustand';
import type { GrabberProjectStatusDto, GrabberTemplateDto } from '@/ipc/types';

export type GrabberWizardStep = 1 | 2 | 3 | 4;
export type GrabberViewMode = 'wizard' | 'results';
export type GrabberResultLayout = 'tree' | 'flat' | 'thumbnails';

export interface GrabberState {
  projects: GrabberProjectStatusDto[];
  templates: GrabberTemplateDto[];
  activeProjectId: string | null;
  wizardStep: GrabberWizardStep;
  viewMode: GrabberViewMode;
  resultLayout: GrabberResultLayout;
  setProjects: (projects: GrabberProjectStatusDto[]) => void;
  upsertProject: (project: GrabberProjectStatusDto) => void;
  removeProject: (projectId: string) => void;
  setTemplates: (templates: GrabberTemplateDto[]) => void;
  setActiveProjectId: (projectId: string | null) => void;
  setWizardStep: (step: GrabberWizardStep) => void;
  setViewMode: (mode: GrabberViewMode) => void;
  setResultLayout: (layout: GrabberResultLayout) => void;
  openNewProject: () => void;
  openProject: (
    projectId: string,
    options?: {
      viewMode?: GrabberViewMode;
      wizardStep?: GrabberWizardStep;
    },
  ) => void;
  reset: () => void;
}

const initialState = {
  projects: [] as GrabberProjectStatusDto[],
  templates: [] as GrabberTemplateDto[],
  activeProjectId: null as string | null,
  wizardStep: 1 as GrabberWizardStep,
  viewMode: 'wizard' as GrabberViewMode,
  resultLayout: 'tree' as GrabberResultLayout,
};

export const useGrabberStore = create<GrabberState>((set, get) => ({
  ...initialState,
  setProjects: (projects) =>
    set((prev) => {
      const stillExists =
        prev.activeProjectId !== null &&
        projects.some((p) => p.config.project_id === prev.activeProjectId);
      return {
        projects,
        activeProjectId: stillExists ? prev.activeProjectId : null,
      };
    }),
  upsertProject: (project) =>
    set((prev) => {
      const idx = prev.projects.findIndex(
        (p) => p.config.project_id === project.config.project_id,
      );
      if (idx >= 0) {
        const next = [...prev.projects];
        next[idx] = project;
        return { projects: next };
      }
      return {
        projects: [...prev.projects, project].sort((a, b) =>
          (a.config.name || a.config.start_url).localeCompare(
            b.config.name || b.config.start_url,
          ),
        ),
      };
    }),
  removeProject: (projectId) =>
    set((prev) => {
      const next = prev.projects.filter((p) => p.config.project_id !== projectId);
      const clearedActive = prev.activeProjectId === projectId;
      return {
        projects: next,
        activeProjectId: clearedActive ? null : prev.activeProjectId,
        viewMode: clearedActive ? 'wizard' : prev.viewMode,
        wizardStep: clearedActive ? 1 : prev.wizardStep,
      };
    }),
  setTemplates: (templates) => set({ templates }),
  setActiveProjectId: (activeProjectId) => set({ activeProjectId }),
  setWizardStep: (wizardStep) => set({ wizardStep }),
  setViewMode: (viewMode) => set({ viewMode }),
  setResultLayout: (resultLayout) => set({ resultLayout }),
  openNewProject: () =>
    set({
      activeProjectId: null,
      wizardStep: 1,
      viewMode: 'wizard',
    }),
  openProject: (projectId, options) => {
    const found = get().projects.find((p) => p.config.project_id === projectId);
    const defaultView: GrabberViewMode =
      found && (found.state === 'crawling' || found.resources.length > 0)
        ? 'results'
        : 'wizard';
    set({
      activeProjectId: projectId,
      viewMode: options?.viewMode ?? defaultView,
      wizardStep: options?.wizardStep ?? 1,
    });
  },
  reset: () => set(initialState),
}));
