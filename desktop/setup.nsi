; Installs for the current person only, so Windows never asks for an administrator.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!insertmacro GetParameters
!insertmacro GetOptions
!define APP "Rusty Remote"
!define PROG "RustyRemote"
!define GONE "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PROG}"
Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${PROG}"
InstallDirRegKey HKCU "${GONE}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0"
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PROG}.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A running copy keeps its file in use. It needs a moment to save the place and close after starting an update.
!macro Wait un
Function ${un}WaitForApp
  StrCpy $0 0
  again:
    IfFileExists "$INSTDIR\${PROG}.exe" 0 done
    ClearErrors
    FileOpen $1 "$INSTDIR\${PROG}.exe" a
    IfErrors busy
    FileClose $1
    Goto done
  busy:
    IntOp $0 $0 + 1
    Sleep 500
    IntCmp $0 16 ask again again
  ask:
    IfSilent give
    MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "Close ${APP}, then choose Retry." IDRETRY retry
  give:
    Abort
  retry:
    StrCpy $0 14
    Goto again
  done:
FunctionEnd
!macroend
!insertmacro Wait ""
!insertmacro Wait "un."

Section
  Call WaitForApp
  SetOutPath "$INSTDIR"
  File "/oname=${PROG}.exe" "${EXE}"
  File "/oname=Licence.txt" "../LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${PROG}.exe"
  WriteRegStr HKCU "${GONE}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${GONE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${GONE}" "DisplayIcon" "$INSTDIR\${PROG}.exe"
  WriteRegStr HKCU "${GONE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${GONE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${GONE}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${GONE}" "NoModify" 1
  WriteRegDWORD HKCU "${GONE}" "NoRepair" 1
  ; Offers itself for magnet links and .torrent files. Windows lets the person choose; nothing is taken over.
  !macro Kind id about
    WriteRegStr HKCU "Software\Classes\${PROG}.${id}" "" "${about}"
    WriteRegStr HKCU "Software\Classes\${PROG}.${id}\DefaultIcon" "" "$INSTDIR\${PROG}.exe,0"
    WriteRegStr HKCU "Software\Classes\${PROG}.${id}\shell\open\command" "" '"$INSTDIR\${PROG}.exe" "%1"'
  !macroend
  !insertmacro Kind magnet "Magnet link"
  !insertmacro Kind torrent "Torrent file"
  WriteRegStr HKCU "Software\Classes\${PROG}.magnet" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\.torrent\OpenWithProgids" "${PROG}.torrent" ""
  WriteRegStr HKCU "Software\${PROG}\Capabilities" "ApplicationName" "${APP}"
  WriteRegStr HKCU "Software\${PROG}\Capabilities" "ApplicationDescription" "Control qBittorrent and Transmission"
  WriteRegStr HKCU "Software\${PROG}\Capabilities\URLAssociations" "magnet" "${PROG}.magnet"
  WriteRegStr HKCU "Software\${PROG}\Capabilities\FileAssociations" ".torrent" "${PROG}.torrent"
  WriteRegStr HKCU "Software\RegisteredApplications" "${APP}" "Software\${PROG}\Capabilities"
  ; An update started by the app opens it again.
  ${GetParameters} $R0
  ${GetOptions} $R0 "/RELAUNCH" $R1
  IfErrors +2
    Exec '"$INSTDIR\${PROG}.exe"'
SectionEnd

Section "Uninstall"
  Call un.WaitForApp
  Delete "$INSTDIR\${PROG}.exe"
  Delete "$INSTDIR\Licence.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${GONE}"
  DeleteRegKey HKCU "Software\Classes\${PROG}.magnet"
  DeleteRegKey HKCU "Software\Classes\${PROG}.torrent"
  DeleteRegValue HKCU "Software\Classes\.torrent\OpenWithProgids" "${PROG}.torrent"
  DeleteRegKey HKCU "Software\${PROG}"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${APP}"
  IfSilent keep
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your servers and settings from this computer? Nothing on the servers is touched." IDNO keep
    RMDir /r "$LOCALAPPDATA\${PROG}"
  keep:
SectionEnd
