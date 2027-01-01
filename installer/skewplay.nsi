; SkewPlay installer.
; Installs for the current user only (no administrator prompt). The folder is chosen on
; the first page (default %LOCALAPPDATA%\Programs\SkewPlay; an update reuses the last one), adds Start menu and desktop shortcuts and
; an Apps & features entry, installs the WebView2 Runtime if it is missing,
; then opens SkewPlay. Built by scripts/build-installer.sh.
Unicode true
!ifndef STAGE
  !error "Pass /DSTAGE=<folder with SkewPlay.exe, WebView2Loader.dll, tools\, skewplay.ico>"
!endif
!ifndef VERSION
  !define VERSION "4.0.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "SkewPlay-Setup.exe"
!endif
!define APP "SkewPlay"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SkewPlay"
; The app's name until build 2026.12.29. Those installs update by running this installer.
!define OLD_APP "NIGTUBE"
!define OLD_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NIGTUBE"
!define PINNED "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"
!define WEBVIEW2_GUID "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!include "MUI2.nsh"

Var OldDir

Name "${APP}"
OutFile "${OUTFILE}"
Icon "${STAGE}\skewplay.ico"
UninstallIcon "${STAGE}\skewplay.ico"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${APP}"
; An update goes where the last install went.
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow
BrandingText "${APP} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "ThrashVoid"
VIAddVersionKey "LegalCopyright" "ThrashVoid"

!define MUI_ICON "${STAGE}\skewplay.ico"
!define MUI_UNICON "${STAGE}\skewplay.ico"
!define MUI_ABORTWARNING
!define MUI_DIRECTORYPAGE_TEXT_TOP "Choose the folder to install ${APP} in. Your settings, history and downloads are kept in your user folders, whichever folder you choose. Folders that need administrator rights, such as Program Files, can't be used."
!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "${APP} is installed"
!define MUI_INSTFILESPAGE_FINISHHEADER_SUBTEXT "It opens in a moment."
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; An install under the old name that was put in a folder of its owner's choosing stays there.
; One in the default folder moves to the new default folder.
Function .onInit
  ReadRegStr $OldDir HKCU "${OLD_UNINST_KEY}" "InstallLocation"
  StrCmp $OldDir "" done
  StrCmp $OldDir "$LOCALAPPDATA\Programs\${OLD_APP}" done
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\${APP}" 0 done
  ReadRegStr $0 HKCU "${UNINST_KEY}" "InstallLocation"
  StrCmp $0 "" 0 done
  StrCpy $INSTDIR $OldDir
  done:
FunctionEnd

; Installing per user, without administrator rights: refuse system folders, which would fail.
Function .onVerifyInstDir
  StrLen $1 "$PROGRAMFILES"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$PROGRAMFILES" bad
  StrLen $1 "$PROGRAMFILES64"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$PROGRAMFILES64" bad
  StrLen $1 "$WINDIR"
  StrCpy $2 "$INSTDIR" $1
  StrCmp $2 "$WINDIR" bad
  Return
  bad:
  Abort
FunctionEnd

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
  DetailPrint "Closing SkewPlay if it is open…"
  nsExec::Exec 'taskkill /IM SkewPlay.exe /F'
  Pop $0
  nsExec::Exec 'taskkill /IM ${OLD_APP}.exe /F'
  Pop $0
  Sleep 400

  DetailPrint "Copying SkewPlay…"
  SetOutPath "$INSTDIR"
  ; A clean tools folder, so an update never mixes old and new helper files.
  RMDir /r "$INSTDIR\tools"
  File "${STAGE}\SkewPlay.exe"
  File "${STAGE}\WebView2Loader.dll"
  File "${STAGE}\skewplay.ico"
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
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\SkewPlay.exe" "" "$INSTDIR\SkewPlay.exe" 0
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\SkewPlay.exe" "" "$INSTDIR\SkewPlay.exe" 0
  CreateDirectory "$SMPROGRAMS\${APP} extras"
  CreateShortcut "$SMPROGRAMS\${APP} extras\${APP} (timing log).lnk" "$INSTDIR\SkewPlay.exe" "--trace" "$INSTDIR\SkewPlay.exe" 0 SW_SHOWNORMAL "" "Writes 'SkewPlay trace.txt' to your Desktop"
  CreateShortcut "$SMPROGRAMS\${APP} extras\Uninstall ${APP}.lnk" "$INSTDIR\Uninstall SkewPlay.exe"

  WriteUninstaller "$INSTDIR\Uninstall SkewPlay.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "ThrashVoid"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\SkewPlay.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall SkewPlay.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall SkewPlay.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 60000

  ; Remove what the old name left. Settings and sign-in are in the user's folders and stay.
  ; "Start with Windows" is carried over by the app itself.
  StrCmp $OldDir "" old_gone
  IfFileExists "$INSTDIR\SkewPlay.exe" 0 old_gone
    DetailPrint "Replacing ${OLD_APP}…"
    ; Someone who pinned the app to the taskbar keeps a pin that works.
    IfFileExists "${PINNED}\${OLD_APP}.lnk" 0 +2
      CreateShortcut "${PINNED}\${OLD_APP}.lnk" "$INSTDIR\SkewPlay.exe" "" "$INSTDIR\SkewPlay.exe" 0
    Delete "$SMPROGRAMS\${OLD_APP}.lnk"
    Delete "$DESKTOP\${OLD_APP}.lnk"
    RMDir /r "$SMPROGRAMS\${OLD_APP} extras"
    Delete "$OldDir\${OLD_APP}.exe"
    Delete "$OldDir\nigtube.ico"
    Delete "$OldDir\Uninstall ${OLD_APP}.exe"
    StrCmp $OldDir $INSTDIR same_folder
      Delete "$OldDir\WebView2Loader.dll"
      RMDir /r "$OldDir\tools"
      RMDir "$OldDir"
    same_folder:
    DeleteRegKey HKCU "${OLD_UNINST_KEY}"
  old_gone:

  DetailPrint "Opening SkewPlay…"
  Exec '"$INSTDIR\SkewPlay.exe"'
  SetAutoClose true
SectionEnd

Section "Uninstall"
  ; SkewPlay may be this account's screen saver.
  ReadRegStr $0 HKCU "Control Panel\Desktop" "SCRNSAVE.EXE"
  StrCmp $0 "$INSTDIR\SkewPlay.exe" 0 +2
  DeleteRegValue HKCU "Control Panel\Desktop" "SCRNSAVE.EXE"
  nsExec::Exec 'taskkill /IM SkewPlay.exe /F'
  Pop $0
  Sleep 400
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  RMDir /r "$SMPROGRAMS\${APP} extras"
  RMDir /r "$INSTDIR\tools"
  Delete "$INSTDIR\SkewPlay.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\skewplay.ico"
  Delete "$INSTDIR\Uninstall SkewPlay.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "SkewPlay"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${OLD_APP}"
  ; Settings, history and downloads in your user folders are kept.
SectionEnd
