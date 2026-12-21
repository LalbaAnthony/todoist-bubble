; Windows installer of Bubble for Todoist (docs/specs.md, section 7.5; lot 10 decisions), built by
; packaging/package.sh:
;
;   makensis -INPUTCHARSET UTF8 -DVERSION=<semver> -DVERSION_NUMERIC=<a.b.c.d> -DSOURCE=<folder>
;            -DICON=<ico file> -DOUTFILE=<setup.exe> installer.nsi
;
; SOURCE holds todoist-bubble.exe, the licenses and the README. The install is for the current user
; (%LOCALAPPDATA%\Programs, no elevation) or, for an administrator who picks it, for all users
; (Program Files). The uninstaller removes the autostart entry the app writes for the user running
; it, and offers to delete that user's settings, cache, logs and saved token.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!macro REQUIRE_DEFINE NAME
  !ifndef ${NAME}
    !error "${NAME} must be defined on the command line"
  !endif
!macroend
!insertmacro REQUIRE_DEFINE VERSION
!insertmacro REQUIRE_DEFINE VERSION_NUMERIC
!insertmacro REQUIRE_DEFINE SOURCE
!insertmacro REQUIRE_DEFINE ICON
!insertmacro REQUIRE_DEFINE OUTFILE

!define APP_NAME "Bubble for Todoist"
!define APP_EXE "todoist-bubble.exe"
; The uninstall key, the app's data folders and its autostart value are named after the binary.
!define APP_ID "todoist-bubble"
!define PUBLISHER "Anthony Lalba"
!define URL "https://github.com/LalbaAnthony/todoist-bubble"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
; The app's autostart entry (crates/app/src/autostart.rs, through auto-launch): the Run value and
; the Task Manager state Windows keeps next to it.
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define STARTUP_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; The saved token: a generic credential named <account>.<service> (crates/app/src/token_store.rs).
!define TOKEN_CREDENTIAL "api-token.todoist-bubble"
!define CRED_TYPE_GENERIC 1

Name "${APP_NAME}"
OutFile "${OUTFILE}"

; Per user or per machine: the choice is offered to administrators, per user first; a previous
; install's mode and folder are found again through its uninstall key.
!define MULTIUSER_EXECUTIONLEVEL Highest
!define MULTIUSER_MUI
!define MULTIUSER_INSTALLMODE_COMMANDLINE
!define MULTIUSER_INSTALLMODE_DEFAULT_CURRENTUSER
!define MULTIUSER_INSTALLMODE_INSTDIR "${APP_NAME}"
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_KEY "${UNINSTALL_KEY}"
!define MULTIUSER_INSTALLMODE_INSTDIR_REGISTRY_VALUENAME "InstallLocation"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_KEY "${UNINSTALL_KEY}"
!define MULTIUSER_INSTALLMODE_DEFAULT_REGISTRY_VALUENAME "InstallLocation"
!define MULTIUSER_USE_PROGRAMFILES64

!include FileFunc.nsh
!include LogicLib.nsh
!include MultiUser.nsh
!include MUI2.nsh
!include nsDialogs.nsh
!include WinMessages.nsh

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"

Var DeleteDataBox
Var DeleteData

; Pages

!insertmacro MULTIUSER_PAGE_INSTALLMODE
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE DirectoryLeave
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp
!insertmacro MUI_PAGE_FINISH

!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.ConfirmShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE un.ConfirmLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Languages: the one of Windows when it is French, English otherwise.

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString RUNNING_TEXT ${LANG_ENGLISH} "${APP_NAME} is open. Quit it from its menu, then click Retry."
LangString RUNNING_TEXT ${LANG_FRENCH} "${APP_NAME} est ouvert. Quittez-le depuis son menu, puis cliquez sur Réessayer."
LangString DELETE_DATA_TEXT ${LANG_ENGLISH} "Also delete my settings, cache, logs and saved token"
LangString DELETE_DATA_TEXT ${LANG_FRENCH} "Supprimer aussi mes réglages, le cache, les logs et le jeton enregistré"

VIProductVersion "${VERSION_NUMERIC}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "${APP_NAME} installer"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "CompanyName" "${PUBLISHER}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "${PUBLISHER}"

; Whether the app runs: pushes 1 or 0. The executable of this install is locked while anyone runs
; it; an instance started from elsewhere listens on \\.\pipe\todoist-bubble-<user>
; (crates/app/src/single_instance.rs), which listing the pipes finds without connecting to it.
!macro IS_RUNNING_FUNCTION PREFIX
  Function ${PREFIX}IsRunning
    Push $0
    Push $1
    Push $2
    StrCpy $2 0
    ${If} ${FileExists} "$INSTDIR\${APP_EXE}"
      ClearErrors
      FileOpen $0 "$INSTDIR\${APP_EXE}" a
      ${If} ${Errors}
        StrCpy $2 1
      ${Else}
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} $2 == 0
      ClearErrors
      FindFirst $0 $1 "\\.\pipe\${APP_ID}-*"
      ${IfNot} ${Errors}
        ${If} $1 != ""
          StrCpy $2 1
        ${EndIf}
        FindClose $0
      ${EndIf}
    ${EndIf}
    StrCpy $0 $2
    Pop $2
    Pop $1
    Exch $0
  FunctionEnd
