; ADM Windows NSIS Installer Script (supports interactive & `/S` silent unattended installs)
; Bundles adm-desktop.exe, adm-daemon.exe, and adm-native-host.exe while preserving %LOCALAPPDATA%\ADM.
;
; Build example:
;   makensis /DAPP_VERSION=0.1.0 /DBIN_DIR=..\..\target\release /DOUT_FILE=dist\ADM-0.1.0-windows-x64-setup.exe installer.nsi
; Silent unattended install example:
;   ADM-0.1.0-windows-x64-setup.exe /S
;   ADM-0.1.0-windows-x64-setup.exe /S /D=C:\Tools\ADM

Unicode True
SetCompressor /SOLID lzma

!ifndef APP_VERSION
  !define APP_VERSION "0.1.0"
!endif
!ifndef BIN_DIR
  !define BIN_DIR "..\..\target\release"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "..\icons\adm.ico"
!endif
!ifndef LICENSE_FILE
  !define LICENSE_FILE "..\..\LICENSE"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "ADM-${APP_VERSION}-windows-x64-setup.exe"
!endif

!define APP_NAME "ADM"
!define APP_FULL_NAME "ADM - A Download Manager"
!define APP_PUBLISHER "ADM Contributors"
!define APP_URL "https://github.com/adownloadmanager/adownloadmanager"
!define APP_EXE "adm-desktop.exe"
!define DAEMON_EXE "adm-daemon.exe"
!define NATIVE_HOST_EXE "adm-native-host.exe"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ADM"

Name "${APP_FULL_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\ADM"
InstallDirRegKey HKCU "${UNINSTALL_REG_KEY}" "InstallLocation"
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${LICENSE_FILE}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Function StopRunningProcesses
  ; Gracefully stop active ADM processes before overwriting binaries during upgrades.
  nsExec::ExecToLog 'taskkill /F /IM "${APP_EXE}"'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM "${DAEMON_EXE}"'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM "${NATIVE_HOST_EXE}"'
  Pop $0
  Sleep 400
FunctionEnd

Function un.StopRunningProcesses
  nsExec::ExecToLog 'taskkill /F /IM "${APP_EXE}"'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM "${DAEMON_EXE}"'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM "${NATIVE_HOST_EXE}"'
  Pop $0
  Sleep 400
FunctionEnd

Section "ADM Core (Desktop, Daemon & Native Host)" SecCore
  SectionIn RO
  Call StopRunningProcesses

  SetOutPath "$INSTDIR"

  ; Install the 3 sibling pure-Rust executables (required for sibling auto-launch & Native Messaging)
  File "${BIN_DIR}\${APP_EXE}"
  File "${BIN_DIR}\${DAEMON_EXE}"
  File "${BIN_DIR}\${NATIVE_HOST_EXE}"
  File "${LICENSE_FILE}"

  ; Preserve %LOCALAPPDATA%\ADM (adm.db, tasks, categories, queues, ipc_token, desktop_ui_prefs.json)
  ; across all upgrades — installer NEVER deletes or overwrites user data directory.

  ; Start Menu shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0

  ; Desktop shortcut
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

  ; Uninstaller & Add/Remove Programs registration
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0

  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_FULL_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Call un.StopRunningProcesses

  ; Remove installed binaries & shortcuts only; intentionally preserve %LOCALAPPDATA%\ADM user DB/settings.
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${DAEMON_EXE}"
  Delete "$INSTDIR\${NATIVE_HOST_EXE}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
SectionEnd
