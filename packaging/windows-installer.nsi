; SPDX-License-Identifier: GPL-3.0-only
; Copyright (C) 2026 Andrea Lorenzani
;
; The one Windows installer of videolore, its player, screen recorder and LUT generator: for the
; current user, no administrator rights, a component page with one choice per program (all
; selected), ffmpeg once for all in $INSTDIR\ffmpeg (the programs look for it there).
; Uninstalling removes the files this installer copied and nothing else.
; scripts/package.sh passes VERSION, GEN (the folder of the generated file lists), LICENCE,
; ICON and OUTFILE.

Unicode true
SetCompressor /SOLID lzma

!include MUI2.nsh
!include LogicLib.nsh
!include Sections.nsh

!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\videolore-suite"
!define PROGRAMS "Software\videolore\Programs"
!define MENU "$SMPROGRAMS\videolore"

Name "videolore ${VERSION}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\videolore"

!define MUI_ICON "${ICON}"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${LICENCE}"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckChoice
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A video type is only listed under "Open with": the user's default program stays (REQ-248).
!macro OPENWITH EXT
  WriteRegStr HKCU "Software\Classes\videolore-player.${EXT}" "" "Video (videolore player)"
  WriteRegStr HKCU "Software\Classes\videolore-player.${EXT}\DefaultIcon" "" "$INSTDIR\videolore-player\videolore-player.exe,0"
  WriteRegStr HKCU "Software\Classes\videolore-player.${EXT}\shell\open" "" "Open with videolore player"
  WriteRegStr HKCU "Software\Classes\videolore-player.${EXT}\shell\open\command" "" '"$INSTDIR\videolore-player\videolore-player.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "videolore-player.${EXT}" ""
!macroend

!macro NOT_OPENWITH EXT
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "videolore-player.${EXT}"
  DeleteRegKey HKCU "Software\Classes\videolore-player.${EXT}"
!macroend

Section "videolore (video editor)" SecEditor
  !include "${GEN}\install-videolore.nsh"
  CreateDirectory "${MENU}"
  CreateShortcut "${MENU}\videolore.lnk" "$INSTDIR\videolore\videolore.exe"
  WriteRegStr HKCU "Software\Classes\.vlproj" "" "videolore.vlproj"
  WriteRegStr HKCU "Software\Classes\videolore.vlproj" "" "videolore project"
  WriteRegStr HKCU "Software\Classes\videolore.vlproj\DefaultIcon" "" "$INSTDIR\videolore\videolore.exe,0"
  WriteRegStr HKCU "Software\Classes\videolore.vlproj\shell\open\command" "" '"$INSTDIR\videolore\videolore.exe" "%1"'
  WriteRegStr HKCU "${PROGRAMS}" "videolore" "${VERSION}"
SectionEnd

Section "videolore player" SecPlayer
  !include "${GEN}\install-videolore-player.nsh"
  CreateDirectory "${MENU}"
  CreateShortcut "${MENU}\videolore player.lnk" "$INSTDIR\videolore-player\videolore-player.exe"
  !insertmacro OPENWITH "mp4"
  !insertmacro OPENWITH "m4v"
  !insertmacro OPENWITH "mov"
  !insertmacro OPENWITH "mkv"
  !insertmacro OPENWITH "webm"
  !insertmacro OPENWITH "avi"
  WriteRegStr HKCU "${PROGRAMS}" "videolore-player" "${VERSION}"
SectionEnd

Section "videolore screen spy (screen recorder)" SecSpy
  !include "${GEN}\install-videolore-screen-spy.nsh"
  CreateDirectory "${MENU}"
  CreateShortcut "${MENU}\videolore screen spy.lnk" "$INSTDIR\videolore-screen-spy\videolore-screen-spy.exe"
  WriteRegStr HKCU "${PROGRAMS}" "videolore-screen-spy" "${VERSION}"
SectionEnd

Section "videolore LUT generator (colour looks)" SecLut
  !include "${GEN}\install-videolore-lut-generator.nsh"
  CreateDirectory "${MENU}"
  CreateShortcut "${MENU}\videolore LUT generator.lnk" "$INSTDIR\videolore-lut-generator\videolore-lut-generator.exe"
  WriteRegStr HKCU "${PROGRAMS}" "videolore-lut-generator" "${VERSION}"
SectionEnd

; hidden and always run: ffmpeg for all of them, and the uninstaller
Section "-ffmpeg"
  !include "${GEN}\install-ffmpeg.nsh"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "videolore"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "Andrea Lorenzani"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
SectionEnd

Function CheckChoice
  ${IfNot} ${SectionIsSelected} ${SecEditor}
  ${AndIfNot} ${SectionIsSelected} ${SecPlayer}
  ${AndIfNot} ${SectionIsSelected} ${SecSpy}
  ${AndIfNot} ${SectionIsSelected} ${SecLut}
    MessageBox MB_ICONEXCLAMATION "Choose at least one program."
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ReadRegStr $0 HKCU "${PROGRAMS}" "videolore"
  ${If} $0 != ""
    !include "${GEN}\uninstall-videolore.nsh"
    Delete "${MENU}\videolore.lnk"
    DeleteRegKey HKCU "Software\Classes\videolore.vlproj"
    ReadRegStr $1 HKCU "Software\Classes\.vlproj" ""
    ${If} $1 == "videolore.vlproj"
      DeleteRegKey HKCU "Software\Classes\.vlproj"
    ${EndIf}
  ${EndIf}
  ReadRegStr $0 HKCU "${PROGRAMS}" "videolore-player"
  ${If} $0 != ""
    !include "${GEN}\uninstall-videolore-player.nsh"
    Delete "${MENU}\videolore player.lnk"
    !insertmacro NOT_OPENWITH "mp4"
    !insertmacro NOT_OPENWITH "m4v"
    !insertmacro NOT_OPENWITH "mov"
    !insertmacro NOT_OPENWITH "mkv"
    !insertmacro NOT_OPENWITH "webm"
    !insertmacro NOT_OPENWITH "avi"
  ${EndIf}
  ReadRegStr $0 HKCU "${PROGRAMS}" "videolore-screen-spy"
  ${If} $0 != ""
    !include "${GEN}\uninstall-videolore-screen-spy.nsh"
    Delete "${MENU}\videolore screen spy.lnk"
  ${EndIf}
  ReadRegStr $0 HKCU "${PROGRAMS}" "videolore-lut-generator"
  ${If} $0 != ""
    !include "${GEN}\uninstall-videolore-lut-generator.nsh"
    Delete "${MENU}\videolore LUT generator.lnk"
  ${EndIf}
  !include "${GEN}\uninstall-ffmpeg.nsh"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  RMDir "${MENU}"
  DeleteRegKey HKCU "${PROGRAMS}"
  DeleteRegKey /ifempty HKCU "Software\videolore"
  DeleteRegKey HKCU "${UNINSTKEY}"
SectionEnd
