; NIGTUBE one-click installer.
; Installs for the current user only (no administrator prompt) into
; %LOCALAPPDATA%\Programs\NIGTUBE, adds Start menu and desktop shortcuts and
; an Apps & features entry, installs the WebView2 Runtime if it is missing,
; then opens NIGTUBE. Built by scripts/build-installer.sh.
Unicode true
!ifndef STAGE
  !error "Pass /DSTAGE=<folder with NIGTUBE.exe, WebView2Loader.dll, tools\, nigtube.ico>"
!endif
!ifndef VERSION
  !define VERSION "4.0.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "NIGTUBE-Setup.exe"
!endif
!define APP "NIGTUBE"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NIGTUBE"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "${OUTFILE}"
!ifdef SIGN
  ; Sign the generated uninstaller and the finished installer (a no-op without a certificate).
  !uninstfinalize '"${SIGN}" "%1"' = 0
  !finalize '"${SIGN}" "%1"' = 0
!endif
Icon "${STAGE}\nigtube.ico"
UninstallIcon "${STAGE}\nigtube.ico"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true
BrandingText "${APP} ${VERSION}"
Caption "Installing ${APP}"
SubCaption 3 " "
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "ThrashVoid"
VIAddVersionKey "LegalCopyright" "ThrashVoid"

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Function WebView2Present
  ; Per-machine or per-user WebView2 Runtime, as Microsoft documents.
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 found
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 found
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW2_GUID}" "pv"
  StrCmp $0 "" 0 found
  StrCpy $0 ""
  Return
  found:
  StrCmp $0 "0.0.0.0" 0 +2
  StrCpy $0 ""
FunctionEnd

Section "Install"
  SetDetailsPrint textonly
  DetailPrint "Closing NIGTUBE if it is open…"
  nsExec::Exec 'taskkill /IM NIGTUBE.exe /F'
  Pop $0
  Sleep 400

  DetailPrint "Copying NIGTUBE…"
  SetOutPath "$INSTDIR"
  ; A clean tools folder, so an update never mixes old and new helper files.
  RMDir /r "$INSTDIR\tools"
  File "${STAGE}\NIGTUBE.exe"
  File "${STAGE}\WebView2Loader.dll"
  File "${STAGE}\nigtube.ico"
  File /r "${STAGE}\tools"

  Call WebView2Present
  StrCmp $0 "" 0 webview_ok
    DetailPrint "Installing Microsoft Edge WebView2 Runtime…"
    SetOutPath "$PLUGINSDIR"
    File "${STAGE}\MicrosoftEdgeWebview2Setup.exe"
    ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install'
    SetOutPath "$INSTDIR"
  webview_ok:

  DetailPrint "Adding shortcuts…"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\NIGTUBE.exe" "" "$INSTDIR\NIGTUBE.exe" 0
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\NIGTUBE.exe" "" "$INSTDIR\NIGTUBE.exe" 0
  CreateDirectory "$SMPROGRAMS\${APP} extras"
  CreateShortcut "$SMPROGRAMS\${APP} extras\${APP} (timing log).lnk" "$INSTDIR\NIGTUBE.exe" "--trace" "$INSTDIR\NIGTUBE.exe" 0 SW_SHOWNORMAL "" "Writes 'NIGTUBE trace.txt' to your Desktop"
  CreateShortcut "$SMPROGRAMS\${APP} extras\Uninstall ${APP}.lnk" "$INSTDIR\Uninstall NIGTUBE.exe"

  WriteUninstaller "$INSTDIR\Uninstall NIGTUBE.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "ThrashVoid"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\NIGTUBE.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall NIGTUBE.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall NIGTUBE.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 60000

  DetailPrint "Opening NIGTUBE…"
  Exec '"$INSTDIR\NIGTUBE.exe"'
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM NIGTUBE.exe /F'
  Pop $0
  Sleep 400
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  RMDir /r "$SMPROGRAMS\${APP} extras"
  RMDir /r "$INSTDIR\tools"
  Delete "$INSTDIR\NIGTUBE.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\nigtube.ico"
  Delete "$INSTDIR\Uninstall NIGTUBE.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  ; Settings, history and downloads in your user folders are kept.
SectionEnd
