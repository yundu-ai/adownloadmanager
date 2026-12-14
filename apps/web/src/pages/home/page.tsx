import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { PageTransition } from "@/components/common/motion/page-transition"

import { ArchitectureSection } from "./architecture/section"
import { FaqSection } from "./sections/faq"
import { HeroSection } from "./hero/section"
import { PipelineStatementSection } from "./sections/pipeline-statement"
import { PlatformsSection } from "./sections/platforms"
import { PluginHubSection } from "./sections/plugin-hub"
import { WorkbenchSection } from "./workbench/section"

export function HomePage({ featuredPlugins }: { featuredPlugins: RegistryPluginSummary[] }) {
  return (
    <PageTransition mode="lateral">
      <div className="full-width">
        <HeroSection />
        <WorkbenchSection />
        <PipelineStatementSection />
        <ArchitectureSection />
        <PluginHubSection plugins={featuredPlugins} />
        <PlatformsSection />
        <FaqSection />
      </div>
    </PageTransition>
  )
}
