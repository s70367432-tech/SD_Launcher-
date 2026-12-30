; Run from the sd-launcher workspace root:
; makensis installer\windows\SDLauncher.nsi

!define APP_NAME "SD LAUNCHER"
!define APP_PUBLISHER "SD GAMING"
!define APP_VERSION "0.1.0"
!define APP_EXE "SDLauncher.exe"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${__FILEDIR__}\SDLauncher-Setup.exe"
InstallDir "$PROGRAMFILES64\SD LAUNCHER"
RequestExecutionLevel admin

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File "${__FILEDIR__}\..\..\target\release\${APP_EXE}"
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  RMDir "$INSTDIR"
SectionEnd
