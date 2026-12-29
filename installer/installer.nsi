; Jalankan installer/ambil-ffmpeg.py sekali sebelumnya untuk mengisi installer/ffmpeg/ffmpeg.exe.
; Installer per pengguna (tanpa hak admin). Jalankan: makensis -DVERSION=0.12.0 -DBIN=<folder exe> installer/installer.nsi
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!ifndef VERSION
  !define VERSION "0.2.0"
!endif
!ifndef BIN
  !define BIN "..\target\release"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BernkaMotion"
Name "Bernka Motion"
OutFile "..\dist\BernkaMotion-${VERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Bernka Motion"
RequestExecutionLevel user
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\bernka-motion.exe"
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Indonesian"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Bernka Motion"
VIAddVersionKey "FileDescription" "Bernka Motion Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Bernka Motion membutuhkan Windows 64-bit." /SD IDOK
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Bernka Motion membutuhkan Windows 10 atau 11." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  ; Aplikasi yang masih terbuka mengunci berkasnya sendiri.
  retry:
  ClearErrors
  ${If} ${FileExists} "$INSTDIR\bernka-motion.exe"
    FileOpen $0 "$INSTDIR\bernka-motion.exe" a
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Bernka Motion masih terbuka. Simpan pekerjaan Anda, tutup aplikasinya, lalu pilih Retry." /SD IDCANCEL IDRETRY retry
      Abort
    ${EndIf}
    FileClose $0
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "${BIN}\bernka-motion.exe"
  File "${BIN}\bernka-render.exe"
  File "${BIN}\bernka-ofx.exe"
  File "..\LICENSE"
  SetOutPath "$INSTDIR\ffmpeg"
  File "ffmpeg\ffmpeg.exe"
  File "ffmpeg\LISENSI-GPLv3.txt"
  File "ffmpeg\BACA-SAYA.txt"
  SetOutPath "$INSTDIR\examples"
  File "..\examples\pembuka.bmotion"
  SetOutPath "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\Bernka Motion.lnk" "$INSTDIR\bernka-motion.exe"
  WriteRegStr HKCU "Software\Classes\.bmotion" "" "BernkaMotion.Project"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Project" "" "Proyek Bernka Motion"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Project\DefaultIcon" "" "$INSTDIR\bernka-motion.exe,0"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Project\shell\open\command" "" '"$INSTDIR\bernka-motion.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.bmtemplate" "" "BernkaMotion.Library"
  WriteRegStr HKCU "Software\Classes\.bmpreset" "" "BernkaMotion.Library"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Library" "" "Template atau preset Bernka Motion"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Library\DefaultIcon" "" "$INSTDIR\bernka-motion.exe,0"
  WriteRegStr HKCU "Software\Classes\BernkaMotion.Library\shell\open\command" "" '"$INSTDIR\bernka-motion.exe" "%1"'
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Bernka Motion"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Bernka"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\bernka-motion.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
  Delete "$INSTDIR\bernka-motion.exe"
  Delete "$INSTDIR\bernka-render.exe"
  Delete "$INSTDIR\bernka-ofx.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\ffmpeg\ffmpeg.exe"
  Delete "$INSTDIR\ffmpeg\LISENSI-GPLv3.txt"
  Delete "$INSTDIR\ffmpeg\BACA-SAYA.txt"
  RMDir "$INSTDIR\ffmpeg"
  Delete "$INSTDIR\examples\pembuka.bmotion"
  RMDir "$INSTDIR\examples"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Bernka Motion.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\Classes\.bmotion"
  DeleteRegKey HKCU "Software\Classes\BernkaMotion.Project"
  DeleteRegKey HKCU "Software\Classes\.bmtemplate"
  DeleteRegKey HKCU "Software\Classes\.bmpreset"
  DeleteRegKey HKCU "Software\Classes\BernkaMotion.Library"
SectionEnd
