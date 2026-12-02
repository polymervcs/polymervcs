; Installs the PolymerVCS server as a Windows service, which shawl runs as LocalService.
!define PRODUCT "PolymerVCS Server"
!define FILE_NAME "polymervcs-server"
!define SERVICE "polymervcs-server"
!include common.nsh

Var DataDir
Var ServiceExists

; Stopping the service sends the server ctrl-C, which ends it with STATUS_CONTROL_C_EXIT (-1073741510), so that's
; passed as a clean exit. shawl restarts the server whenever it exits with anything other than 0.
!define SERVICE_COMMAND '"$INSTDIR\shawl.exe" run --name ${SERVICE} --cwd "$DataDir" --log-dir "$DataDir\logs" --log-as shawl --log-cmd-as pvcsserver --pass 0,-1073741510 --restart-delay 5000 --stop-timeout 10000 -- "$INSTDIR\pvcsserver.exe"'
!define SERVICE_ACCOUNT "NT AUTHORITY\LocalService"
!define SERVICE_WIN32_OWN_PROCESS 16
!define SERVICE_AUTO_START 2
!define ERROR_SERVICE_NOT_ACTIVE 1062

!define MUI_ICON "../../server/assets/favicon.ico"
!define MUI_UNICON "../../server/assets/favicon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_TEXT "${PRODUCT} runs as the ${SERVICE} Windows service, on port 3000 unless its config says otherwise.$\r$\n$\r$\nIts config, databases and logs are in $DataDir. Restart the service after changing config.json there."
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

; The server keeps its data in .pvcs-server in its home folder, which for LocalService is that account's profile.
!macro FindDataDir
    ReadRegStr $DataDir HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\S-1-5-19" ProfileImagePath
    ${If} $DataDir == ""
        StrCpy $DataDir "%SystemRoot%\ServiceProfiles\LocalService"
    ${EndIf}
    ExpandEnvStrings $DataDir $DataDir
    StrCpy $DataDir "$DataDir\.pvcs-server"
!macroend

; Stops setup with the reason SimpleSC's error code in $0 gives.
!macro ServiceError ACTION
    SimpleSC::GetErrorMessage $0
    Pop $1
    MessageBox MB_ICONSTOP "Couldn't ${ACTION} the ${SERVICE} service: $1" /SD IDOK
    Abort
!macroend

Function .onInit
    !insertmacro CheckSystem
    !insertmacro UseInstalledDir
    !insertmacro FindDataDir
FunctionEnd

Function un.onInit
    !insertmacro CheckSystem
    !insertmacro FindDataDir
FunctionEnd

Section
    ; ExistsService returns 0 when the service exists. An installed server has to stop before its files can be
    ; replaced.
    SimpleSC::ExistsService ${SERVICE}
    Pop $ServiceExists
    ${If} $ServiceExists == 0
        SimpleSC::StopService ${SERVICE} 1 30
        Pop $0
        ${If} $0 != 0
        ${AndIf} $0 != ${ERROR_SERVICE_NOT_ACTIVE}
            !insertmacro ServiceError "stop"
        ${EndIf}
    ${EndIf}

    SetOutPath "$INSTDIR"
    ; Asset file names change between versions, so the old ones go first.
    RMDir /r "$INSTDIR\public"
    File "/oname=pvcsserver.exe" "../../dist/server/server.exe"
    File /r "../../dist/server/public"
    File "../../dist/server/shawl.exe"
    File "/oname=shawl-license.txt" "../../dist/server/shawl-LICENSE"
    ; Setup uses the SimpleSC plugin, so its licence ships too.
    File "/oname=simplesc-license.txt" "../../dist/server/simplesc-LICENSE"
    File "/oname=polymervcs-server.ico" "../../server/assets/favicon.ico"
    CreateDirectory "$DataDir"

    ${If} $ServiceExists == 0
        ; Keeps any account or start type an admin has changed.
        SimpleSC::SetServiceBinaryPath ${SERVICE} '${SERVICE_COMMAND}'
        Pop $0
        ${If} $0 != 0
            !insertmacro ServiceError "update"
        ${EndIf}
    ${Else}
        SimpleSC::InstallService ${SERVICE} "${PRODUCT}" ${SERVICE_WIN32_OWN_PROCESS} ${SERVICE_AUTO_START} '${SERVICE_COMMAND}' "" "${SERVICE_ACCOUNT}" ""
        Pop $0
        ${If} $0 != 0
            !insertmacro ServiceError "create"
        ${EndIf}
        SimpleSC::SetServiceDelayedAutoStartInfo ${SERVICE} 1
        Pop $0
    ${EndIf}
    SimpleSC::SetServiceDescription ${SERVICE} "Server for the PolymerVCS version control system."
    Pop $0

    nsExec::ExecToLog '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="${PRODUCT}"'
    Pop $0
    nsExec::ExecToLog '"$SYSDIR\netsh.exe" advfirewall firewall add rule name="${PRODUCT}" dir=in action=allow program="$INSTDIR\pvcsserver.exe" profile=domain,private'
    Pop $0

    !insertmacro WriteUninstaller polymervcs-server.ico

    SimpleSC::StartService ${SERVICE} "" 30
    Pop $0
    ${If} $0 != 0
        MessageBox MB_ICONEXCLAMATION "${PRODUCT} is installed, but its service didn't start. Its logs are in $DataDir\logs." /SD IDOK
    ${EndIf}
SectionEnd

Section "un.${PRODUCT}"
    SectionIn RO
    SimpleSC::StopService ${SERVICE} 1 30
    Pop $0
    SimpleSC::RemoveService ${SERVICE}
    Pop $0
    nsExec::ExecToLog '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="${PRODUCT}"'
    Pop $0

    Delete /REBOOTOK "$INSTDIR\pvcsserver.exe"
    Delete /REBOOTOK "$INSTDIR\shawl.exe"
    Delete "$INSTDIR\shawl-license.txt"
    Delete "$INSTDIR\simplesc-license.txt"
    Delete "$INSTDIR\polymervcs-server.ico"
    RMDir /r "$INSTDIR\public"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd

; Off by default, and so never chosen by a silent uninstall.
Section /o "un.Delete the server's repositories, config and logs"
    RMDir /r "$DataDir"
SectionEnd
