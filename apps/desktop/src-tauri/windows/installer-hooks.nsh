; The installer only closes puppet-mk.exe. A running puppet-mkd.exe would keep its file locked
; and fail the update (spec 6), so stop it first and start the new one if it was running.
; An elevated puppet-mkd (spec 11) cannot be killed from this non-admin installer: ask it to
; stop through the file its settings watch polls every 2 s, then kill whatever is left.
Var PuppetMkdWasRunning
Var PuppetMkdTry
Var PuppetMkdFile
Var PuppetMkdLeft

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'cmd /c tasklist /NH /FI "IMAGENAME eq puppet-mkd.exe" | find /I "puppet-mkd.exe"'
  Pop $PuppetMkdWasRunning ; 0 = it is running
  ${If} $PuppetMkdWasRunning == 0
    CreateDirectory "$APPDATA\puppet-mk"
    FileOpen $PuppetMkdFile "$APPDATA\puppet-mk\service.stop" w
    FileClose $PuppetMkdFile
    ${For} $PuppetMkdTry 1 24
      Sleep 250
      nsExec::Exec 'cmd /c tasklist /NH /FI "IMAGENAME eq puppet-mkd.exe" | find /I "puppet-mkd.exe"'
      Pop $PuppetMkdLeft ; 0 = still running
      ${If} $PuppetMkdLeft != 0
        ${ExitFor}
      ${EndIf}
    ${Next}
    nsExec::Exec 'taskkill /F /IM puppet-mkd.exe'
    Pop $PuppetMkdLeft
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Started plain, it hands itself to the elevated task when that is on.
  ${If} $PuppetMkdWasRunning == 0
    Exec '"$INSTDIR\puppet-mkd.exe"'
  ${EndIf}
!macroend
