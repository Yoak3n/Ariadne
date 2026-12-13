Unicode true
!include "MUI2.nsh"

; 由 CI 传进来：VER（显示版本）、VI_VERSION（四段数字）、SRCDIR（staged exe 目录）、
; OUTFILE（绝对路径）。本地手动构建：makensis -DVER=0.1.1 -DVI_VERSION=0.1.1.0 \
;   -DSRCDIR=<含两个 exe 的目录> -DOUTFILE=setup.exe ariadne.nsi
!ifndef VER
  !define VER "0.0.0"
!endif
!ifndef VI_VERSION
  !define VI_VERSION "0.0.0.0"
!endif
!ifndef SRCDIR
  !define SRCDIR ".."
!endif
!ifndef OUTFILE
  !define OUTFILE "ariadne-windows-x86_64-setup.exe"
!endif

Name "Ariadne"
OutFile "${OUTFILE}"
; 按用户安装，不需要管理员权限
InstallDir "$LOCALAPPDATA\Programs\Ariadne"
InstallDirRegKey HKCU "Software\Ariadne" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "ariadne.ico"
UninstallIcon "ariadne.ico"

VIProductVersion "${VI_VERSION}"
VIAddVersionKey "ProductName" "Ariadne"
VIAddVersionKey "ProductVersion" "${VER}"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "FileDescription" "Ariadne setup"
VIAddVersionKey "LegalCopyright" "MIT OR Apache-2.0"

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Ariadne (required)" SecMain
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\ariadne-gpui.exe"
  File "${SRCDIR}\ariadne.exe"
  File "${SRCDIR}\README.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Ariadne"
  CreateShortcut "$SMPROGRAMS\Ariadne\Ariadne.lnk" "$INSTDIR\ariadne-gpui.exe" "" "$INSTDIR\ariadne-gpui.exe" 0
  CreateShortcut "$SMPROGRAMS\Ariadne\Uninstall Ariadne.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0

  WriteRegStr HKCU "Software\Ariadne" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "DisplayName" "Ariadne"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "Publisher" "Yoak3n"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "DisplayIcon" "$INSTDIR\ariadne-gpui.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\ariadne-gpui.exe"
  Delete "$INSTDIR\ariadne.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  RMDir /r "$SMPROGRAMS\Ariadne"
  DeleteRegKey HKCU "Software\Ariadne"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ariadne"
  ; 用户数据（%APPDATA%\ariadne：状态库 / 会话 / 配置）不删，卸载不销毁学习记录。
SectionEnd
