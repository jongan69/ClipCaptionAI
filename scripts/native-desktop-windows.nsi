Unicode true
Name "ClipCaptionAI"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\ClipCaptionAI\Desktop"
RequestExecutionLevel user
SetCompressor zlib

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "ClipCaptionAI"
    IfFileExists "$INSTDIR\." 0 fresh
    MessageBox MB_OK|MB_ICONSTOP "Choose a new installation folder. For an upgrade, uninstall the previous build first." /SD IDOK
    SetErrorLevel 1
    Abort

    fresh:
    SetOutPath "$INSTDIR"
    File "${PAYLOAD}/clipcaptionai-native.exe"
    File "${PAYLOAD}/LICENSE"
    File "${PAYLOAD}/QUICKSTART.md"
    File "${PAYLOAD}/LONG-RECORDING-WORKBENCH.md"
    File "${PAYLOAD}/Cargo.lock"
    SetOutPath "$INSTDIR\bin"
    File "${PAYLOAD}/bin/ffmpeg.exe"
    File "${PAYLOAD}/bin/ffprobe.exe"
    File "${PAYLOAD}/bin/ffplay.exe"
    SetOutPath "$INSTDIR\third-party\ffmpeg"
    File "${PAYLOAD}/third-party/ffmpeg/LICENSE"
    File "${PAYLOAD}/third-party/ffmpeg/README.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfSilent done
    IfFileExists "$SMPROGRAMS\ClipCaptionAI\ClipCaptionAI.lnk" done
    IfFileExists "$SMPROGRAMS\ClipCaptionAI\Uninstall ClipCaptionAI.lnk" done
    SetOutPath "$INSTDIR"
    CreateDirectory "$SMPROGRAMS\ClipCaptionAI"
    CreateShortcut "$SMPROGRAMS\ClipCaptionAI\ClipCaptionAI.lnk" "$INSTDIR\clipcaptionai-native.exe"
    CreateShortcut "$SMPROGRAMS\ClipCaptionAI\Uninstall ClipCaptionAI.lnk" "$INSTDIR\Uninstall.exe"
    FileOpen $0 "$INSTDIR\start-menu-created" w
    FileClose $0
    done:
SectionEnd

Section "Uninstall"
    IfFileExists "$INSTDIR\start-menu-created" 0 files
    Delete "$SMPROGRAMS\ClipCaptionAI\ClipCaptionAI.lnk"
    Delete "$SMPROGRAMS\ClipCaptionAI\Uninstall ClipCaptionAI.lnk"
    RMDir "$SMPROGRAMS\ClipCaptionAI"
    Delete "$INSTDIR\start-menu-created"

    files:
    Delete "$INSTDIR\bin\ffmpeg.exe"
    Delete "$INSTDIR\bin\ffprobe.exe"
    Delete "$INSTDIR\bin\ffplay.exe"
    Delete "$INSTDIR\third-party\ffmpeg\LICENSE"
    Delete "$INSTDIR\third-party\ffmpeg\README.txt"
    Delete "$INSTDIR\clipcaptionai-native.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\QUICKSTART.md"
    Delete "$INSTDIR\LONG-RECORDING-WORKBENCH.md"
    Delete "$INSTDIR\Cargo.lock"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR\bin"
    RMDir "$INSTDIR\third-party\ffmpeg"
    RMDir "$INSTDIR\third-party"
    RMDir "$INSTDIR"
SectionEnd
