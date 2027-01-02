Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
SetCompressor lzma
SetDatablockOptimize on

!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "FileFunc.nsh"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\QuickAskDesktop"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define MUI_ICON "..\..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\..\src-tauri\icons\icon.ico"

Name "Quick Ask"
OutFile "${SETUP_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Quick Ask"
ShowInstDetails show
ShowUninstDetails show
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "Quick Ask"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileDescription" "Quick Ask 安装程序 (x64)"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright 2026 Winzler-Botawar (MIT)"

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装 Quick Ask"
!define MUI_WELCOMEPAGE_TEXT "将为当前用户安装 Quick Ask。安装后按 Shift + Win + Q 即可划词、点选控件或框选截图。$\r$\n$\r$\n若缺少 Microsoft Edge WebView2，安装程序会联网下载并安装该运行时。已有运行时会直接复用。$\r$\n$\r$\nCodex CLI 由你自行安装和登录。也可选择兼容接口或 Quick Ask 中转站。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_SMALLDESC
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\QuickAsk.exe"
!define MUI_FINISHPAGE_RUN_TEXT "启动 Quick Ask"
!define MUI_FINISHPAGE_TEXT "已安装 Quick Ask。关闭设置窗口后程序会留在系统托盘。$\r$\n$\r$\n用 Shift + Win + Q 开始选取，用 Esc 取消。"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
    ${IfNot} ${AtLeastWin10}
    ${OrIfNot} ${IsNativeAMD64}
        MessageBox MB_OK|MB_ICONSTOP "需要 Windows 10 或更高版本的 x64 系统。" /SD IDOK
        SetErrorLevel 2
        Abort
    ${EndIf}
    SetShellVarContext current
    SetRegView 64
    ; This per-user installer owns only this fixed directory.
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Quick Ask"
FunctionEnd

Function un.onInit
    SetShellVarContext current
    SetRegView 64
    ReadRegStr $0 HKCU "${APPKEY}" "InstallLocation"
    ${If} $INSTDIR != "$LOCALAPPDATA\Programs\Quick Ask"
    ${OrIf} $INSTDIR != $0
        MessageBox MB_OK|MB_ICONSTOP "安装目录与当前用户的安装记录不符，已取消卸载。" /SD IDOK
        SetErrorLevel 2
        Abort
    ${EndIf}
FunctionEnd

; Opening for append tests whether Windows has mapped the image. Never kill
; a running instance or discard unsent questions to perform an update.
!macro CheckClosed
check_file:
    IfFileExists "$INSTDIR\QuickAsk.exe" 0 closed
    ClearErrors
    FileOpen $1 "$INSTDIR\QuickAsk.exe" a
    IfErrors in_use
    FileClose $1
    Goto closed
in_use:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "无法更新 Quick Ask。请从托盘退出程序，确认目录可写，然后重试。" /SD IDCANCEL IDRETRY check_file
    SetErrorLevel 3
    Abort
closed:
!macroend

Section "!Quick Ask（必选）" App
    SectionIn RO
    !insertmacro CheckClosed
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File "${PAYLOAD}\QuickAsk.exe"
check_webview:
    DetailPrint "正在检查 WebView2，缺失时将从 Microsoft 下载并安装，请稍候…"
    StrCpy $0 1
    ClearErrors
    ExecWait '"$PLUGINSDIR\QuickAsk.exe" --ensure-webview2' $0
    IfErrors webview_failed
    StrCmp $0 "0" webview_ready
webview_failed:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "未能准备 WebView2。请检查网络和系统安装权限，或手动安装 Microsoft Edge WebView2 Runtime 后重试。" /SD IDCANCEL IDRETRY check_webview
    SetErrorLevel 4
    Abort
webview_ready:
    DetailPrint "WebView2 已就绪。"
    SetOutPath "$INSTDIR"
    SetOverwrite on
    File "${PAYLOAD}\QuickAsk.exe"
    File "${PAYLOAD}\README-Windows.md"
    File /oname=LICENSE.txt "${PAYLOAD}\LICENSE"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Quick Ask.lnk" "$INSTDIR\QuickAsk.exe"
    WriteRegStr HKCU "${APPKEY}" "DisplayName" "Quick Ask"
    WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${APPKEY}" "Publisher" "Winzler-Botawar"
    WriteRegStr HKCU "${APPKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\QuickAsk.exe"
    WriteRegStr HKCU "${APPKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${APPKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${APPKEY}" "EstimatedSize" $0
SectionEnd

Section "创建桌面快捷方式" Desktop
    SetOutPath "$INSTDIR"
    CreateShortcut "$DESKTOP\Quick Ask.lnk" "$INSTDIR\QuickAsk.exe"
    WriteRegDWORD HKCU "${APPKEY}" "DesktopShortcut" 1
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${App} "安装到 $INSTDIR，并在开始菜单创建快捷方式。自动检查 Microsoft Edge WebView2。"
    !insertmacro MUI_DESCRIPTION_TEXT ${Desktop} "在当前用户的桌面上创建 Quick Ask 快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    !insertmacro CheckClosed
    Delete "$INSTDIR\QuickAsk.exe"
    IfFileExists "$INSTDIR\QuickAsk.exe" 0 +3
        SetErrorLevel 3
        Abort
    Delete "$INSTDIR\README-Windows.md"
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$SMPROGRAMS\Quick Ask.lnk"
    ReadRegDWORD $0 HKCU "${APPKEY}" "DesktopShortcut"
    ${If} $0 == 1
        Delete "$DESKTOP\Quick Ask.lnk"
    ${EndIf}
    ReadRegStr $0 HKCU "${RUNKEY}" "QuickAskDesktop"
    ${If} $0 == '"$INSTDIR\QuickAsk.exe" --tray'
        DeleteRegValue HKCU "${RUNKEY}" "QuickAskDesktop"
    ${EndIf}
    DeleteRegKey HKCU "${APPKEY}"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    ; Retain user data and the shared Microsoft WebView2 installation.
SectionEnd
