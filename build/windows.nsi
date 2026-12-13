Unicode true
!include "MUI2.nsh"
!include "x64.nsh"

Name "Remindear"
OutFile "${SETUP}"
InstallDir "$LOCALAPPDATA\Programs\Remindear"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Remindear"
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"

!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\remindear.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
    !if "${ARCH}" == "arm64"
        ${IfNot} ${IsNativeARM64}
    !else if "${ARCH}" == "x64"
        ${IfNot} ${IsNativeAMD64}
    !else
        !error "Specify /DARCH=x64 or /DARCH=arm64"
    !endif
        MessageBox MB_ICONSTOP "This installer is for Windows ${ARCH}. Download the version that matches your processor."
        Abort
    ${EndIf}
FunctionEnd

Section "Remindear"
    SetOutPath "$INSTDIR"
    File "${BINARY}"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Remindear.lnk" "$INSTDIR\remindear.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Remindear"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\remindear.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.furkanalp.remindear"
    Delete "$LOCALAPPDATA\Remindear\notification.png"
    RMDir "$LOCALAPPDATA\Remindear"
    Delete "$SMPROGRAMS\Remindear.lnk"
    Delete "$INSTDIR\remindear.exe"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
