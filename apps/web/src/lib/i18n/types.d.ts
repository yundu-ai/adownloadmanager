import type common from "@/locales/en/common.json"
import type docs from "@/locales/en/docs.json"
import type download from "@/locales/en/download.json"
import type home from "@/locales/en/home.json"
import type plugins from "@/locales/en/plugins.json"
import type submit from "@/locales/en/submit.json"

declare module "i18next" {
  interface CustomTypeOptions {
    defaultNS: "common"
    resources: {
      common: typeof common
      home: typeof home
      download: typeof download
      plugins: typeof plugins
      submit: typeof submit
      docs: typeof docs
    }
  }
}
