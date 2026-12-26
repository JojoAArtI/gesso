; Whatever state Gesso is in, uninstalling must leave the normal Windows taskbar behind.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\gesso.exe" --restore'
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Gesso"
!macroend
