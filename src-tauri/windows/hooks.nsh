; QSOXchange installer hooks (bundle.windows.nsis.installerHooks).
;
; A copy of QSOXchange that has hung, or is stuck failing to start, can't be closed by the
; installer's own "app is running" check, and the uninstall then gives up part way: the
; app stays installed and its Start menu and desktop shortcuts are left behind. These run
; before that check, and end any copy of the app (and the WebView2 processes it started),
; and any rigctld or rotctld run from the install folder (older versions could leave them
; running after a crash, holding their files).

!macro QSOX_END_APP
  nsExec::Exec 'taskkill /F /T /IM "${MAINBINARYNAME}.exe"'
  Pop $0
  nsExec::Exec 'powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-Process rigctld,rotctld -ErrorAction SilentlyContinue | Where-Object { $$_.Path -like \"$INSTDIR\*\" } | Stop-Process -Force"'
  Pop $0
  ; Give Windows a moment to release the files the app had open.
  Sleep 1000
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro QSOX_END_APP
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro QSOX_END_APP
!macroend

; After the uninstaller's own clean-up (not when it runs as part of an update): whatever it
; can leave behind. Your settings go only if "Delete the application data" was ticked, and
; your database and backups (in Documents) always stay.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; The bundled Hamlib, and the install folder itself, if anything was left in them.
    RMDir /r /REBOOTOK "$INSTDIR\hamlib"
    RMDir /REBOOTOK "$INSTDIR"
    ; Shortcuts by name, wherever an earlier install (perhaps in another folder) put them.
    Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    Delete "$SMPROGRAMS\${PRODUCTNAME}\${PRODUCTNAME}.lnk"
    RMDir "$SMPROGRAMS\${PRODUCTNAME}"
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ; The window's web data (WebView2) holds the saved tile layout, so it stays unless
    ; "Delete the application data" was ticked (the uninstaller handles that itself).
  ${EndIf}
!macroend
