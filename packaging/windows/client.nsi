; Installs the PolymerVCS desktop client and the pvcs command-line client, which goes on PATH.
!define PRODUCT "PolymerVCS"
!define FILE_NAME "polymervcs"
!include common.nsh

!define POWERSHELL '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass'
!define WEBVIEW2_KEY "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!define MUI_ICON "../../gui/assets/favicon.ico"
!define MUI_UNICON "../../gui/assets/favicon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Start ${PRODUCT}"
!define MUI_FINISHPAGE_RUN_FUNCTION StartUnelevated
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

Function .onInit
    !insertmacro CheckSystem
    !insertmacro UseInstalledDir
FunctionEnd

Function un.onInit
    !insertmacro CheckSystem
FunctionEnd

; Setup runs elevated, and so would anything it starts. Explorer starts the app as the signed-in user instead.
Function StartUnelevated
    Exec '"$WINDIR\explorer.exe" "$INSTDIR\pvcsgui.exe"'
FunctionEnd

; Sets $0 to the installed WebView2 Runtime's version, or to "" when there's none. Machine-wide runtimes register in the
; 32-bit view, and per-user ones in HKCU.
Function GetWebView2Version
    ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW2_KEY}" pv
    ${If} $0 == ""
    ${OrIf} $0 == "0.0.0.0"
        ReadRegStr $0 HKCU "Software\${WEBVIEW2_KEY}" pv
    ${EndIf}
    ${If} $0 == "0.0.0.0"
        StrCpy $0 ""
    ${EndIf}
FunctionEnd

; The GUI needs the WebView2 Runtime. Windows 11 and most Windows 10 PCs have it, so Microsoft's bootstrapper only runs
; when it's missing. It downloads the latest runtime and installs it machine-wide.
Function InstallWebView2
    Call GetWebView2Version
    ${If} $0 != ""
        Return
    ${EndIf}
    DetailPrint "Installing the Microsoft Edge WebView2 Runtime..."
    InitPluginsDir
    File "/oname=$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" "..\..\dist\client\MicrosoftEdgeWebview2Setup.exe"
    ${Do}
        ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install' $1
        Call GetWebView2Version
        ${If} $1 == 0
        ${OrIf} $0 != ""
            Return
        ${EndIf}
        ${IfNot} ${Cmd} `MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "Couldn't install the Microsoft Edge WebView2 Runtime (error $1), which ${PRODUCT} needs. Check the internet connection, then retry." /SD IDCANCEL IDRETRY`
            Abort
        ${EndIf}
    ${Loop}
FunctionEnd

; Windows won't replace a program that's running, and a silent setup, such as WinGet's, would skip the file and carry on.
; So this stops setup while it can still leave the installed version as it was. WinGet knows the exit code as
; packageInUse, from the manifest in packaging/winget.
!macro CheckNotRunning FILE
    ${If} ${FileExists} "${FILE}"
        ${Do}
            ClearErrors
            FileOpen $0 "${FILE}" a
            ${IfNot} ${Errors}
                FileClose $0
                ${ExitDo}
            ${EndIf}
            ${IfNot} ${Cmd} `MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "${FILE} is in use. Close it, then retry." /SD IDCANCEL IDRETRY`
                SetErrorLevel 32 ; ERROR_SHARING_VIOLATION
                Abort
            ${EndIf}
        ${Loop}
    ${EndIf}
!macroend

Section
    !insertmacro CheckNotRunning "$INSTDIR\pvcsgui.exe"
    !insertmacro CheckNotRunning "$INSTDIR\bin\pvcs.exe"
    ; Before any files are copied, so cancelling leaves nothing behind.
    Call InstallWebView2

    SetOutPath "$INSTDIR"
    ; Asset file names change between versions, so the old ones go first.
    RMDir /r "$INSTDIR\assets"
    File "..\..\dist\client\pvcsgui.exe"
    File /r "..\..\dist\client\assets"
    File "/oname=polymervcs.ico" "..\..\gui\assets\favicon.ico"
    ; pvcs gets a folder of its own, so PATH doesn't pick up the uninstaller as well.
    SetOutPath "$INSTDIR\bin"
    File "..\..\dist\client\pvcs.exe"

    SetOutPath "$INSTDIR"
    SetShellVarContext all
    CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\pvcsgui.exe" "" "$INSTDIR\polymervcs.ico"

    ; NSIS strings are too short to edit PATH safely, so PowerShell does it.
    InitPluginsDir
    File "/oname=$PLUGINSDIR\path.ps1" "path.ps1"
    nsExec::ExecToLog '${POWERSHELL} -File "$PLUGINSDIR\path.ps1" -Folder "$INSTDIR\bin"'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_ICONEXCLAMATION "Couldn't add $INSTDIR\bin to PATH, so pvcs won't run from a terminal until it's added." /SD IDOK
    ${EndIf}
    SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000

    !insertmacro WriteUninstaller polymervcs.ico
SectionEnd

Section Uninstall
    InitPluginsDir
    File "/oname=$PLUGINSDIR\path.ps1" "path.ps1"
    nsExec::ExecToLog '${POWERSHELL} -File "$PLUGINSDIR\path.ps1" -Folder "$INSTDIR\bin" -Remove'
    Pop $0
    SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000

    SetShellVarContext all
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    Delete "$INSTDIR\pvcsgui.exe"
    Delete "$INSTDIR\polymervcs.ico"
    RMDir /r "$INSTDIR\assets"
    Delete "$INSTDIR\bin\pvcs.exe"
    RMDir "$INSTDIR\bin"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd
