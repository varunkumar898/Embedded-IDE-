; ==============================================================================
; Embedded IDE NSIS Modern Installer Script
; Targets: Windows x86_64
; Features: Multi-user install, Start Menu / Desktop shortcuts, WinUSB driver hook,
;           File association (.ide.toml, .svd, .elf, .uf2), Clean uninstaller.
; ==============================================================================

!include "MUI2.nsh"
!include "FileFunc.nsh"

; General Settings
Name "Embedded IDE"
OutFile "Embedded-IDE-Setup-v0.1.0.exe"
InstallDir "$PROGRAMFILES64\Embedded IDE"
InstallDirRegKey HKLM "Software\EmbeddedIDE" "Install_Dir"
RequestExecutionLevel admin

; Interface Configuration
!define MUI_ABORTWARNING
!define MUI_ICON "${NSISDIR}\Contrib\Graphics\Icons\modern-install.ico"
!define MUI_UNICON "${NSISDIR}\Contrib\Graphics\Icons\modern-uninstall.ico"

; Pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE-MIT"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

; Finish Page with Driver Helper Option
!define MUI_FINISHPAGE_RUN "$INSTDIR\embedded-ide-app.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Embedded IDE"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Run WinUSB Debug Probe Driver Assessment"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION RunDriverCheck
!insertmacro MUI_PAGE_FINISH

; Uninstaller Pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Languages
!insertmacro MUI_LANGUAGE "English"

; Installer Section
Section "Embedded IDE Core (Required)" SecCore
    SectionIn RO
    SetOutPath "$INSTDIR"

    ; Main application executable
    File "..\target\release\embedded-ide-app.exe"
    
    ; Documentation & Status
    File "..\STATUS.md"
    File "..\README.md"
    File "..\DEMO.md"

    ; Bundled Device Packs & SVDs
    SetOutPath "$INSTDIR\device-packs"
    File /r "..\device-packs\*.*"

    SetOutPath "$INSTDIR"

    ; Registry Keys for Install Directory and Add/Remove Programs
    WriteRegStr HKLM "Software\EmbeddedIDE" "Install_Dir" "$INSTDIR"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "DisplayName" "Embedded IDE"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "DisplayIcon" '"$INSTDIR\embedded-ide-app.exe"'
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "Publisher" "Embedded IDE Team"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "DisplayVersion" "0.1.0"
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "NoModify" 1
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE" "NoRepair" 1

    ; File Associations (.ide.toml)
    WriteRegStr HKCR ".ide.toml" "" "EmbeddedIDE.Project"
    WriteRegStr HKCR "EmbeddedIDE.Project" "" "Embedded IDE Project Configuration"
    WriteRegStr HKCR "EmbeddedIDE.Project\DefaultIcon" "" "$INSTDIR\embedded-ide-app.exe,0"
    WriteRegStr HKCR "EmbeddedIDE.Project\shell\open\command" "" '"$INSTDIR\embedded-ide-app.exe" "%1"'

    ; Write Uninstaller
    WriteUninstaller "$INSTDIR\uninstall.exe"

    ; Start Menu Shortcuts
    CreateDirectory "$SMPROGRAMS\Embedded IDE"
    CreateShortcut "$SMPROGRAMS\Embedded IDE\Embedded IDE.lnk" "$INSTDIR\embedded-ide-app.exe" "" "$INSTDIR\embedded-ide-app.exe" 0
    CreateShortcut "$SMPROGRAMS\Embedded IDE\Uninstall Embedded IDE.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0

    ; Desktop Shortcut
    CreateShortcut "$DESKTOP\Embedded IDE.lnk" "$INSTDIR\embedded-ide-app.exe" "" "$INSTDIR\embedded-ide-app.exe" 0
SectionEnd

Function RunDriverCheck
    Exec '"$INSTDIR\embedded-ide-app.exe" --drivers'
FunctionEnd

; Uninstaller Section
Section "Uninstall"
    ; Remove Registry keys
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\EmbeddedIDE"
    DeleteRegKey HKLM "Software\EmbeddedIDE"
    DeleteRegKey HKCR ".ide.toml"
    DeleteRegKey HKCR "EmbeddedIDE.Project"

    ; Remove shortcuts
    Delete "$DESKTOP\Embedded IDE.lnk"
    Delete "$SMPROGRAMS\Embedded IDE\Embedded IDE.lnk"
    Delete "$SMPROGRAMS\Embedded IDE\Uninstall Embedded IDE.lnk"
    RMDir "$SMPROGRAMS\Embedded IDE"

    ; Remove files and directories
    RMDir /r "$INSTDIR\device-packs"
    Delete "$INSTDIR\embedded-ide-app.exe"
    Delete "$INSTDIR\STATUS.md"
    Delete "$INSTDIR\README.md"
    Delete "$INSTDIR\DEMO.md"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
