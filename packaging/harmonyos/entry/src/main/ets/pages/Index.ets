import { webview } from '@kit.ArkWeb';
import { common } from '@kit.AbilityKit';
import admOhosNative from 'libadm_ohos.so';

/**
 * ADM HarmonyOS NEXT ArkTS + ArkWeb Host Page
 * Bridges `window.admNativeBridge` directly into the zero-JIT Rust `libadm_ohos.so` engine.
 */
class AdmJsProxy {
  dispatch(requestJson: string): string {
    return admOhosNative.dispatchJson(requestJson);
  }

  pollEvents(): string {
    return admOhosNative.pollEventsJson();
  }

  getStylesheet(): string {
    return admOhosNative.stylesheetBundle();
  }
}

@Entry
@Component
struct Index {
  private controller: webview.WebviewController = new webview.WebviewController();
  private bridge: AdmJsProxy = new AdmJsProxy();

  aboutToAppear(): void {
    const ctx = getContext(this) as common.UIAbilityContext;
    const dataDir = `${ctx.filesDir}/adm-data`;
    const downloadDir = `${ctx.filesDir}/downloads`;
    admOhosNative.init(dataDir, downloadDir);
  }

  aboutToDisappear(): void {
    admOhosNative.shutdown();
  }

  build() {
    Column() {
      Web({ src: $rawfile('workbench.html'), controller: this.controller })
        .javaScriptAccess(true)
        .domStorageAccess(true)
        .javaScriptProxy({
          object: this.bridge,
          name: 'admNativeBridge',
          methodList: ['dispatch', 'pollEvents', 'getStylesheet'],
          controller: this.controller,
        })
        .width('100%')
        .height('100%')
        .backgroundColor('#132117')
    }
    .width('100%')
    .height('100%')
    .backgroundColor('#132117')
  }
}
