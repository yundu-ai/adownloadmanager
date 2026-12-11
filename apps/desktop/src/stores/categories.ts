import { create } from 'zustand';
import type { CategoryRule } from '@/ipc/types';

export interface CategoriesState {
  categories: CategoryRule[];
  setCategories: (categories: CategoryRule[]) => void;
  reset: () => void;
}

export const useCategoriesStore = create<CategoriesState>((set) => ({
  categories: [],
  setCategories: (categories) =>
    set({
      categories: [...categories].sort((a, b) => a.sort_order - b.sort_order),
    }),
  reset: () => set({ categories: [] }),
}));