!macroend
!insertmacro IS_RUNNING_FUNCTION ""
!insertmacro IS_RUNNING_FUNCTION "un."

; Asks the user to quit the app while it runs: pushes 1 once it is closed, 0 when the user cancels.
!macro WAIT_UNTIL_CLOSED_FUNCTION PREFIX
  Function ${PREFIX}WaitUntilClosed
    Push $0
    ${Do}
      Call ${PREFIX}IsRunning
      Pop $0
      ${If} $0 == 0
        StrCpy $0 1
        ${ExitDo}
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(RUNNING_TEXT)" IDRETRY retry
      StrCpy $0 0
      ${ExitDo}
      retry:
    ${Loop}
    Exch $0
  FunctionEnd
!macroend
!insertmacro WAIT_UNTIL_CLOSED_FUNCTION ""
!insertmacro WAIT_UNTIL_CLOSED_FUNCTION "un."

Function .onInit
  SetRegView 64
  !insertmacro MULTIUSER_INIT
FunctionEnd

Function un.onInit
  SetRegView 64
  !insertmacro MULTIUSER_UNINIT
FunctionEnd

; The chosen folder is known here: its executable must not be running.
Function DirectoryLeave
  Call WaitUntilClosed
  Pop $0
  ${If} $0 == 0
    Abort
  ${EndIf}
FunctionEnd

; Through Explorer, so that the app runs as the user and never with the installer's elevation.
Function LaunchApp
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${APP_EXE}"'
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  File "${SOURCE}\${APP_EXE}"
  File "${SOURCE}\LICENSE-MIT"
  File "${SOURCE}\LICENSE-APACHE"
  File "${SOURCE}\README.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}"

  ; SHCTX is HKLM for all users and HKCU for the current user.
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "URLInfoAbout" "${URL}"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe" /$MultiUser.InstallMode'
  WriteRegStr SHCTX "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /$MultiUser.InstallMode /S'
  WriteRegDWORD SHCTX "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD SHCTX "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD SHCTX "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

; The checkbox under the folder on the confirmation page, unchecked.
Function un.ConfirmShow
  ; The page is the inner dialog of the installer window.
  FindWindow $0 "#32770" "" $HWNDPARENT
  ; Its place, in dialog units: below the folder field, the page's whole width.
  System::Call "*(i 0, i 70, i 300, i 82) p .r1"
  System::Call "user32::MapDialogRect(p r0, p r1)"
  System::Call "*$1(i .r2, i .r3, i .r4, i .r5)"
  System::Free $1
  IntOp $4 $4 - $2
  IntOp $5 $5 - $3
  IntOp $6 ${WS_CHILD} | ${WS_VISIBLE}
  IntOp $6 $6 | ${WS_TABSTOP}
  IntOp $6 $6 | ${BS_AUTOCHECKBOX}
  System::Call 'user32::CreateWindowExW(i 0, w "BUTTON", w "$(DELETE_DATA_TEXT)", i r6, i r2, i r3, i r4, i r5, p r0, p 0, p 0, p 0) p .s'
  Pop $DeleteDataBox
  SendMessage $0 ${WM_GETFONT} 0 0 $1
  SendMessage $DeleteDataBox ${WM_SETFONT} $1 1
FunctionEnd

Function un.ConfirmLeave
  SendMessage $DeleteDataBox ${BM_GETCHECK} 0 0 $DeleteData
  Call un.WaitUntilClosed
  Pop $0
  ${If} $0 == 0
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\LICENSE-MIT"
  Delete "$INSTDIR\LICENSE-APACHE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  DeleteRegKey SHCTX "${UNINSTALL_KEY}"

  ; The autostart entry of the user running the uninstaller.
  DeleteRegValue HKCU "${RUN_KEY}" "${APP_ID}"
  DeleteRegValue HKCU "${STARTUP_APPROVED_KEY}" "${APP_ID}"

  ${If} $DeleteData == ${BST_CHECKED}
    ; The folders of docs/specs.md, section 6.5, for the user running the uninstaller.
    SetShellVarContext current
    RMDir /r "$APPDATA\${APP_ID}"
    RMDir /r "$LOCALAPPDATA\${APP_ID}"
    ; An absent credential is not an error.
    System::Call 'advapi32::CredDeleteW(w "${TOKEN_CREDENTIAL}", i ${CRED_TYPE_GENERIC}, i 0) i .r0'
  ${EndIf}
SectionEnd
